# SPDX-License-Identifier: GPL-3.0-or-later
"""A small client for the DevTools of Chromium, which shows GoldenDict's pages. Only the standard library is used."""
import base64
import json
import os
import socket
import struct
import time
import urllib.request

ADDRESS = ("127.0.0.1", 19222)


class CDP:
    def __init__(self):
        self.socket, self.buffer, self.calls = None, b"", 0

    def pages(self):
        with urllib.request.urlopen("http://%s:%d/json/list" % ADDRESS, timeout=5) as response:
            return [target for target in json.load(response) if target["type"] == "page"]

    def wait_for_pages(self, timeout=90):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            try:
                if self.pages():
                    return
            except OSError:
                pass
            time.sleep(0.5)
        raise TimeoutError("GoldenDict shows no page: its DevTools do not answer")

    def connect(self, page):
        """Talk to this page from now on (a WebSocket, RFC 6455)."""
        self.close()
        self.socket = socket.create_connection(ADDRESS, timeout=30)
        path = "/" + page["webSocketDebuggerUrl"].split("/", 3)[3]
        key = base64.b64encode(os.urandom(16)).decode()
        self.socket.sendall((
            f"GET {path} HTTP/1.1\r\nHost: {ADDRESS[0]}:{ADDRESS[1]}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
        self.buffer = b""
        while b"\r\n\r\n" not in self.buffer:
            self.buffer += self.receive()
        head, self.buffer = self.buffer.split(b"\r\n\r\n", 1)
        if b" 101 " not in head.split(b"\r\n")[0]:
            raise ConnectionError(f"DevTools refused the connection: {head[:200]!r}")

    def receive(self):
        data = self.socket.recv(65536)
        if not data:
            raise ConnectionError("DevTools closed the connection")
        return data

    def read(self, length):
        while len(self.buffer) < length:
            self.buffer += self.receive()
        data, self.buffer = self.buffer[:length], self.buffer[length:]
        return data

    def send_frame(self, opcode, data):
        length = len(data)
        if length < 126:
            size = bytes([0x80 | length])
        elif length < 65536:
            size = bytes([0x80 | 126]) + struct.pack(">H", length)
        else:
            size = bytes([0x80 | 127]) + struct.pack(">Q", length)
        mask = os.urandom(4)
        masked = bytes(byte ^ mask[at % 4] for at, byte in enumerate(data))
        self.socket.sendall(bytes([0x80 | opcode]) + size + mask + masked)

    def receive_message(self):
        data = b""
        while True:
            first, second = self.read(2)
            length = second & 0x7F
            if length == 126:
                length = struct.unpack(">H", self.read(2))[0]
            elif length == 127:
                length = struct.unpack(">Q", self.read(8))[0]
            part = self.read(length)
            opcode = first & 0x0F
            if opcode == 8:
                raise ConnectionError("DevTools closed the connection")
            if opcode == 9:  # A ping, which wants a pong.
                self.send_frame(10, part)
            elif opcode in (0, 1):
                data += part
                if first & 0x80:
                    return json.loads(data)

    def call(self, method, **parameters):
        self.calls += 1
        self.send_frame(1, json.dumps({"id": self.calls, "method": method, "params": parameters}).encode())
        while True:
            message = self.receive_message()
            if message.get("id") == self.calls:
                if "error" in message:
                    raise RuntimeError(f"{method}: {message['error']}")
                return message["result"]

    def eval(self, expression):
        """The value of a JavaScript expression in the page."""
        result = self.call("Runtime.evaluate", expression=expression, returnByValue=True)
        if "exceptionDetails" in result:
            raise RuntimeError(f"JavaScript: {result['exceptionDetails']}")
        return result["result"].get("value")

    def close(self):
        if self.socket:
            self.socket.close()
            self.socket = None
