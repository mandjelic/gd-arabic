# SPDX-License-Identifier: GPL-3.0-or-later
"""Test the installed Windows program with isolated settings and a local AnkiConnect stub."""
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

HOST = "127.0.0.1"
SENTENCE = "ذهب الطلاب إلى المكتبة"
WORD = "طالب"
DECK = "Arabic Mining"
MODEL = "Arabic Sentence"


class AnkiConnect(BaseHTTPRequestHandler):
    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        action = request["action"]
        self.server.actions.append(action)
        if action == "addNote":
            self.server.notes.append(request["params"]["note"])
        result = {
            "version": 6, "modelNames": [MODEL], "deckNames": [DECK],
            "modelFieldNames": "Word Sentence Gloss Definition Root Info Audio SentenceAudio Thumbnail".split(),
            "modelTemplates": {"Card": {"Front": "{{Sentence}}", "Back": "{{Word}}{{Root}}{{Definition}}"}},
            "addNote": 123,
        }[action]
        data = json.dumps({"result": result, "error": None}).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def post(port, action, **params):
    connection = HTTPConnection(HOST, port, timeout=5)
    try:
        data = json.dumps({"action": action, "version": 6, "params": params})
        connection.request("POST", "/", data, {"Content-Type": "application/json"})
        reply = json.loads(connection.getresponse().read())
        assert reply["error"] is None, reply
        return reply["result"]
    finally:
        connection.close()


def assert_free(port):
    with socket.socket() as probe:
        probe.bind((HOST, port))


def lookup(exe, word=WORD, sentence=SENTENCE, *, expect_error=False):
    output = subprocess.check_output(
        [exe, "--word", word, "--sentence", sentence], timeout=10
    ).decode("utf-8")
    assert ("gda-error" in output) == expect_error, output[-500:]
    return output


def as_goldendict(exe, port, mode):
    if mode == "skip":
        assert "الطلاب" in lookup(exe)
        assert_free(port)
        return
    if mode == "manual":
        assert "الطلاب" in lookup(exe)
        assert post(port, "gd-arabic-ping") == {"goldendict": 0}
        return
    if mode == "occupied":
        with socket.socket() as other:
            other.bind((HOST, port))
            other.listen()
            page = lookup(exe, expect_error=True)
            assert "الطلاب" in page and f"{HOST}:{port}" in page
        return
    assert not lookup(exe, "book", "book")
    assert_free(port)
    if mode == "concurrent":
        with ThreadPoolExecutor(max_workers=3) as pool:
            assert all("الطلاب" in page for page in pool.map(lookup, [exe] * 3))
    else:
        assert "الطلاب" in lookup(exe)
    assert post(port, "gd-arabic-ping") == {"goldendict": os.getpid()}
    assert "الطلاب" in lookup(exe)
    note = {"deckName": DECK, "modelName": MODEL, "fields": {
        "gd-arabic-word": WORD, "gd-arabic-sentence": SENTENCE, "gd-arabic-definition": "student",
    }}
    assert post(port, "addNote", note=note) == 123


def check(root, exe, morph, anki):
    # A copy of Python with GoldenDict's executable name stands in for the Qt
    # parent. Use real Windows processes, pipes and TCP sockets on both sides.
    env = dict(os.environ, APPDATA=str(root), LOCALAPPDATA=str(root), PYTHONHOME=sys.base_prefix)
    env["PATH"] = str(Path(sys.executable).parent) + os.pathsep + env["PATH"]
    data = root / "gd-arabic"
    data.mkdir()
    shutil.copyfile(morph, data / "morph.idx")
    settings = data / "config.toml"
    default = f"[anki]\nconnect_port = {anki.server_port}\n"
    settings.write_text(default)
    config = root / "goldendict" / "config"
    config.parent.mkdir()
    config.write_text("<config><preferences/></config>")
    lists = root / "lists"
    lists.mkdir()
    (lists / "words.txt").write_text(WORD, encoding="utf-8")
    with socket.socket() as probe:
        probe.bind((HOST, 0))
        port = probe.getsockname()[1]
    subprocess.run([exe, "index", "--from-lists", lists], env=env, check=True, timeout=15)
    report = subprocess.check_output([exe, "setup-anki", "--listen-port", str(port)], env=env, timeout=15)
    assert b"starts automatically" in report
    enabled = config.read_text(encoding="utf-8")
    anki.actions.clear()

    def launch(mode, name="GoldenDict.exe"):
        host = root / name
        if not host.exists():
            shutil.copyfile(sys.executable, host)
        subprocess.run([host, "-X", "utf8", __file__, "--host", exe, str(port), mode],
                       env=env, check=True, timeout=30)

    # Ordinary CLI lookups, disabled export and external routers must stay idle.
    launch("skip", "reader.exe")
    config.write_text(enabled.replace('enabled="1"', 'enabled="0"'), encoding="utf-8")
    launch("skip")
    config.write_text(enabled, encoding="utf-8")
    settings.write_text(default + 'router_file = "external.py"\n')
    launch("skip")
    settings.write_text(default)
    launch("occupied")
    assert not anki.actions
    for mode, name in (("auto", "GoldenDict.exe"), ("concurrent", "goldendict-ng.exe")):
        print(f"Checking {mode} startup with {name}", flush=True)
        launch(mode, name)
        for attempt in range(100):
            try:
                assert_free(port)
                break
            except OSError:
                if attempt == 99:
                    raise
                time.sleep(0.05)
    assert len(anki.notes) == 2
    assert anki.actions == ["version", "modelNames", "deckNames", "modelFieldNames", "modelTemplates", "addNote"] * 2
    for note in anki.notes:
        assert note["fields"]["Sentence"] == "ذهب <b>الطلاب</b> إلى المكتبة", note
        assert "student" in note["fields"]["Definition"]
    with subprocess.Popen([exe, "--anki-receiver"], env=env, stderr=subprocess.PIPE) as manual:
        try:
            assert b"listening" in manual.stderr.readline()
            launch("manual")
            assert manual.poll() is None
        finally:
            manual.terminate()
    print("PASS  Windows receiver starts on lookup, exports, exits, restarts and respects manual use")


if __name__ == "__main__":
    if sys.argv[1] == "--host":
        as_goldendict(sys.argv[2], int(sys.argv[3]), sys.argv[4])
    else:
        with tempfile.TemporaryDirectory(prefix="gd receiver ") as tmp, HTTPServer((HOST, 0), AnkiConnect) as server:
            server.actions = []
            server.notes = []
            threading.Thread(target=server.serve_forever, daemon=True).start()
            try:
                check(Path(tmp), Path(sys.argv[1]).resolve(strict=True), sys.argv[2], server)
            finally:
                server.shutdown()
