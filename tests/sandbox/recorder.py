# SPDX-License-Identifier: GPL-3.0-or-later
"""Stand in for AnkiConnect: write every request down, and answer that the note was added.

usage: recorder.py PORT FILE     FILE gets one JSON object for each request, each on a line of its own
"""
import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT, FILE = int(sys.argv[1]), sys.argv[2]


class Recorder(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        with open(FILE, "a", encoding="utf-8") as log:
            print(json.dumps({"body": body.decode()}, ensure_ascii=False), file=log)
        answer = b'{"result": 1, "error": null}'
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer)

    def log_message(self, *_):
        pass


HTTPServer(("127.0.0.1", PORT), Recorder).serve_forever()
