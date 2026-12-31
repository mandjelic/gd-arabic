# SPDX-License-Identifier: GPL-3.0-or-later
"""Real Anki, only AnkiConnect, and the same GoldenDict fixtures as the router rehearsal."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time
import urllib.request

from gate_driver import Gate, STUDENT, words
from gdlib import one

SB = Path("/tmp/sb")
PROGRAM = sys.argv[1]
CONFIG = SB / "xdg/config/goldendict/config"
DECK = "Arabic Mining"
MODEL = "Arabic Sentence"
FIELDS = ["Word", "Sentence", "Gloss", "Definition", "Root", "Info", "Audio", "SentenceAudio", "Thumbnail"]

if (Path.cwd() != SB or Path.home() != SB / "home" or not os.getenv("GD_REAL_HOME")
        or Path(__file__).parent != Path("/tmp/harness") or not __debug__):
    raise SystemExit("Use gate.sh --fresh-anki inside its isolated test environment")


def ask(action, **params):
    body = json.dumps(dict(action=action, params=params, version=6)).encode()
    with urllib.request.urlopen("http://127.0.0.1:8765", body, timeout=4) as response:
        reply = json.load(response)
    assert reply["error"] is None, reply
    return reply["result"]


def run(*args):
    return subprocess.check_output([PROGRAM, *args], text=True, timeout=15)


def refuse(*args, message):
    result = subprocess.run([PROGRAM, "setup-anki", *args], capture_output=True, text=True, timeout=10)
    assert result.returncode == 1 and message in result.stderr, result


def init():
    import anki.lang
    from aqt.profiles import ProfileManager
    anki.lang.set_lang("en")
    pm = ProfileManager(ProfileManager.get_created_base_folder(str(SB / "Anki2")))
    pm.setupMeta()
    pm.setLang("en")
    assert len(pm.profiles()) == 1
    assert not (SB / "assets/anki").exists()
    assert not (SB / "xdg/config/gd-arabic/config.toml").exists()
    original = CONFIG.read_bytes()
    refuse(message="AnkiConnect")
    assert original == CONFIG.read_bytes()


def setup():
    for attempt in range(100):
        try:
            assert ask("version") >= 6
            break
        except (OSError, AssertionError):
            if attempt == 99:
                raise
            time.sleep(0.25)
    original = CONFIG.read_bytes()
    backup = CONFIG.with_name("config.before-gd-arabic-anki")
    before = set(ask("modelNames"))
    assert MODEL not in before and ask("deckNames") == ["Default"]
    assert ask("findNotes", query="") == []
    sample = SB / "example.toml"
    sample.write_text('[anki]\nmodel = "Basic"\n')
    basic = ask("modelFieldNames", modelName="Basic")
    refuse("--config", sample, message="incompatible fields")
    assert ask("modelFieldNames", modelName="Basic") == basic
    sample.write_text('[anki]\nrouter_file = "/example/router"\n')
    refuse("--config", sample, message="external router")
    assert "would create" in run("setup-anki", "--config", sample, "--collection-only",
                                 "--gd-config", SB / "missing", "--dry-run")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 8767))
        sock.listen()
        refuse(message="cannot listen")
    assert "would create" in run("setup-anki", "--dry-run")
    assert set(ask("modelNames")) == before and ask("deckNames") == ["Default"]
    assert original == CONFIG.read_bytes() and not backup.exists()
    # Exercise combined setup and rollback against a separate GoldenDict file.
    # The new sandbox collection is kept when the connection is undone.
    isolated = SB / "guided-config"
    isolated.write_bytes(original)
    assert "Ready." in run("setup", "--yes", "--anki", "--gd-config", isolated)
    assert b"gd-arabic-sentence" in isolated.read_bytes()
    run("uninstall", "--gd-config", isolated)
    assert isolated.read_bytes() == original and CONFIG.read_bytes() == original
    print(run("setup-anki"), end="")
    assert backup.read_bytes() == original and backup.stat().st_mode & 0o077 == 0
    installed = CONFIG.read_bytes()
    assert b"gd-arabic-sentence" in installed
    assert ask("modelFieldNames", modelName=MODEL) == FIELDS
    assert "Noto Naskh Arabic" in ask("modelStyling", modelName=MODEL)["css"]
    assert "already uses" in run("setup-anki")
    assert CONFIG.read_bytes() == installed and backup.read_bytes() == original
    assert "ready" in run("setup-anki", "--collection-only", "--config", sample)
    assert CONFIG.read_bytes() == installed
    # Changing ports preserves the original backup and the previous setup.
    run("setup-anki", "--listen-port", "18767")
    assert b"<port>18767</port>" in CONFIG.read_bytes()
    assert backup.read_bytes() == original and Path(str(backup) + ".1").read_bytes() == installed
    run("setup-anki", "--listen-port", "8767")
    assert CONFIG.read_bytes() == installed
    assert set(ask("modelNames")) == before | {MODEL}
    assert set(ask("deckNames")) == {"Default", DECK} and ask("findNotes", query="") == []
    assert "built-in Anki receiver" in run("doctor")
    closed()
    print("PASS  Anki closed, incompatible model, occupied port and existing router")
    print("PASS  dry run, new collection, backups, repeat setup, port changes and read-only doctor")


def closed():
    for _ in range(80):
        with socket.socket() as sock:
            sock.settimeout(0.25)
            if sock.connect_ex(("127.0.0.1", 8767)):
                return
        time.sleep(0.05)
    raise AssertionError("receiver still running")


def export():
    gate = Gate()
    refuse("--listen-port", "18767", message="quit GoldenDict")
    gate.open_student()
    assert not gate.gd.js("document.querySelector('.gda-error')?.innerText")
    count = 0

    def send(dictionary):
        nonlocal count
        gate.plus(dictionary)()
        replies = gate.answers.new(wait_for=1, timeout=6)
        assert len(replies) == 1, replies
        answer = json.loads(replies[0].removeprefix("Anki response: "))
        assert answer["error"] is None and isinstance(answer["result"], int), answer
        count += 1
        assert len(ask("findNotes", query="")) == count
        note, = ask("notesInfo", notes=[answer["result"]])
        card, = ask("cardsInfo", cards=note["cards"])
        assert note["modelName"] == MODEL and note["tags"] == ["gd-arabic"]
        assert card["deckName"] == DECK
        fields = {key: entry["value"] for key, entry in note["fields"].items()}
        assert (fields["Sentence"] or fields["Word"]) in card["question"]
        assert fields["Sentence"] in card["answer"]
        assert fields["Root"] and fields["Root"] in card["answer"]
        assert fields["Definition"] and fields["Definition"] in card["answer"]
        assert fields["Definition"] not in card["question"]
        assert all(fields[key] == "" for key in ("Audio", "SentenceAudio", "Thumbnail"))
        return fields

    fields = send("GATE-W2")
    assert {key: fields[key] for key in STUDENT} == STUDENT, fields
    assert "ART[W2:" in fields["Definition"] and "W1:" not in fields["Definition"], fields
    print("PASS  first (+) saved one rendered student card with the selected dictionary")

    gate.gd.lookup("I saw الطلاب today", "Arabic")
    gate.gd.follow(gate.word_link(1))
    fields = send("GATE-W2")
    assert fields["Sentence"] == "I saw <b>الطلاب</b> today", fields
    # The unmarked spelling can also be the verb طالَب.
    gate.gd.lookup(words.TALIB_KASRA, "Arabic")
    fields = send("GATE-W2")
    assert fields["Sentence"] == "" and fields["Word"] == STUDENT["Word"], fields
    print("PASS  mixed-language context and single-word fallback on rendered cards")

    science, flag = words.ILM_SPELLINGS[1:3]
    gate.gd.lookup(f"هذا {science} مفيد", "Arabic")
    gate.gd.follow(gate.word_link(2))
    fold = one(f"#gd-{gate.ids['GATE-W2']} .gda-other")
    gate.gd.click(f"{fold}.querySelector('summary')")
    gate.select_text(fold, flag)
    fields = send("GATE-W2")
    assert fields["Definition"] == flag and fields["Word"] == science, fields
    assert fields["Sentence"] == f"هذا <b>{science}</b> مفيد"
    print("PASS  explicit selection overrides the full article")

    sentence = "بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ"
    gate.gd.lookup(sentence, "Arabic")
    gate.gd.follow(gate.word_link(1))
    assert "ب + اسم" in gate.line()["lines"][0]
    fields = send("GATE-W3")
    assert fields["Word"] == "اِسْم" and fields["Sentence"] == sentence.replace("بِسْمِ", "<b>بِسْمِ</b>")
    assert fields["Root"] == "سمو", fields
    assert "first-sense" in fields["Definition"] and "other-reading" not in fields["Definition"]
    assert "ب + اسم" in fields["Info"], fields
    print("PASS  بِسْمِ preserves the marks, restored dictionary form and preferred entry")


def reopened():
    gate = Gate(session=3)
    gate.open_student()
    gate.plus("GATE-W2")()
    assert len(gate.answers.new(wait_for=1, timeout=6)) == 1
    assert len(ask("findNotes", query=f'deck:"{DECK}" note:"{MODEL}"')) == 6
    print("PASS  receiver stops with GoldenDict and restarts on lookup")


{"init": init, "setup": setup, "export": export, "closed": closed, "reopened": reopened}[sys.argv[2]]()
