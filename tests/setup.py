# SPDX-License-Identifier: GPL-3.0-or-later
"""Smoke test for installed Linux and Windows packages, using a synthetic multilingual profile."""
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

binary = Path(sys.argv[1]).resolve(strict=True)

with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    config = root / "config"
    shutil.copyfile(sys.argv[2], root / "morph.idx")
    ar, ja = "a" * 32, "b" * 32
    original = f"""<config>
    <dictionaryOrder><dictionary name="Arabic words">{ar}</dictionary></dictionaryOrder>
    <groups><group id="1" name="日本語"><dictionary name="Japanese">{ja}</dictionary></group></groups>
    <programs/><hunspell/><preferences><ignoreDiacritics>1</ignoreDiacritics>
    <ankiConnectServer enabled="1"><port>18766</port><deck>Japanese</deck></ankiConnectServer>
    </preferences></config>""".encode()
    config.write_bytes(original)
    for key, word in [(ar, "طالب"), (ja, "学生")]:
        data = word.encode() + b"\0"
        (root / (key + "_HW_x")).write_bytes(
            struct.pack("<8sIII", b"GDBTHDW0", 3, 1, 20 + len(data)) + data + bytes(4)
        )

    def run(command, *args):
        subprocess.run([binary, command, "--data-dir", root, "--gd-config", config, "--config", root / "empty.toml", *args],
                       check=True, timeout=90)

    options = ["--gd-index-dir", root]
    run("setup", *options, "--dry-run")
    assert config.read_bytes() == original
    run("setup", *options, "--yes")
    installed = config.read_bytes()
    doc = ET.fromstring(installed)
    assert doc.findtext("groups/group[@name='日本語']/dictionary") == ja
    assert [d.text for d in doc.findall("groups/group[@name='Arabic']/dictionary")][1:-1] == [ar]
    assert doc.findtext("preferences/ankiConnectServer/deck") == "Japanese"
    assert doc.findtext("preferences/ignoreDiacritics") == "1"
    run("setup", *options, "--yes")
    assert config.read_bytes() == installed
    run("uninstall")
    assert config.read_bytes() == original
