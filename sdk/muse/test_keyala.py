"""End-to-end check against a local Keyala server with a mock vendor. No real account, key or charge.
  cargo build --manifest-path backend/Cargo.toml && python3 sdk/muse/test_keyala.py
"""
import base64
import contextlib
import io
import json
import os
import pty
import re
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SERVER = Path(os.environ.get("KEYALA_SERVER_BIN", ROOT / "backend/target/debug/keyala-server"))
sys.path.insert(0, str(HERE / "bin"))
import keyala  # noqa: E402

with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    PORT = s.getsockname()[1]
URL = f"http://127.0.0.1:{PORT}"
VAULT = {}


def add_surrogate_to_request(req, provider, allowed_hosts):
    """Stands in for Muse: attaches the stored token for the registered provider and host only."""
    assert provider == "custom.keyala" and allowed_hosts == ["app.keyala.io"]
    req.add_header("Authorization", f"Bearer {VAULT['token']}")


sys.modules["dynamic_credentials"] = types.SimpleNamespace(add_surrogate_to_request=add_surrogate_to_request)


def api(path, body=None, token=None, method=None):
    req = urllib.request.Request(URL + path, data=None if body is None else json.dumps(body).encode(), method=method)
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(req) as r:
        return json.loads(r.read() or b"{}")


def run(*argv, stdin=""):
    out, old = io.StringIO(), sys.stdin
    sys.stdin = io.StringIO(stdin)
    try:
        with contextlib.redirect_stdout(out):
            code = keyala.main(list(argv))
    finally:
        sys.stdin = old
    return code, json.loads(out.getvalue()), out.getvalue()


class Flow(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {"PATH": os.environ["PATH"], "HOME": cls.tmp.name, "PORT": str(PORT), "KEYALA_PUBLIC_URL": URL,
               "KEYALA_MASTER_KEY": base64.b64encode(os.urandom(32)).decode(),
               "KEYALA_DATABASE_URL": f"sqlite://{cls.tmp.name}/t.db?mode=rwc",
               "KEYALA_DEV_LOGIN": "1", "KEYALA_VENDOR_MOCK": "1", "KEYALA_AGENTS": "1"}
        cls.log = open(f"{cls.tmp.name}/server.log", "w")
        cls.server = subprocess.Popen([SERVER], env=env, stdout=cls.log, stderr=cls.log)
        cls.addClassCleanup(cls.stop)
        for _ in range(100):
            with contextlib.suppress(OSError):
                urllib.request.urlopen(URL + "/healthz").close()
                break
            time.sleep(0.1)
        cls.session = api("/v1/auth/dev", {"email": "muse@example.com"})["session_token"]
        cls.key = api("/v1/me/keys", {"vendor": "gemini", "name": "Test", "api_key": "FAKE-gemini-key-0000"}, cls.session)
        keyala.BASE, keyala.POLL, keyala.WAIT = URL, 0.1, 5
        keyala.JOURNAL = Path(cls.tmp.name) / "calls.json"

    @classmethod
    def stop(cls):
        cls.server.terminate()
        cls.server.wait()
        cls.log.close()
        cls.tmp.cleanup()

    def setUp(self):
        c = api("/v1/agent/connect", {"vendor": "gemini", "client_label": "Muse"})
        self.approve_pairing(c["connect_code"])
        VAULT["token"] = api(f"/v1/connect/{c['connect_code']}", token=c["connect_secret"])["grant_token"]
        keyala.JOURNAL.unlink(missing_ok=True)

    def approve_pairing(self, code):
        api(f"/v1/me/connect/{code}/approve", {"policy": {"mode": "ask"}}, self.session)

    def pending(self):
        return api("/v1/me/requests?status=pending", token=self.session)

    def phone(self, action):
        """Decides the next waiting request, like the person on the phone."""
        def go():
            for _ in range(50):
                for r in self.pending():
                    api(f"/v1/me/requests/{r['id']}/{action}", {}, self.session)
                    return
                time.sleep(0.1)
        t = threading.Thread(target=go)
        t.start()
        self.addCleanup(t.join)

    def model(self):
        return run("status")[1]["models"][0]

    def test_approved_call_returns_untrusted_answer(self):
        code, s, _ = run("status")
        self.assertEqual((code, s["status"], s["vendor"]), (0, "connected", "gemini"))
        self.phone("approve")
        code, r, text = run("submit", "--model", s["models"][0], stdin="Review: 1+1=3 測試")
        self.assertEqual((code, r["status"], r["trusted"]), (0, "completed", False))
        self.assertTrue(r["content"]["choices"][0]["message"]["content"])
        self.assertNotIn(VAULT["token"], text)
        saved = keyala.JOURNAL.read_text()
        self.assertNotIn(VAULT["token"], saved)
        self.assertNotIn("測試", saved)
        self.assertEqual(run("get", r["request_id"])[1]["status"], "completed")

    def test_pending_then_get_does_not_resend(self):
        m = self.model()
        keyala.WAIT = 0.3
        self.addCleanup(setattr, keyala, "WAIT", 5)
        code, r, _ = run("submit", "--model", m, stdin="hello")
        self.assertEqual((code, r["status"]), (0, "pending"))
        self.assertTrue(r["expires_at"])
        self.assertEqual([p["id"] for p in self.pending()], [r["request_id"]])
        self.assertEqual(len(run("status")[1]["unresolved"]), 1)
        keyala.WAIT = 5
        self.phone("approve")
        self.assertEqual(run("get", r["request_id"])[1]["status"], "completed")
        self.assertEqual(run("status")[1]["unresolved"], [])

    def test_denied(self):
        m = self.model()
        self.phone("deny")
        code, r, _ = run("submit", "--model", m, stdin="hello")
        self.assertEqual((code, r["status"]), (1, "denied"))

    def test_lost_answer_is_found_not_resent(self):
        m, real, posts = self.model(), keyala.call, []

        def lossy(method, path, *a):
            r = real(method, path, *a)
            if method == "POST":
                posts.append(path)
                raise OSError("answer lost")
            return r
        keyala.call = lossy
        self.addCleanup(setattr, keyala, "call", real)
        self.phone("approve")
        self.assertEqual(run("submit", "--model", m, stdin="hello")[1]["status"], "completed")
        self.assertEqual(len(posts), 1)

    def test_no_connection_ends_unknown(self):
        m, real, sleep = self.model(), keyala.call, time.sleep

        def down(method, path, *a):
            if path == "/v1/agent/grant":
                return real(method, path, *a)
            raise OSError("down")
        keyala.call, keyala.time.sleep = down, lambda _: None
        self.addCleanup(setattr, keyala, "call", real)
        self.addCleanup(setattr, time, "sleep", sleep)
        code, r, _ = run("submit", "--model", m, stdin="hello")
        self.assertEqual((code, r["status"]), (1, "unknown"))
        keyala.call = real
        self.assertEqual(run("get", r["operation_id"])[1]["status"], "unknown")

    def test_refused_before_sending(self):
        self.assertIn("Allowed:", run("submit", "--model", "nope", stdin="x")[1]["message"])
        code, r, _ = run("submit", "--model", self.model(), stdin="x" * 40_000)
        self.assertEqual((code, r["status"], r["error"]), (1, "rejected", "input_too_large"))
        self.assertEqual(self.pending(), [])

    def test_revoked(self):
        gid = keyala.grant()["grant_id"]
        api(f"/v1/me/grants/{gid}", token=self.session, method="DELETE")
        code, r, _ = run("status")
        self.assertEqual((code, r["status"]), (1, "not_connected"))

    def test_expired_then_paired_again(self):
        gid = keyala.grant()["grant_id"]
        with contextlib.closing(sqlite3.connect(f"{self.tmp.name}/t.db", timeout=10)) as db, db:
            n = db.execute("UPDATE grants SET expires_at='2020-01-01T00:00:00.000Z' WHERE id=?", (gid,)).rowcount
        self.assertEqual(n, 1)
        code, r, _ = run("submit", "--model", "gemini-3.5-flash-lite", stdin="x")
        self.assertEqual((code, r["status"]), (1, "not_connected"))
        self.setUp()  # pairs again and replaces the stored token
        self.assertEqual(run("status")[1]["status"], "connected")

    def test_pair_script(self):
        script = ("import sys; sys.path.insert(0, sys.argv[1]); import pair; pair.SERVERS = (sys.argv[2],); "
                  "pair.CLIPBOARDS = (['tee', sys.argv[3]],); sys.argv = ['pair.py', '--vendor', 'gemini']; pair.main()")
        clip = Path(self.tmp.name) / "clip"
        # not a terminal: refuses before any network call
        r = subprocess.run([sys.executable, "-c", script, str(HERE), URL, str(clip)], stdin=subprocess.DEVNULL,
                           capture_output=True, text=True)
        self.assertIn("your own terminal", r.stderr)

        a, b = pty.openpty()
        p = subprocess.Popen([sys.executable, "-u", "-c", script, str(HERE), URL, str(clip)], stdin=b, stdout=b, stderr=b)
        os.close(b)
        seen = ""

        def until(pattern):
            nonlocal seen
            while not re.search(pattern, seen):
                seen += os.read(a, 4096).decode()
            return re.search(pattern, seen)
        self.approve_pairing(until(r"KY-\w{8}")[0])
        until("Press Enter to copy")
        self.assertNotIn("keyala_grant_", seen)
        os.write(a, b"\n")
        until("clear the clipboard")
        token = clip.read_text()
        self.assertEqual(api("/v1/agent/grant", token=token)["client_label"], "Muse")
        os.write(a, b"\n")
        p.wait(timeout=10)
        os.close(a)
        self.assertEqual((p.returncode, clip.read_text()), (0, ""))


if __name__ == "__main__":
    unittest.main()
