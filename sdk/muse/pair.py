#!/usr/bin/env python3
"""Run by the user on their own computer, never by Muse: pairs Keyala and puts the grant token on the clipboard
for Muse's secure credential prompt. Standard library only; the token is not written to disk.

  python3 pair.py --vendor gemini [--server https://staging.keyala.io]
"""
import argparse
import http.client
import json
import os
import shutil
import ssl
import subprocess
import sys
import time
import urllib.error
import urllib.request

SERVERS = ("https://app.keyala.io", "https://staging.keyala.io")
CLIPBOARDS = (["pbcopy"], ["wl-copy"], ["xclip", "-selection", "clipboard"], ["clip.exe"])


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def tls():
    """Python from python.org ships without root certificates on macOS: use the system's file then."""
    ctx = ssl.create_default_context()
    if not ctx.get_ca_certs() and os.path.exists("/etc/ssl/cert.pem"):
        ctx.load_verify_locations("/etc/ssl/cert.pem")
    return ctx


def call(url, token=None, body=None):
    headers = {"Content-Type": "application/json", "User-Agent": "keyala-muse-pair/0.1"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, data=body and json.dumps(body).encode(), headers=headers)
    try:
        with urllib.request.build_opener(NoRedirect(), urllib.request.HTTPSHandler(context=tls())).open(req, timeout=20) as r:
            return json.load(r)
    except urllib.error.HTTPError as e:
        try:
            message = json.load(e)["error"]["message"]
        except (ValueError, KeyError, TypeError):
            message = "no details"
        sys.exit(f"Keyala answered {e.code}: {message}")


def copy(text):
    cmd = next((c for c in CLIPBOARDS if shutil.which(c[0])), None)
    return bool(cmd) and subprocess.run(cmd, input=text.encode()).returncode == 0


def pair(server, vendor):
    c = call(f"{server}/v1/agent/connect", body={"vendor": vendor, "client_label": "Muse"})
    print(f"\nEnter this code in the Keyala app within 10 minutes:\n\n    {c['connect_code']}\n\n"
          f"or open {c['connect_url']}\n\nWaiting for approval…")
    end = time.monotonic() + 610
    while time.monotonic() < end:
        time.sleep(2)
        try:
            r = call(f"{server}/v1/connect/{c['connect_code']}", c["connect_secret"])
        except (OSError, ValueError, http.client.HTTPException):
            continue
        if r["status"] == "approved":
            return r.get("grant_token") or sys.exit("This code was already used. Run pair.py again.")
        if r["status"] != "pending":
            sys.exit(f"Pairing {r['status']}.")
    sys.exit("Pairing expired.")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--vendor", required=True, choices=("openai", "openrouter", "gemini", "xai"))
    p.add_argument("--server", default=SERVERS[0], choices=SERVERS)
    a = p.parse_args()
    # keeps an agent from running this in its shell and reading the token
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        sys.exit("Run pair.py yourself, in your own terminal.")
    token = pair(a.server, a.vendor)
    g = call(f"{a.server}/v1/agent/grant", token)
    key = g.get("key") or {}
    print(f"\nApproved. Check that this is yours:\n\n  account  {g['account']}\n  vendor   {g['vendor']}\n"
          f"  key      {key.get('name')} (…{key.get('last4')})\n  expires  {g['expires_at']}\n")
    if input("Press Enter to copy the token for Muse, or type n to cancel: ").strip():
        sys.exit("Cancelled. Revoke this connection in the Keyala app.")
    if copy(token):
        input("Copied. Paste it into Muse's secure credential prompt, never into the chat.\n"
              "Press Enter when done to clear the clipboard: ")
        copy("")
    else:
        print(f"No clipboard tool found. Paste this into Muse's secure credential prompt, never into the chat:\n\n{token}\n")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit("\nStopped. If you already approved, revoke this connection in the Keyala app.")
    except OSError as e:
        sys.exit(f"Could not reach Keyala: {e}")
