# SPDX-License-Identifier: GPL-3.0-or-later
"""Stand in for the program between GoldenDict and AnkiConnect, with the function `arabic` that gd-arabic brings for it.

usage: gate_router.py HOOK PORT ANKI_PORT FILE

HOOK is router_hook.py. FILE gets one JSON object for each request: what came in, what the function made of it, and the
answer. Nothing else sees what GoldenDict itself has sent and what it was told.
"""
import importlib.util
import json
import sys
import urllib.request
from http.server import BaseHTTPRequestHandler, HTTPServer

HOOK, PORT, ANKI_PORT, FILE = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]

spec = importlib.util.spec_from_file_location("router_hook", HOOK)
hook = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hook)


def forward(body):
    request = urllib.request.Request(f"http://127.0.0.1:{ANKI_PORT}", body, {"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=10) as response:
        return response.read()


class Router(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        rewritten = hook.arabic(body)
        if isinstance(rewritten, str):
            answer = json.dumps({"result": None, "error": rewritten}).encode()
        else:
            answer = forward(body if rewritten is None else rewritten)
        made = rewritten.decode() if isinstance(rewritten, bytes) else rewritten
        with open(FILE, "a", encoding="utf-8") as log:
            line = {"incoming": body.decode(), "hook": made, "answer": answer.decode()}
            print(json.dumps(line, ensure_ascii=False), file=log)
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer)

    def log_message(self, *_):
        pass


HTTPServer(("127.0.0.1", PORT), Router).serve_forever()
