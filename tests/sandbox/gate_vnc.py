# SPDX-License-Identifier: GPL-3.0-or-later
"""A small client for the VNC server that is GoldenDict's screen in the sandbox (Qt's platform plugin `vnc`).

A key that DevTools sends goes to the page, and GoldenDict's shortcuts do not see it. A key or a mouse button from here
comes to Qt in the way of a real keyboard and mouse (the RFB protocol, RFC 6143).
"""
import socket
import struct
import time

ADDRESS = ("127.0.0.1", 5900)
CONTROL, SHIFT = 0xFFE3, 0xFFE1
PAUSE = 0.08


class VNC:
    def __init__(self):
        self.socket = socket.create_connection(ADDRESS, timeout=10)
        self.read(12)  # The version of the server.
        self.socket.sendall(b"RFB 003.003\n")
        self.read(4)  # The security type: none.
        self.socket.sendall(b"\x01")  # Others may use the screen at the same time.
        self.read(20)  # The size of the screen and its colours.
        name_length = struct.unpack(">I", self.read(4))[0]
        self.read(name_length)

    def read(self, length):
        data = b""
        while len(data) < length:
            part = self.socket.recv(length - len(data))
            if not part:
                raise ConnectionError("GoldenDict closed its VNC screen")
            data += part
        return data

    def key(self, key, down):
        self.socket.sendall(struct.pack(">BBHI", 4, down, 0, key))
        time.sleep(PAUSE)

    def shortcut(self, *keys):
        """Press the keys one after the other, and let them go in the opposite order."""
        for key in keys:
            self.key(key, True)
        for key in reversed(keys):
            self.key(key, False)

    def pointer(self, x, y, pressed=False):
        self.socket.sendall(struct.pack(">BBHH", 5, pressed, round(x), round(y)))
        time.sleep(PAUSE)

    def drag(self, start, end, steps=6):
        """Press the left button at `start`, move to `end`, and let go."""
        self.pointer(*start)
        self.pointer(*start, pressed=True)
        for step in range(1, steps + 1):
            self.pointer(*(a + (b - a) * step / steps for a, b in zip(start, end)), pressed=True)
        self.pointer(*end)

    def close(self):
        self.socket.close()
