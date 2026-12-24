"""Serves the page and passes its requests on. The data is kept in one file."""
import copy
import json
import os
import pathlib
import threading
import traceback
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from app.answers import act, shown

PAGE = (pathlib.Path(__file__).parent / "page.html").read_bytes()
FILE = pathlib.Path(os.environ.get("DATA_FILE", "data.json"))
LOCK = threading.Lock()
DATA = json.loads(FILE.read_text("utf-8")) if FILE.exists() else {}


def keep(data):
    """Written beside and then swapped, so a crash never leaves half a file."""
    global DATA
    beside = FILE.with_name(FILE.name + ".new")
    beside.write_text(json.dumps(data, indent=1), "utf-8")
    os.replace(beside, FILE)
    DATA = data


class Handler(BaseHTTPRequestHandler):
    def answer(self, status, body, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(data)))
        self.send_header("x-content-type-options", "nosniff")
        self.send_header("content-security-policy", "default-src 'self' 'unsafe-inline'; frame-ancestors 'none'")
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/health":
            self.answer(200, {"ok": True})
        elif path == "/actions":
            self.answer(200, shown())
        elif path == "/":
            self.answer(200, PAGE, "text/html; charset=utf-8")
        else:
            self.answer(404, {"error": "not found"})

    def do_POST(self):
        # Only this page can send JSON; a form on another website cannot.
        if not (self.headers.get("content-type") or "").startswith("application/json"):
            return self.answer(415, {"error": "JSON is needed"})
        size = int(self.headers.get("content-length") or 0)
        if size > 100_000:
            return self.answer(413, {"error": "too long"})
        try:
            sent = json.loads(self.rfile.read(size))
            if self.path != "/act" or not any(a["title"] == sent["action"] for a in shown()["actions"]):
                return self.answer(404, {"error": "no such action"})
            with LOCK:
                after = copy.deepcopy(DATA)
                end = act(sent["action"], sent.get("input"), after)
                if end["ok"]:
                    keep(after)
            self.answer(end["status"], end["body"])
        except Exception:
            traceback.print_exc()
            self.answer(500, {"error": "This did not work. The terminal shows why."})


if __name__ == "__main__":
    port = int(os.environ.get("PORT", "3000"))
    print(f"Open http://localhost:{port}", flush=True)
    ThreadingHTTPServer((os.environ.get("HOST", "127.0.0.1"), port), Handler).serve_forever()
