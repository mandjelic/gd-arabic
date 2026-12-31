# SPDX-License-Identifier: GPL-3.0-or-later
"""Prove from inside the sandbox that nothing of the user can be reached, before GoldenDict is started there.

It ends with status 0 only if the home of the user and the folders where other disks are mounted are empty, no port
answers, no GoldenDict and no Anki can be seen, and there is no network but the sandbox's own loopback. It prints what
it has seen.
"""
import os
import socket
import subprocess
import sys

# AnkiConnect, two ports where a program between GoldenDict and Anki may listen, the DevTools of a browser, and the
# ports of the rehearsal: nothing of it may be there yet.
PORTS = (8765, 8766, 8767, 8771, 9222, 9333, 5900, 18765, 18766, 19222)

passed = True


def report(good, text):
    global passed
    passed = passed and good
    print(("ok: " if good else "FAIL: ") + text)


home = os.environ["GD_REAL_HOME"]
# A home below /mnt or /media is not there at all, because these two are hidden.
there = os.listdir(home) if os.path.isdir(home) else []
report(there == [], f"the home of the user, {home}, holds {there}")
# A disk that is mounted here can hold the home a second time, or a backup of it.
for folder in filter(os.path.isdir, ("/mnt", "/media")):
    report(os.listdir(folder) == [], f"{folder} holds {os.listdir(folder)}")
for folder in ("/tmp", "/run", f"/run/user/{os.getuid()}"):
    print(f"{folder} holds {sorted(os.listdir(folder))}")
for port in PORTS:
    with socket.socket() as client:
        client.settimeout(2)
        answer = client.connect_ex(("127.0.0.1", port))
    report(answer != 0, f"port {port}: {os.strerror(answer) if answer else 'somebody answers'}")
processes = subprocess.run(["ps", "-eo", "comm"], capture_output=True, text=True, check=True).stdout.split("\n")[1:-1]
report(not {"goldendict", "anki"} & set(processes), f"the processes are {processes}")
with open("/proc/net/dev", encoding="utf-8") as table:
    networks = [line.split(":")[0].strip() for line in table.readlines()[2:]]
report(networks == ["lo"], f"the network interfaces are {networks}")
for name in ("HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR", "TMPDIR"):
    value = os.environ.get(name, "not set")
    report(value.startswith("/tmp/sb/"), f"{name} is {value}")
for name in ("DBUS_SESSION_BUS_ADDRESS", "DISPLAY", "WAYLAND_DISPLAY"):
    report(name not in os.environ, f"{name} is {os.environ.get(name, 'not set')}")
print("PREFLIGHT " + ("PASSED" if passed else "FAILED"))
sys.exit(not passed)
