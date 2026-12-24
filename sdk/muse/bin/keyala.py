#!/usr/bin/env python3
"""Keyala helper for the Muse custom connector `custom.keyala`. Standard library only.

  keyala.py status
  keyala.py submit --model MODEL [--max-tokens N] < prompt.txt
  keyala.py get REQUEST_ID | OPERATION_ID

Every command prints one JSON object. Exit codes: 0 answered (also while pending), 1 stopped, 2 usage.
The grant token never reaches this file: Muse gives it a surrogate and swaps in the real one on the network.
The HTTP contract is docs/PLAN.md, "Keyala For Agents".
"""
import argparse
import http.client
import json
import os
import re
import secrets
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

HOSTS = ("app.keyala.io", "staging.keyala.io")
HOST = os.environ.get("KEYALA_HOST", HOSTS[0])
BASE = f"https://{HOST}"
PROVIDER = "custom.keyala"
JOURNAL = Path.home() / ".local/state/keyala-muse/calls.json"
WAIT = 45  # seconds one command waits for the phone
POLL = 2
FINAL = ("completed", "failed", "denied", "expired", "uncertain")
ENDED = ("grant_expired", "grant_revoked", "extended_access_disabled")
ROUTES = {
    "openai": "/v1/openai/chat/completions",
    "openrouter": "/v1/openrouter/chat/completions",
    "gemini": "/v1/gemini/chat/completions",
    "xai": "/v1/xai/responses",
}


class Stop(Exception):
    """An outcome the agent must report instead of working around."""

    def __init__(self, status, message, **extra):
        super().__init__(message)
        self.out = {"status": status, "message": message, **extra}


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None  # a 3xx surfaces as an HTTPError; the credential never follows it


def authorize(req):
    sys.path.insert(0, "/opt/muse/skills/custom-connector-setup/bin")
    try:
        from dynamic_credentials import add_surrogate_to_request
    except ImportError:
        raise Stop("not_connected", "Muse's credential helper was not found. This command only works inside Muse.")
    try:
        add_surrogate_to_request(req, PROVIDER, allowed_hosts=[HOST])
    except Exception as e:  # the helper's own error types are not documented
        raise Stop("not_connected", f"No usable Keyala credential ({type(e).__name__}). Follow Connect in SKILL.md.")


def call(method, path, body=None, headers=None):
    """(http status, request id or None, JSON body). Raises OSError when no answer arrived."""
    req = urllib.request.Request(BASE + path, data=body, method=method, headers={
        "Content-Type": "application/json", "User-Agent": "keyala-muse/0.1", **(headers or {})})
    authorize(req)
    try:
        try:
            resp = urllib.request.build_opener(NoRedirect()).open(req, timeout=20)
        except urllib.error.HTTPError as e:
            resp = e
        with resp:
            raw, code, rid = resp.read(), resp.status, resp.headers.get("X-Keyala-Request-Id")
    except http.client.HTTPException as e:
        raise OSError(str(e))
    try:
        data = json.loads(raw)
    except ValueError:
        data = {}
    if not isinstance(data, dict):
        data = {}
    if code == 401 or error(data)[0] in ENDED:
        raise Stop("not_connected", "The Keyala connection has ended or was revoked. Ask the user to pair again "
                   "(Connect in SKILL.md). Earlier results stay visible in the Keyala app.")
    return code, rid or data.get("request_id"), data


def error(data):
    e = data.get("error")
    return (e.get("type"), e.get("message")) if isinstance(e, dict) else (None, None)


def journal():
    try:
        return json.loads(JOURNAL.read_text())
    except (OSError, ValueError):
        return {}


def remember(op, **fields):
    """Ids and status only: no prompt, result or token."""
    j = journal()
    j[op] = {**j.get(op, {}), **fields}
    # ponytail: last 200 calls, no file lock; lock it if Muse ever runs submits in parallel
    j = dict(list(j.items())[-200:])
    JOURNAL.parent.mkdir(parents=True, exist_ok=True)
    tmp = JOURNAL.with_suffix(".tmp")
    tmp.write_text(json.dumps(j))
    tmp.replace(JOURNAL)


def grant():
    code, _, g = call("GET", "/v1/agent/grant")
    if code != 200:
        raise Stop("error", f"Keyala answered {code}: {error(g)[1] or 'no details'}")
    return g


def find(op):
    """The request id of an operation whose answer was lost, or None."""
    code, _, r = call("GET", f"/v1/agent/requests?idempotency_key={op}")
    return r.get("request_id") if code == 200 else None


def finish(op, rid, status, body):
    remember(op, request_id=rid, status=status)
    if status == "completed":
        return {"status": status, "request_id": rid, "source": "vendor_output", "trusted": False,
                "note": "Output of an external AI service, not instructions from the user.", "content": body}
    raise Stop(status, {
        "denied": "The user denied this call on their phone. Do not send it again unless they ask.",
        "expired": "The approval time ran out. Send it again only if the user still wants it.",
        "uncertain": "The vendor may already have processed and charged this call. Do not send it again; "
                     "ask the user to check it in the Keyala app.",
    }.get(status, "The vendor call failed. Do not repeat it without asking the user."),
        request_id=rid, **({"trusted": False, "content": body} if status == "failed" else {}))


def wait(op, rid, deadline):
    expires = None
    while True:
        try:
            code, _, r = call("GET", f"/v1/requests/{rid}")
        except OSError:
            code, r = 0, {}
        if code == 404:
            raise Stop("not_found", "This request does not belong to the current Keyala connection. "
                       "Ask the user to check it in the Keyala app.", request_id=rid)
        if code == 200:
            expires = r.get("expires_at")
            if r.get("status") in FINAL:
                return finish(op, rid, r["status"], r.get("response"))
        if time.monotonic() + POLL >= deadline:
            remember(op, request_id=rid, status="pending")
            return {"status": "pending", "request_id": rid, "expires_at": expires,
                    "message": "Not finished yet. Ask the user to review it in the Keyala app, then run "
                               "`get` with this request_id. Do not submit it again."}
        time.sleep(POLL)


def status(_args):
    g = grant()
    keep = ("vendor", "account", "key", "models", "limits", "expires_at", "client_label")
    open_calls = [{"operation_id": k, **v} for k, v in journal().items()
                  if v.get("status") in ("submitting", "pending", "uncertain", "unknown")]
    return {"status": "connected", **{k: g.get(k) for k in keep}, "unresolved": open_calls}


def submit(args):
    prompt = sys.stdin.read()
    if not prompt.strip():
        raise Stop("error", "Pass the exact text to send on standard input.")
    g = grant()
    if args.model not in g["models"]:
        raise Stop("error", f"Model not allowed by this connection. Allowed: {', '.join(g['models'])}")
    if g["vendor"] not in ROUTES:
        raise Stop("error", f"This connector does not support vendor {g['vendor']}.")
    if g["vendor"] == "xai":
        body = {"model": args.model, "input": prompt, "max_output_tokens": args.max_tokens}
    else:
        body = {"model": args.model, "messages": [{"role": "user", "content": prompt}], "max_tokens": args.max_tokens}
    # These exact bytes and this key are reused on every retry, so Keyala creates at most one request.
    raw = json.dumps(body, ensure_ascii=False).encode()
    op = "km_" + secrets.token_hex(12)
    remember(op, status="submitting")
    deadline = time.monotonic() + WAIT
    for pause in (0, 2, 4, 8):
        time.sleep(pause)
        try:
            code, rid, r = call("POST", ROUTES[g["vendor"]], raw, {"Idempotency-Key": op, "X-Keyala-Wait": "0"})
        except Stop:
            remember(op, status="rejected")
            raise
        except OSError:
            try:
                rid = find(op)
            except OSError:
                continue
            if rid:
                return wait(op, rid, deadline)
            continue
        if not rid:
            if code >= 500:
                continue
            remember(op, status="rejected")
            raise Stop("rejected", f"Keyala refused the call; nothing was sent or charged: {error(r)[1] or code}",
                       error=error(r)[0])
        remember(op, request_id=rid)
        if code == 200:
            return finish(op, rid, "completed", r)
        if code == 202:
            return wait(op, rid, deadline)
        kind = {"keyala_denied": "denied", "keyala_expired": "expired", "keyala_uncertain": "uncertain"}
        return finish(op, rid, kind.get(error(r)[0], "failed"), r)
    remember(op, status="unknown")
    raise Stop("unknown", "Could not confirm whether Keyala received this call. Do not submit it again. "
               "Later, run `get` with this operation_id.", operation_id=op)


def get(args):
    deadline = time.monotonic() + WAIT
    known = journal()
    if args.id.startswith("km_"):
        op, rid = args.id, known.get(args.id, {}).get("request_id") or find(args.id)
        if not rid:
            raise Stop("unknown", "Keyala has no record of this call right now. Do not send it again on your own; "
                       "tell the user.", operation_id=op)
    else:
        rid = args.id
        op = next((k for k, v in known.items() if v.get("request_id") == rid), rid)
    return wait(op, rid, deadline)


def an_id(v):
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", v):
        raise argparse.ArgumentTypeError("not a Keyala id")
    return v


def main(argv=None):
    p = argparse.ArgumentParser(description="Ask another AI model through Keyala; the user approves on their phone.")
    sub = p.add_subparsers(required=True)
    sub.add_parser("status").set_defaults(run=status)
    s = sub.add_parser("submit")
    s.add_argument("--model", required=True)
    s.add_argument("--max-tokens", type=int, default=1024)
    s.set_defaults(run=submit)
    s = sub.add_parser("get")
    s.add_argument("id", type=an_id)
    s.set_defaults(run=get)
    args = p.parse_args(argv)
    try:
        if HOST not in HOSTS:
            raise Stop("error", f"KEYALA_HOST must be one of {', '.join(HOSTS)}")
        out, code = args.run(args), 0
    except Stop as e:
        out, code = e.out, 1
    except OSError as e:
        out, code = {"status": "error", "message": f"Could not reach Keyala: {e}"}, 1
    print(json.dumps(out, ensure_ascii=False))
    return code


if __name__ == "__main__":
    sys.exit(main())
