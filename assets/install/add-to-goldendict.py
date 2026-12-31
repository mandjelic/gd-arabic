# SPDX-License-Identifier: GPL-3.0-or-later
"""Add gd-arabic to GoldenDict's settings: the program, a group with your dictionaries, and the link table.

GoldenDict has to be closed, because it writes this file anew when it exits. The script adds lines and leaves all others
as they are. Only an empty element, such as <groups/>, is opened up into a line for its start and one for its end. The
script prints the lines that it adds and nothing else of the file, because an API key can stand there. The file as it
was stays beside the new one, with .before-gd-arabic at the end of its name.
"""
import argparse
import hashlib
import itertools
import os
import pathlib
import re
import shutil
import stat
import sys
import xml.etree.ElementTree as ElementTree
from xml.sax.saxutils import escape


def isolated_rehearsal(process, config):
    """An isolated test copy cannot write the desktop's config when it exits."""
    root = process / "root"
    try:
        if (process / "ns/mnt").samefile("/proc/self/ns/mnt"):
            return False
        # Only recognise our own bubblewrap layout, with a separate settings file.
        test_config = root / "tmp/sb/xdg/config/goldendict/config"
        if test_config.samefile(config):
            return False
        try:
            (root / config.parent.relative_to("/")).stat()
        except FileNotFoundError:
            return True
    except OSError:
        pass  # Inaccessible /proc information is not evidence of isolation.
    return False


def goldendict_runs(config):
    for name in pathlib.Path("/proc").glob("[0-9]*/comm"):
        try:
            if name.read_bytes() in (b"goldendict\n", b"goldendict-ng\n") and not isolated_rehearsal(name.parent, config):
                return True
        except OSError:  # This process has ended in the meantime.
            pass
    return False


def member(text):
    """Take NAME=ID apart. GoldenDict says nothing about a wrong id, so at least its form is checked here."""
    parts = re.fullmatch("(.+)=([0-9a-f]{32})", text)
    if parts is None:
        raise argparse.ArgumentTypeError(f"{text!r} is not NAME=ID, with an id as gd-arabic dict-id prints it")
    return parts.groups()


def attributes(values):
    return "".join(f' {name}="{quoted(value)}"' for name, value in values.items())


def quoted(text):
    return escape(text, {'"': "&quot;"})


def content(text):
    """What GoldenDict reads in this text: the programs, the groups, and the morphology dictionaries that are ticked.

    It is None if the text is no XML. The text is only read as XML and never written back from that, because every line
    could then look different.
    """
    try:
        root = ElementTree.fromstring(text)
    except ElementTree.ParseError:
        return None
    programs = [program.attrib for program in root.findall("programs/program")]
    groups = [
        (group.attrib, [(entry.get("name"), entry.text) for entry in group.findall("dictionary")])
        for group in root.findall("groups/group")
    ]
    return programs, groups, [entry.text for entry in root.findall("hunspell/enabled")]


def insert(config, lines, element, new):
    """Put new lines at the end of an element, and return all lines that were not there before."""
    # An element without content is one line, ` <groups/>`. It gets a line for its start and one for its end.
    ends = [at for at, line in enumerate(lines) if re.fullmatch(f" (</{element}>|<{element}( [^<]*)?/>)", line)]
    if len(ends) != 1:
        sys.exit(
            f"{config} has {len(ends)} lines where <{element}> ends, not 1. Start GoldenDict and close it again: "
            "it writes these lines in the right form."
        )
    end = ends[0]
    if lines[end].endswith("/>"):
        new = [lines[end].removesuffix("/>") + ">", *new, f" </{element}>"]
        del lines[end]
    lines[end:end] = new
    return new


def replace(config, old, new):
    """Keep the old file as the backup, and put the new one into its place in one go."""
    backup = config.with_name(config.name + ".before-gd-arabic")
    if backup.exists() and backup.read_bytes() != old:
        sys.exit(f"{backup} is from an earlier run and differs from {config}. Move it away first.")
    mode = stat.S_IMODE(config.stat().st_mode)
    part = config.with_name(config.name + ".new-gd-arabic")
    part.unlink(missing_ok=True)  # A run that was cut off can have left it.
    # An API key can be in both files. So nobody else may read them before they have the rights of the old file.
    os.umask(0o077)
    try:
        if not backup.exists():
            shutil.copy2(config, part)
            part.rename(backup)
        with open(os.open(part, os.O_WRONLY | os.O_CREAT | os.O_EXCL, mode), "wb") as file:
            os.fchmod(file.fileno(), mode)
            file.write(new)
            file.flush()
            os.fsync(file.fileno())
        os.replace(part, config)
    finally:
        part.unlink(missing_ok=True)
    return backup


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--config", required=True, type=pathlib.Path, metavar="FILE", help="GoldenDict's settings file")
    parser.add_argument("--program-name", required=True, metavar="NAME", help="name of the new program entry")
    parser.add_argument("--command", required=True, metavar="LINE", help="its command line, with the full path")
    parser.add_argument("--group", required=True, metavar="NAME", help="name of the new group")
    parser.add_argument("--member", required=True, type=member, action="append", metavar="NAME=ID",
                        help="a dictionary of the group, once for each; the program is put before them")
    parser.add_argument("--hunspell", required=True, metavar="NAME", help="morphology dictionary to tick")
    parser.add_argument("--dry-run", action="store_true", help="only print the lines, and write nothing")
    options = parser.parse_args()

    # GoldenDict follows a symbolic link too when it writes its settings, so the link stays a link.
    config = options.config.resolve()
    if goldendict_runs(config):
        if not options.dry_run:
            sys.exit("GoldenDict is running. Close it first, because it writes its settings anew when it exits.")
        print("note: GoldenDict is running; a real run would refuse", file=sys.stderr)

    try:
        old = config.read_bytes()
        text = old.decode("utf-8")
    except OSError as error:
        sys.exit(f"The settings can't be read: {error}")
    except UnicodeDecodeError:
        sys.exit(f"{config} is not UTF-8 text.")

    there = content(text)
    if there is None:
        sys.exit(f"{config} is not the XML that GoldenDict writes.")
    programs, groups, ticked = there
    if options.program_name in [program.get("name") for program in programs]:
        sys.exit(f"{config} has a program with the name {options.program_name} already.")
    if options.group in [group.get("name") for group, _ in groups]:
        sys.exit(f"{config} has a group with the name {options.group} already.")
    if options.hunspell in ticked:
        sys.exit(f"The morphology dictionary {options.hunspell} is ticked in {config} already.")
    program_id = hashlib.md5(options.program_name.encode()).hexdigest()
    if program_id in text:
        sys.exit(f"{config} has the id of the new program already: {program_id}")

    program = {"commandLine": options.command, "enabled": "1", "icon": "", "id": program_id,
               "name": options.program_name, "type": "2"}
    numbers = [group.get("id") for group, _ in groups]
    number = next(str(number) for number in itertools.count(1) if str(number) not in numbers)
    group = {"icon": "", "id": number, "name": options.group}
    members = [(options.program_name, program_id), *options.member]

    lines = text.split("\n")
    added = insert(config, lines, "programs", [f"  <program{attributes(program)}/>"])
    dictionaries = [f"   <dictionary{attributes({'name': name})}>{identity}</dictionary>" for name, identity in members]
    added += insert(config, lines, "groups", [f"  <group{attributes(group)}>", *dictionaries, "  </group>"])
    added += insert(config, lines, "hunspell", [f"  <enabled>{quoted(options.hunspell)}</enabled>"])

    # The last check: GoldenDict will find everything that was there before, and the three new entries behind it.
    new = "\n".join(lines)
    if content(new) != ([*programs, program], [*groups, (group, members)], [*ticked, options.hunspell]):
        sys.exit(f"{config} was not changed: GoldenDict would not read the new lines as they are meant.")
    if not options.dry_run:
        try:
            backup = replace(config, old, new.encode("utf-8"))
        except OSError as error:
            sys.exit(f"{config} was not changed: {error}")
        print(f"{config} has these lines now. The old file is {backup}", file=sys.stderr)
    print("\n".join(added))


if __name__ == "__main__":
    main()
