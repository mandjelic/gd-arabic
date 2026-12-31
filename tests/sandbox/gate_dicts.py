# SPDX-License-Identifier: GPL-3.0-or-later
"""Write the made-up dictionaries of the rehearsal.

usage: gate_dicts.py FOLDER                write them into FOLDER, and print the name and the main file of each
       gate_dicts.py --mdx-source FOLDER   write the text files from which the program mdict makes GATE-W3.mdx

The body of an entry is `ART[DICTIONARY:HEADWORD] HEADWORD`, so a page shows which entries were found.
"""
import gzip
import pathlib
import struct
import sys
import zipfile
import zlib

# The words are written as code points, so that no editor can change the order of their vowel marks.
ZAHAB = "\u0630\u0647\u0628"  # ذهب
TALIB = "\u0637\u0627\u0644\u0628"  # طالب
ILA = "\u0625\u0644\u0649"  # إلى
MAKTABA = "\u0645\u0643\u062a\u0628\u0629"  # مكتبة
KATAB = "\u0643\u062a\u0628"  # كتب
KITAB = "\u0643\u062a\u0627\u0628"  # كتاب
MASUL = "\u0645\u0633\u0624\u0648\u0644"  # مسؤول
MASUL_YEH = "\u0645\u0633\u0626\u0648\u0644"  # مسئول, the same word in another spelling
TALAB = "\u0637\u0644\u0628"  # طلب
ILM = "\u0639\u0644\u0645"  # علم
KATABAH = "\u0643\u062a\u0628\u0647"  # كتبه
TALIB_MARKS = "\u0637\u064e\u0627\u0644\u0650\u0628"  # طَالِب
TALIB_KASRA = "\u0637\u0627\u0644\u0650\u0628"  # طالِب
TALIB_TANWIN = "\u0637\u0627\u0644\u0650\u0628\u064c"  # طالِبٌ
MAKTABA_MARKS = "\u0645\u064e\u0643\u0652\u062a\u064e\u0628\u064e\u0629"  # مَكْتَبَة
KITAB_MARKS = "\u0643\u0650\u062a\u064e\u0627\u0628"  # كِتَاب
ILM_SPELLINGS = [
    ILM,
    "\u0639\u0650\u0644\u0652\u0645",  # عِلْم
    "\u0639\u064e\u0644\u064e\u0645",  # عَلَم
    "\u0639\u064e\u0644\u0650\u0645",  # عَلِم
    "\u0639\u064e\u0644\u0651\u064e\u0645",  # عَلَّم
    "\u0639\u064f\u0644\u0650\u0645",  # عُلِم
    "\u0639\u0650\u0644\u0645",  # عِلم
    "\u0639\u064e\u0644\u0645",  # عَلم
    "\u0639\u0644\u0650\u0645",  # علِم
    "\u0639\u0644\u064e\u0645",  # علَم
    "\u0639\u0650\u0644\u0652\u0645\u064c",  # عِلْمٌ
    "\u0639\u064e\u0644\u064e\u0645\u064c",  # عَلَمٌ
]
KTB_SPACED = "\u0643 \u062a \u0628"  # ك ت ب
KTB_NUMBERED = "0 " + KTB_SPACED
TLB_NUMBERED = "0 \u0637 \u0644 \u0628"  # 0 ط ل ب
KAKI, GAKI = "\u304b\u304d", "\u304c\u304d"  # かき, がき
TABERU = "\u98df\u3079\u308b"  # 食べる

WORDS = {
    "GATE-W1": [ZAHAB, TALIB, ILA, MAKTABA, KATAB, KITAB, MASUL, "مئة"],
    "GATE-W2": [TALIB_MARKS, TALIB_TANWIN, MAKTABA_MARKS, KITAB_MARKS, MASUL_YEH, *ILM_SPELLINGS,
                "اسم", "بسم", "سم", "أب", "أبّ"],
    "GATE-W3": [*ILM_SPELLINGS, TALIB_KASRA],
    "GATE-R1": [TALAB, KATAB, ILM, "سمو"],
    "GATE-R2": [TLB_NUMBERED, KTB_NUMBERED, KTB_SPACED],
    "GATE Lane": [KATABAH],
    "GATE-JA": [KAKI, GAKI, TABERU],
}
# These three are in no group. They have the kinds of files that the others lack and that count for the id.
ID_WORDS = {"GATE-ID1": [KITAB], "GATE-ID2": [KITAB], "GATE-ID3": [KITAB]}


def entry(name, word):
    """The entry of a word in the dictionary GATE-W1 is called `W1:` and the word."""
    return f"{name.removeprefix('GATE').strip('- ')}:{word}"


def body(name, word):
    return f"ART[{entry(name, word)}] {word}"


def html(name, word):
    return f'<div class="testart">{body(name, word)}</div>'


def dictzip(data):
    """Pack data like the program dictzip: gzip, but every part can be read alone.

    An extra field `RA` of the gzip header has the length of a part and the packed length of each (dictzip(1)).
    """
    length = 58315
    packer = zlib.compressobj(9, zlib.DEFLATED, -zlib.MAX_WBITS)
    parts = [
        packer.compress(data[start:start + length]) + packer.flush(zlib.Z_FULL_FLUSH)
        for start in range(0, len(data), length)
    ]
    field = struct.pack("<HHH", 1, length, len(parts)) + b"".join(struct.pack("<H", len(part)) for part in parts)
    extra = b"RA" + struct.pack("<H", len(field)) + field
    header = b"\x1f\x8b\x08\x04" + bytes(4) + b"\x02\x03" + struct.pack("<H", len(extra)) + extra
    return header + b"".join(parts) + packer.flush() + struct.pack("<II", zlib.crc32(data), len(data))


def write_stardict(folder, name, words, synonyms=None):
    """A StarDict dictionary. With synonyms, a list of (synonym, word), it is packed and has a `res.zip` too."""
    words = sorted(words, key=lambda word: word.encode())
    index, bodies = b"", b""
    for word in words:
        text = html(name, word).encode()
        index += word.encode() + b"\0" + struct.pack(">II", len(bodies), len(text))
        bodies += text
    about = ["StarDict's dict ifo file", "version=2.4.2", f"bookname={name}", f"wordcount={len(words)}"]
    if synonyms is None:
        (folder / f"{name}.idx").write_bytes(index)
        (folder / f"{name}.dict").write_bytes(bodies)
    else:
        (folder / f"{name}.idx.gz").write_bytes(gzip.compress(index))
        (folder / f"{name}.dict.dz").write_bytes(dictzip(bodies))
        synonyms = sorted((synonym.encode(), words.index(word)) for synonym, word in synonyms)
        table = b"".join(synonym + b"\0" + struct.pack(">I", place) for synonym, place in synonyms)
        (folder / f"{name}.syn").write_bytes(table)
        about.append(f"synwordcount={len(synonyms)}")
        with zipfile.ZipFile(folder / "res.zip", "w") as resources:
            resources.writestr("note.txt", "a file that an entry could show")
    about += [f"idxfilesize={len(index)}", "sametypesequence=h"]
    main = folder / f"{name}.ifo"
    main.write_text("\n".join(about) + "\n", encoding="utf-8")
    return main


def dsl(name, entries):
    """A DSL dictionary: UTF-16 with a byte order mark. A bracket is a sign of DSL, unless a backslash is before it."""
    text = f'#NAME "{name}"\n#INDEX_LANGUAGE "Arabic"\n#CONTENTS_LANGUAGE "English"\n\n'
    for word, meaning in entries:
        text += word + "\n\t" + meaning.replace("[", "\\[").replace("]", "\\]") + "\n\n"
    return b"\xff\xfe" + text.encode("utf-16-le")


def write_dsl(folder, name, words):
    main = folder / f"{name}.dsl"
    main.write_bytes(dsl(name, [(word, body(name, word)) for word in words]))
    return main


def write_all(folder):
    """Add the dictionaries to the folder. GATE-W3.mdx was made on the host, and it is there already or not at all."""
    main_files = {}
    for name, words in (WORDS | ID_WORDS).items():
        if name == "GATE-W3":
            main_files[name] = folder / "GATE-W3.mdx"
            continue
        own = folder / name
        own.mkdir()
        if name in ("GATE-W2", "GATE-R2"):
            main_files[name] = write_dsl(own, name, words)
        elif name == "GATE-ID1":
            plain = write_dsl(own, name, words)
            main_files[name] = own / f"{name}.dsl.dz"
            main_files[name].write_bytes(dictzip(plain.read_bytes()))
            plain.unlink()
        elif name == "GATE-ID2":
            main_files[name] = write_dsl(own, name, words)
            (own / f"{name}_abrv.dsl").write_bytes(dsl(f"{name} (Abbrev)", [("n.", "noun")]))
        elif name == "GATE-ID3":
            main_files[name] = write_stardict(own, name, words, [(KITAB_MARKS, KITAB)])
        else:
            main_files[name] = write_stardict(own, name, words)
    return {name: file for name, file in main_files.items() if file.exists()}


def write_mdx_source(folder):
    """The text that `mdict -a` reads: for each entry its headword, its body, and `</>`, each on a line."""
    entries = [f"{word}\n{html('GATE-W3', word)}\n</>\n" for word in WORDS["GATE-W3"]]
    # Like Lane, index the same article under a plain and a marked headword. A second article
    # with the same reading and one with a different vowel must also survive.
    for index, reading, meaning in [
        ("اسم", "اِسْمٌ", "first-sense"),
        ("اِسْمٌ", "اِسْمٌ", "first-sense"),
        ("اِسْم", "اِسْمٌ", "second-sense"),
        ("اَسْم", "اَسْم", "other-reading"),
    ]:
        entries.append(f"{index}\n{index}\n{reading} <b>{meaning}</b>\n</>\n")
    # Like the Dictionary of Contemporary Arabic: each numbered meaning of a verb is a record of its own, and
    # only nouns and function words have a label in brackets. No record closes its <body>, so each contains the next.
    record = '<body><div><div>[{}]</div><font id="md">{}</font>{}: {}</div>'
    noun, function_word = " <font color=brown>[مفرد]</font>", " <font color=brown>[كلمة وظيفيَّة]</font>"
    for word, root, heading, rest, meaning in [
        ("رجع", "ر ج ع", "رجَعَ<sup>١</sup>", "/ رجَعَ عن يَرجِع، فهو راجع", "verb-with-two-forms"),
        ("رجع", "ر ج ع", "رجَعَ<sup>٢</sup>", " يَرجِع، فهو راجع", "verb-with-vowel"),
        ("رجع", "ر ج ع", "رجَعَ<sup>٣</sup>", " يرجِع، فهو راجع", "verb-without-vowel"),
        ("رجع", "ر ج ع", "رَجْع", noun, "noun-like-the-verb"),
        ("بين", "ب ي ن", "بَيْن", noun, "rare-noun"),
        ("بين", "ب ي ن", "بَيْنَ", function_word, "preposition"),
        ("بين", "ب ي ن", "بيَّنَ", " يُبيِّن، تبيينًا", "verb-like-the-noun"),
    ]:
        entries.append(f"{word}\n{record.format(root, heading, rest, meaning)}\n</>\n")
    # Like the Wiktionary extract, where a tag names the word class.
    tagged = ('<div class="entry"><span class="headword-term">{}</span><div class="entry-body"><div class="definition-tag-list">'
              '<span data-category="partOfSpeech" data-details="{}">{}</span></div>{}</div></div>')
    for heading, word_class, meaning in [
        ("عِنْد", "noun", "rare-noun"),
        ("عِنْدَ", "preposition", "preposition"),
        ("عَنَدَ", "verb", "verb-like-the-noun"),
    ]:
        entries.append(f"عند\n{tagged.format(heading, word_class, word_class, meaning)}\n</>\n")
    (folder / "GATE-W3.txt").write_text("".join(entries), encoding="utf-8")
    (folder / "title.txt").write_text("GATE-W3", encoding="utf-8")
    (folder / "description.txt").write_text("A made-up dictionary for a test.", encoding="utf-8")


if __name__ == "__main__":
    if sys.argv[1] == "--mdx-source":
        write_mdx_source(pathlib.Path(sys.argv[2]))
    else:
        for name, file in write_all(pathlib.Path(sys.argv[1])).items():
            print(f"{name}\t{file}")
