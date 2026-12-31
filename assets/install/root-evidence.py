#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Extract headword and root evidence from the local Buckwalter and Contemporary Arabic dictionaries.

Run this once before build-data. Only reading an MDX needs mdict-utils. No articles or translations
are written. Keep the different roots of a headword, including disagreements between dictionaries.
"""
import argparse
import gzip
from pathlib import Path
import re
import struct
import sys
import unicodedata

POS = {"noun": "noun", "proper noun": "noun_prop", "adj": "adj", "verb": "verb"}
WORD = re.compile(r"[ء-غف-يً-ْٰٱ]+")
ROOT = re.compile(r"[ء-غف-ي]{3,4}")


def buckwalter(ifo):
    """The Arabic-English edition with HTML records, a 32-bit StarDict index and a dictzip file."""
    meta = dict(line.split("=", 1) for line in ifo.read_text(encoding="utf-8").splitlines() if "=" in line)
    if meta.get("sametypesequence") != "h" or meta.get("idxoffsetbits", "32") != "32":
        raise ValueError("expected Buckwalter in StarDict HTML format with 32-bit offsets")
    index = ifo.with_suffix(".idx").read_bytes()
    with gzip.open(ifo.with_suffix(".dict.dz"), "rb") as data:
        # This edition has about 45,000 short records.
        records = data.read(64 * 1024 * 1024 + 1)
    if len(records) > 64 * 1024 * 1024:
        raise ValueError("unexpectedly large Buckwalter dictionary")
    start = 0
    while start < len(index):
        end = index.index(b"\0", start)
        word = index[start:end].decode("utf-8")
        offset, size = struct.unpack_from(">II", index, end + 1)
        start = end + 9
        if offset + size > len(records):
            raise ValueError("Buckwalter index points outside the dictionary")
        record = records[offset:offset + size].decode("utf-8")
        root = re.search(r'<font color="#008000">([^<]*)</font>', record)
        part = re.search(r'<font color="#000000">([^<]*)</font>', record)
        if root and part and part[1] in POS:
            for variant in root[1].split("\\"):
                yield word, POS[part[1]], variant


def contemporary(mdx):
    """The headword and bracketed radicals at the beginning of each article, excluding the root index."""
    from mdict_utils.base.readmdict import MDX

    for key, body in MDX(str(mdx)).items():
        word = key.decode("utf-8")
        root = re.match(r"`1`\[([^\]]+)\]", body.decode("utf-8"))
        if root and not word.startswith("0 "):
            for variant in root[1].split("/"):
                yield word, "-", "".join(variant.split())


def rows(source, entries):
    result = set()
    for word, pos, root in entries:
        word = unicodedata.normalize("NFC", word)
        root = unicodedata.normalize("NFC", root)
        if WORD.fullmatch(word) and ROOT.fullmatch(root):
            result.add((source, word, pos, root))
    if not result:
        raise ValueError(f"no roots recognised in {source}")
    return sorted(result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--buckwalter", type=Path, required=True, metavar="FILE.ifo")
    parser.add_argument("--contemporary", type=Path, metavar="FILE.mdx")
    args = parser.parse_args()
    data = rows("buckwalter", buckwalter(args.buckwalter))
    if args.contemporary:
        data.extend(rows("contemporary", contemporary(args.contemporary)))
    for row in data:
        print(*row, sep="\t")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, struct.error, ImportError) as error:
        sys.exit(f"cannot read root evidence: {error}")
