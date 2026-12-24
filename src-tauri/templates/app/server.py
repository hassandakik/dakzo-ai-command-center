"""Serves the page and passes its requests on. The data is kept in one file."""
import copy
import json
import os
import pathlib
import re
import threading
import traceback
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from app.answers import act, shown
from app.options import SIGN_IN
from app.pictures import kept, taken

PAGE = (pathlib.Path(__file__).parent / "page.html").read_bytes()
FILE = pathlib.Path(os.environ.get("DATA_FILE", "data.json"))
FOLDER = FILE.parent / "pictures"
HOST = os.environ.get("HOST", "127.0.0.1")
LOCK = threading.Lock()
DOOR = None
if SIGN_IN:
    from app.sign_in import Door

    # `localhost` alone may add the first person without the code of the terminal.
    DOOR = Door(FILE.parent / "people.json", HOST in ("127.0.0.1", "localhost", "::1"))
DATA = json.loads(FILE.read_text("utf-8")) if FILE.exists() else {}


def keep(data):
    """Written beside and then swapped, so a crash never leaves half a file."""
    global DATA
    beside = FILE.with_name(FILE.name + ".new")
    beside.write_text(json.dumps(data, indent=1), "utf-8")
    os.replace(beside, FILE)
    DATA = data


class Handler(BaseHTTPRequestHandler):
    def who(self):
        found = re.search(r"(?:^|; )key=([0-9a-f]{64})", self.headers.get("cookie") or "")
        self.key = found[1] if found else ""
        return DOOR.who(self.key) if DOOR else ""

    def answer(self, status, body, kind="application/json", cookie=None):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(data)))
        self.send_header("x-content-type-options", "nosniff")
        self.send_header("content-security-policy", "default-src 'self' 'unsafe-inline'; frame-ancestors 'none'")
        if cookie is not None:
            safe = "; Secure" if self.headers.get("x-forwarded-proto") == "https" else ""
            self.send_header("set-cookie", f"key={cookie}; HttpOnly; SameSite=Strict; Path=/; Max-Age={43200 if cookie else 0}{safe}")
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/health":
            self.answer(200, {"ok": True})
        elif path == "/actions":
            who = self.who()
            if DOOR and not who:
                self.answer(401, {"name": shown()["name"], "first": DOOR.first(), "code": DOOR.needs_code()})
            else:
                self.answer(200, {**shown(), "who": who, "signIn": SIGN_IN})
        elif path.startswith("/pictures/"):
            found = None if DOOR and not self.who() else kept(FOLDER, path)
            self.answer(200, *found) if found else self.answer(404, {"error": "not found"})
        elif path == "/":
            self.answer(200, PAGE, "text/html; charset=utf-8")
        else:
            self.answer(404, {"error": "not found"})

    def door(self, sent, who):
        if self.path == "/out":
            DOOR.out(self.key)
            return self.answer(200, {}, cookie="")
        if self.path == "/people":
            made = DOOR.add(sent.get("name"), sent.get("password")) if who else {"error": "Sign in first."}
            return self.answer(200 if who and "error" not in made else 409 if who else 401, made)
        end = DOOR.start(sent.get("name"), sent.get("password"), sent.get("code")) if self.path == "/start" else DOOR.sign_in(sent.get("name"), sent.get("password"))
        if "error" in end:
            return self.answer(409, end)
        return self.answer(200, {"name": end["name"]}, cookie=end["key"])

    def do_POST(self):
        # Only this page can send JSON; a form on another website cannot.
        if not (self.headers.get("content-type") or "").startswith("application/json"):
            return self.answer(415, {"error": "JSON is needed"})
        who = self.who()
        size = int(self.headers.get("content-length") or 0)
        if size > (6_000_000 if who or not DOOR else 10_000):
            return self.answer(413, {"error": "too long"})
        try:
            sent = json.loads(self.rfile.read(size))
            if DOOR and self.path in ("/start", "/in", "/out", "/people"):
                with LOCK:
                    return self.door(sent, who)
            if DOOR and not who:
                return self.answer(401, {"error": "Sign in first."})
            found = next((a for a in shown()["actions"] if a["title"] == sent.get("action")), None)
            if self.path != "/act" or not found:
                return self.answer(404, {"error": "no such action"})
            ready, store = taken(sent.get("input"), found["fields"])
            with LOCK:
                after = copy.deepcopy(DATA)
                end = act(sent["action"], ready, after, who)
                if end["ok"]:
                    store(FOLDER)
                    keep(after)
            self.answer(end["status"], end["body"])
        except Exception:
            traceback.print_exc()
            self.answer(500, {"error": "This did not work. The terminal shows why."})


if __name__ == "__main__":
    port = int(os.environ.get("PORT", "3000"))
    print(f"Open http://localhost:{port}", flush=True)
    ThreadingHTTPServer((HOST, port), Handler).serve_forever()
