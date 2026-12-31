# SPDX-License-Identifier: GPL-3.0-or-later
"""Test the Anki receiver with isolated settings and a local AnkiConnect stub.

Windows CI runs this on the installed program, and tests/receiver.rs runs it on Linux.
"""
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

WINDOWS = os.name == "nt"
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
        time.sleep(self.server.delay)
        if action == "addNote":
            self.server.notes.append(request["params"]["note"])
        result = {
            "version": 6, "modelNames": [MODEL], "deckNames": [DECK],
            "modelFieldNames": "Word Sentence Gloss Definition Root Info Audio SentenceAudio Thumbnail".split(),
            "modelTemplates": {"Card": {
                "Front": "{{Sentence}}{{^Sentence}}{{Word}}{{/Sentence}}",
                "Back": "{{Word}}{{Root}}{{Definition}}",
            }},
            "addNote": 123,
        }[action]
        data = json.dumps({"result": result, "error": None}).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        try:
            self.wfile.write(data)
        except ConnectionError:
            pass  # The receiver stopped waiting for a slow answer.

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
        if not WINDOWS:
            # Closed connections still count without this. A listener always does.
            probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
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
    if mode == "setup":
        result = subprocess.run([exe, "setup-anki", "--listen-port", str(port + 1 if port < 65535 else port - 1)],
                                capture_output=True, timeout=15)
        assert result.returncode and b"quit GoldenDict" in result.stderr, result
        return
    if mode == "restart":
        # The previous GoldenDict quit during an export that is still waiting for Anki.
        assert "الطلاب" in lookup(exe)
        assert post(port, "gd-arabic-ping") == {"goldendict": os.getpid()}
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
    if mode == "quit":
        body = json.dumps({"action": "addNote", "version": 6, "params": {"note": note}}).encode()
        with socket.create_connection((HOST, port)) as abandoned:
            abandoned.sendall(b"POST / HTTP/1.1\r\nHost: %s:%d\r\nContent-Type: application/json\r\n"
                              b"Content-Length: %d\r\n\r\n" % (HOST.encode(), port, len(body)) + body)
            time.sleep(0.3)
        return
    if mode == "slow":
        with ThreadPoolExecutor(max_workers=1) as pool:
            started = time.monotonic()
            export = pool.submit(post, port, "addNote", note=note)
            time.sleep(0.3)
            # Neither the export nor silent and broken connections may keep a lookup waiting.
            silent = [socket.create_connection((HOST, port)) for _ in range(4)]
            for _ in range(20):
                broken = socket.create_connection((HOST, port))
                broken.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("hh" if WINDOWS else "ii", 1, 0))
                broken.close()
            assert "الطلاب" in lookup(exe)
            assert not export.done()
            try:
                export.result()
            except AssertionError as error:
                assert "AnkiConnect" in str(error) or "too slowly" in str(error), error
            else:
                raise AssertionError("a slow export succeeded")
            # GoldenDict waits 3 seconds.
            assert time.monotonic() - started < 3
            for connection in silent:
                connection.close()
        return
    if mode == "late":
        # The time to receive the request counts too. Anki would have saved this card after 3 seconds.
        body = json.dumps({"action": "addNote", "version": 6, "params": {"note": note}}).encode()
        with socket.create_connection((HOST, port), timeout=5) as slow:
            slow.sendall(b"POST / HTTP/1.1\r\nHost: %s:%d\r\nContent-Type: application/json\r\n"
                         b"Content-Length: %d\r\n\r\n" % (HOST.encode(), port, len(body)))
            time.sleep(1.5)
            slow.sendall(body)
            reply = slow.makefile("rb").read()
            assert b"AnkiConnect" in reply or b"too slowly" in reply, reply
        return
    assert post(port, "addNote", note=note) == 123


def check(root, exe, morph, anki):
    # A copy of Python with GoldenDict's executable name stands in for the Qt
    # parent. Use real processes, pipes and TCP sockets on both sides.
    env = dict(os.environ, PYTHONHOME=sys.base_prefix)
    for name in "APPDATA LOCALAPPDATA XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME".split():
        env[name] = str(root)
    env["PATH"] = str(Path(sys.executable).parent) + os.pathsep + env["PATH"]
    data = root / "gd-arabic"
    data.mkdir()
    shutil.copyfile(morph, data / "morph.idx")
    programs = root / "programs"
    programs.mkdir()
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

    def wait_until_free():
        for attempt in range(100):
            try:
                assert_free(port)
                break
            except OSError:
                if attempt == 99:
                    raise
                time.sleep(0.05)

    def launch(mode, name="GoldenDict.exe"):
        host = programs / (name if WINDOWS else name.removesuffix(".exe").lower())
        if not host.exists():
            shutil.copy(sys.executable, host)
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
        wait_until_free()
    assert len(anki.notes) == 2
    assert anki.actions == ["version", "modelNames", "deckNames", "modelFieldNames", "modelTemplates", "addNote"] * 2
    for note in anki.notes:
        assert note["fields"]["Sentence"] == "ذهب <b>الطلاب</b> إلى المكتبة", note
        assert "student" in note["fields"]["Definition"]

    launch("setup")
    print("Checking a slow Anki, broken connections and a restart during an export", flush=True)
    failure = "last Anki export: failed"
    doctor = lambda: subprocess.run([exe, "doctor"], env=env, capture_output=True, timeout=15).stdout.decode("utf-8")
    assert failure not in doctor()
    anki.delay = 0.6
    launch("slow")
    assert failure in doctor()
    wait_until_free()
    anki.delay = 0.3
    launch("late")
    wait_until_free()
    anki.delay = 0.6
    launch("quit")
    launch("restart")
    time.sleep(3)
    # GoldenDict had given up on these, so nothing may be saved after all.
    assert len(anki.notes) == 2, anki.actions
    anki.delay = 0
    wait_until_free()
    launch("auto")
    assert len(anki.notes) == 3
    assert failure not in doctor()
    if not WINDOWS:
        print("PASS  receiver starts on lookup, exports, exits and restarts, also with a slow Anki")
        return
    wait_until_free()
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
        with tempfile.TemporaryDirectory(prefix="gd receiver ") as tmp, ThreadingHTTPServer((HOST, 0), AnkiConnect) as server:
            server.actions = []
            server.delay = 0
            server.notes = []
            threading.Thread(target=server.serve_forever, daemon=True).start()
            try:
                check(Path(tmp), Path(sys.argv[1]).resolve(strict=True), sys.argv[2], server)
            finally:
                server.shutdown()
