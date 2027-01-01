# SPDX-License-Identifier: GPL-3.0-or-later
"""Test how add-to-goldendict.py treats GoldenDict's settings file, when all is well and when something is wrong.

usage: gate_cfgtest.py SCRIPT CONFIG FOLDER

CONFIG is a file that GoldenDict has written, with one group, which has the id 1. It is only read: the tests work with
copies in FOLDER, which must not exist yet. No GoldenDict may run. It prints a line for each test, and it ends with
status 1 if one fails.
"""
import os
import pathlib
import runpy
import re
import resource
import shutil
import subprocess
import sys
from unittest.mock import patch
import xml.etree.ElementTree as ElementTree

SCRIPT, CONFIG, FOLDER = (pathlib.Path(argument) for argument in sys.argv[1:])
PROGRAM_ID = "f1efccda16cd26b92431d73db9783d70"  # The MD5 of `gd-arabic`.
PROGRAM = (
    f'  <program commandLine="/opt/gd-arabic --word %GDWORD%" enabled="1" icon="" id="{PROGRAM_ID}" name="gd-arabic"'
    ' type="2"/>\n'
)
GROUP = (
    '  <group icon="" id="2" name="Arabic">\n'
    f'   <dictionary name="gd-arabic">{PROGRAM_ID}</dictionary>\n'
    '   <dictionary name="First">aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</dictionary>\n'
    '   <dictionary name="A=B &amp; &lt;C&gt; &quot;D&quot;">bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</dictionary>\n'
    "  </group>\n"
)
ENABLED = "  <enabled>ar_GDARABIC</enabled>\n"

failed = False


def report(what, expectations, seen):
    """Print whether everything that a test expects does hold, and what was seen if it does not."""
    global failed
    broken = [expectation for expectation, holds in expectations.items() if not holds]
    failed = failed or bool(broken)
    print(f"FAIL  {what}. Not true: {'; '.join(broken)}. Seen: {seen!r}" if broken else f"ok    {what}")


def changed(text, old, new):
    """The text with this one place changed."""
    if text.count(old) != 1:
        sys.exit(f"{CONFIG} does not have {old!r} exactly once")
    return text.replace(old, new)


# The real file can hold the key of an account. So here is a line that must never be printed.
OLD = changed(CONFIG.read_text(encoding="utf-8"), "</config>", " <key>SECRET</key>\n</config>")


def with_new_lines(text, group=GROUP):
    """The text as the script has to leave it."""
    for name, lines in (("programs", PROGRAM), ("groups", group), ("hunspell", ENABLED)):
        text = changed(text, f" </{name}>\n", f"{lines} </{name}>\n")
    return text


def settings(text=OLD, mode=0o600):
    """A settings file in a new folder of its own."""
    config = FOLDER / str(len(list(FOLDER.iterdir()))) / "config"
    config.parent.mkdir()
    config.write_bytes(text if isinstance(text, bytes) else text.encode())
    config.chmod(mode)
    return config


def run(config, *more, program="gd-arabic", group="Arabic", before=None):
    call = [
        sys.executable, "-B", SCRIPT, "--config", config, "--program-name", program, "--group", group,
        "--command", "/opt/gd-arabic --word %GDWORD%", "--hunspell", "ar_GDARABIC",
        "--member", "First=" + "a" * 32, "--member", 'A=B & <C> "D"=' + "b" * 32, *more,
    ]
    return subprocess.run(call, capture_output=True, text=True, preexec_fn=before)


def files(config):
    """The files in the folder of this one, each with its content, its rights and the time of its last change."""
    return {
        file.name: (file.read_bytes(), oct(file.stat().st_mode & 0o7777), file.stat().st_mtime_ns)
        for file in config.parent.iterdir() if file.is_file()
    }


def goes_through(what, config, text, **options):
    """The script has to change the file into this text, and to keep the old one. Returns what it has printed."""
    old = files(config)["config"]
    done = run(config, **options)
    new = files(config)
    report(what, {
        "status 0": done.returncode == 0,
        "the new lines are there, and all others are as they were": new["config"][0] == text.encode(),
        "the file has the rights of the old one": new["config"][1] == old[1],
        "the backup is the old file, with its rights and its time": new.get("config.before-gd-arabic") == old,
        "there is no third file": len(new) == 2,
        "nothing else of the file was printed": "SECRET" not in done.stdout + done.stderr,
    }, (done, new))
    return done.stdout


def refuses(what, config, reason, **options):
    """The script has to end with status 1 and one line that gives this reason, and to leave everything as it is."""
    old = files(config)
    done = run(config, **options)
    report(f"{what}: {done.stderr.strip()}", {
        "status 1": done.returncode == 1,
        "there is one line": done.stdout == "" and done.stderr.count("\n") == 1,
        f"it says: {reason}": reason in done.stderr,
        "nothing was changed": files(config) == old,
        "nothing of the file was printed": "SECRET" not in done.stderr,
    }, (done, files(config)))


def longest_file(size):
    """No file can become longer than this. So a write fails in the middle of a file, as on a full disk."""
    return lambda: resource.setrlimit(resource.RLIMIT_FSIZE, (size, size))


def the_ordinary_way():
    config = settings()
    backup = config.with_name("config.before-gd-arabic")
    dry_run = run(config, "--dry-run")
    report("a dry run prints the new lines and writes nothing", {
        "status 0": dry_run.returncode == 0,
        "it prints the lines": dry_run.stdout == PROGRAM + GROUP + ENABLED,
        "it writes nothing": list(files(config)) == ["config"] and config.read_text() == OLD,
    }, (dry_run, files(config)))
    printed = goes_through("a real run", config, with_new_lines(OLD))
    report("it prints the same lines as the dry run", {"the same": printed == dry_run.stdout}, printed)
    refuses("a second run", config, "has a program with the name gd-arabic already")
    shutil.copy2(backup, config)
    goes_through("a run after the backup was put back", config, with_new_lines(OLD))
    config.write_text(OLD)
    backup.write_text("#" + OLD[1:])
    refuses("a backup with one other byte", config, str(backup))


def files_of_all_kinds():
    for mask, mode in ((0o022, 0o644), (0o022, 0o666), (0o077, 0o644), (0o000, 0o600)):
        goes_through(f"a file with the rights {mode:o}, with the umask {mask:03o}", settings(mode=mode),
                     with_new_lines(OLD), before=lambda: os.umask(mask))
    goes_through("no line break at the end", settings(OLD.rstrip("\n")), with_new_lines(OLD).rstrip("\n"))

    config = settings()
    config.with_name("config.new-gd-arabic").write_text("a part of a file")
    goes_through("a file is left from a run that was cut off", config, with_new_lines(OLD))

    config = settings()
    link = config.parent / "folder" / "link"
    link.parent.mkdir()
    link.symlink_to(config)
    old = files(config)["config"]
    done = run(link)
    report("a symbolic link stays one, and the file that it leads to is changed", {
        "status 0": done.returncode == 0,
        "the link is one": link.is_symlink() and link.resolve() == config.resolve(),
        "the file is changed": config.read_text() == with_new_lines(OLD),
        "the backup is beside the file": files(config).get("config.before-gd-arabic") == old,
    }, (done, files(config)))

    names = {"program": "\u0627\u0644\u0639\u0631\u0628\u064a\u0629 & <b> \"c\" 'd'", "group": "\u65e5\u672c & \"e\""}
    config = settings()
    done = run(config, **names)
    root = ElementTree.fromstring(config.read_text())
    report("names with all kinds of characters", {
        "status 0": done.returncode == 0,
        "the program has its name": root.findall("programs/program")[-1].get("name") == names["program"],
        "the group has its name": root.findall("groups/group")[-1].get("name") == names["group"],
    }, (done, config.read_text()))


def numbers_of_groups():
    group = re.search('  <group [^\n]*id="1".*?  </group>\n', OLD, re.DOTALL)[0]
    for others, number in (((1, 2, 3, 4, 5), 6), ((1, 3), 2), ((2, 808405264), 1)):
        text = changed(OLD, group, "".join(group.replace('id="1"', f'id="{other}"') for other in others))
        goes_through(f"groups with the ids {others}: the new one gets {number}", settings(text),
                     with_new_lines(text, GROUP.replace('id="2"', f'id="{number}"')))


def places():
    for name in ("programs", "groups", "hunspell"):
        end = f" </{name}>\n"
        element = OLD[OLD.index(f" <{name}"):OLD.index(end) + len(end)]
        start = element.split("\n")[0]
        # Without the old group the first number is free.
        group = GROUP.replace('id="2"', 'id="1"') if name == "groups" else GROUP
        goes_through(f"<{name}> is empty", settings(changed(OLD, element, start.removesuffix(">") + "/>\n")),
                     with_new_lines(changed(OLD, element, f"{start}\n{end}"), group))
        comment = f"<!--\n{end}-->\n"
        in_other_line = changed(OLD, "\n" + end, end.lstrip())
        for what, text, reason in (
            ("has no end", changed(OLD, end, ""), "is not the XML that GoldenDict writes"),
            ("ends behind a tab", changed(OLD, end, "\t" + end.lstrip()), f"has 0 lines where <{name}> ends"),
            ("ends in the line of its last entry", in_other_line, f"has 0 lines where <{name}> ends"),
            ("seems to end twice", changed(OLD, end, end + comment), f"has 2 lines where <{name}> ends"),
            ("seems to end in a comment", in_other_line + comment, "would not read the new lines"),
        ):
            refuses(f"<{name}> {what}", settings(text), reason)


def what_is_there_already():
    names = {"program": "A & B", "group": "C & D"}
    for what, lines in (("program", PROGRAM), ("group", GROUP)):
        end = f" </{what}s>\n"
        entry = lines.replace(PROGRAM_ID, "c" * 32).replace('name="gd-arabic"', 'name="A &amp; B"')
        text = changed(OLD, end, entry.replace('name="Arabic"', 'name="C &amp; D"') + end)
        refuses(f"the {what} is there", settings(text), f"has a {what} with the name {names[what]} already", **names)
    text = changed(OLD, " </hunspell>\n", ENABLED + " </hunspell>\n")
    refuses("the morphology dictionary is ticked", settings(text), "ar_GDARABIC is ticked")
    refuses("the id is there", settings(OLD.replace("SECRET", PROGRAM_ID)), f"the new program already: {PROGRAM_ID}")


def files_that_are_wrong():
    refuses("lines that end as on Windows", settings(OLD.replace("\n", "\r\n")), "has 0 lines where <programs> ends")
    refuses("a file that is cut off", settings(OLD[:len(OLD) // 2]), "is not the XML that GoldenDict writes")
    refuses("UTF-16", settings(OLD.encode("utf-16")), "is not UTF-8 text")
    refuses("one byte that is not UTF-8", settings(OLD.encode().replace(b"SECRET", b"SECRET\xff")), "is not UTF-8 text")
    config = settings()
    refuses("no file", config.with_name("other"), "can't be read")
    refuses("a folder", config.parent, "can't be read")
    done = run(config, "--member", "Third=1234")
    report("a member with something else than an id", {
        "status 2": done.returncode == 2,
        "nothing was changed": list(files(config)) == ["config"] and config.read_text() == OLD,
    }, done)


def writes_that_fail():
    config = settings()
    config.parent.chmod(0o500)
    refuses("a folder without the right to write", config, "was not changed")
    config.parent.chmod(0o700)
    refuses("the disk is full when the backup is written", settings(), "was not changed",
            before=longest_file(len(OLD) // 2))
    config = settings()
    old = files(config)["config"]
    done = run(config, before=longest_file(len(OLD.encode()) + 10))
    report(f"the disk is full when the new file is written: {done.stderr.strip()}", {
        "status 1": done.returncode == 1,
        "the file and the backup are the old file": files(config) == {"config": old, "config.before-gd-arabic": old},
    }, (done, files(config)))
    goes_through("a run after that", config, with_new_lines(OLD))


def concurrent_rehearsal():
    """Only a separate rehearsal which cannot see the desktop settings may stay open."""
    installer = runpy.run_path(str(SCRIPT))
    isolated = installer["isolated_rehearsal"]
    config = settings().resolve()
    proc = FOLDER / "simulated-process"
    (proc / "ns").mkdir(parents=True)
    mount = proc / "ns/mnt"
    mount.symlink_to("/proc/self/ns/mnt")
    other = proc / "root/tmp/sb/xdg/config/goldendict/config"
    other.parent.mkdir(parents=True)
    other.write_bytes(config.read_bytes())
    results = {"same namespace blocks": not isolated(proc, config)}
    comm = proc / "comm"
    with patch.object(pathlib.Path, "glob", return_value=[comm]):
        for name in ("goldendict", "goldendict-ng", "other"):
            comm.write_text(name + "\n")
            results[name] = installer["goldendict_runs"](config) == (name != "other")
    mount.unlink()
    results["unreadable namespace blocks"] = not isolated(proc, config)
    mount.touch()
    results["separate rehearsal allowed"] = isolated(proc, config)
    comm.write_text("goldendict-ng\n")
    with patch.object(pathlib.Path, "glob", return_value=[comm]):
        results["separate goldendict-ng allowed"] = not installer["goldendict_runs"](config)
    results["same file blocks"] = not isolated(proc, other.resolve())
    (proc / "root" / config.parent.relative_to("/")).mkdir(parents=True)
    results["visible settings folder blocks"] = not isolated(proc, config)
    report("concurrent GoldenDict processes", results, results)


FOLDER.mkdir()
for test in (concurrent_rehearsal, the_ordinary_way, files_of_all_kinds, numbers_of_groups, places, what_is_there_already,
             files_that_are_wrong, writes_that_fail):
    test()
sys.exit(failed)
