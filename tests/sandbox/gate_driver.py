# SPDX-License-Identifier: GPL-3.0-or-later
"""Use GoldenDict as a reader does, and compare what it shows and sends with what has to be there: the rows G1 to G18.

usage: gate_driver.py PROGRAM     PROGRAM is gd-arabic, as GoldenDict starts it

It prints a line for each row and writes what it has seen to gate-N.json in the folder of the logs. It ends with status
1 if a row fails.
"""
import json
import subprocess
import sys
import time
import traceback
import unicodedata
from urllib.parse import quote

import gate_dicts as words
from gate_vnc import CONTROL, SHIFT, VNC
from gdlib import GD, LOGS, Tail, brief, one, read_lines, save

PROGRAM = sys.argv[1]
AT_TULLAB = "\u0627\u0644\u0637\u0644\u0627\u0628"  # الطلاب
AL_MAKTABA = "\u0627\u0644\u0645\u0643\u062a\u0628\u0629"  # المكتبة
KITABUN = "\u0643\u0650\u062a\u064e\u0627\u0628\u064c"  # كِتَابٌ
NO_WORD = "\u063a" * 5  # غغغغغ
NEAR_WORD = "\u0645\u0643\u062a\u0628\u0628"  # مكتبب, no word either, but one letter away from words of the link table
ZAHAB_GO = "\u0630\u064e\u0647\u064e\u0628"  # ذَهَب
ZAHHAB_GILD = "\u0630\u064e\u0647\u0651\u064e\u0628"  # ذَهَّب
TABETA = "\u98df\u3079\u305f"  # 食べた
JAPANESE = "\u65e5\u672c\u8a9e"  # 日本語
SENTENCE_WORDS = [words.ZAHAB, AT_TULLAB, words.ILA, AL_MAKTABA]
SENTENCE = " ".join(SENTENCE_WORDS)
MARKER = "\u2063" * 2
# What a card about the second word says, whatever its definition is.
STUDENT = {
    "Sentence": f"{words.ZAHAB} <b>{AT_TULLAB}</b> {words.ILA} {AL_MAKTABA}",
    "Word": words.TALIB_KASRA,
    "Gloss": "student",
    "Root": words.TALAB,
}


class Row:
    """What was seen for a row, and what of it is wrong."""

    def __init__(self):
        self.seen, self.wrong, self.note, self.not_run = {}, [], "", ""

    def check(self, holds, complaint):
        if not holds:
            self.wrong.append(complaint)

    def equal(self, what, seen, wanted):
        self.seen[what] = seen
        self.check(nfc(seen) == nfc(wanted), f"{what}: {seen!r} instead of {wanted!r}")


def nfc(value):
    """The same value with the marks of each letter in one order. No reader sees whether the order was another one."""
    return json.loads(unicodedata.normalize("NFC", json.dumps(value, ensure_ascii=False)))


class Gate:
    """GoldenDict, and the logs of everything that it talks to."""

    def __init__(self, session=2):
        self.ids = dict(line.split("\t") for line in read_lines(f"{LOGS}/ids.txt"))
        self.own = self.ids["gd-arabic"]
        self.gd = GD()
        self.router = Tail(f"{LOGS}/router.jsonl")
        self.anki = Tail(f"{LOGS}/anki.jsonl")
        self.answers = Tail(f"{LOGS}/goldendict-{session}.log", anki_answers)

    def open_sentence(self):
        self.gd.lookup(SENTENCE, "Arabic")

    def word_link(self, number):
        """The link of a word of the sentence. They are counted from 1."""
        return one(f"#gd-{self.own} .gda-sentence > :nth-child({number})")

    def open_student(self):
        """The page after a click on the second word of the sentence."""
        self.open_sentence()
        self.gd.follow(self.word_link(2))

    def look(self, row, name="page"):
        """Keep the page for the record, and return it in short."""
        page = brief(self.gd.page())
        row.seen[name] = page
        if self.own in blocks(page):
            row.seen[f"{name}, block of gd-arabic"] = self.gd.html(self.own)
        return page

    def sentence(self):
        """The words of the sentence in the block of gd-arabic, and those of them that are highlighted."""
        found = f"Array.from(document.querySelectorAll('#gd-{self.own} .gda-sentence > *'))"
        text = "map(word => word.textContent)"
        return self.gd.js(f"[{found}.{text}, {found}.filter(word => word.matches('.gda-sel')).{text}]")

    def line(self):
        """Check the whole text, including alternatives, so extra meanings or word classes cannot slip in."""
        return self.gd.js(f"""(info => info && {{
          lines: Array.from(info.children, line => line.textContent),
          word: info.querySelector('.gda-lemma').textContent,
          roots: Array.from(info.querySelectorAll('.gda-root a'), root => root.textContent),
        }})({one(f"#gd-{self.own} .gda-info")})""")

    def text_of(self, name):
        """The text of the block of a dictionary, as GoldenDict sends it to Anki."""
        return self.gd.js(one(f"#gd-{self.ids[name]}") + ".innerText").strip().replace("\n", "<br>")

    def send(self, row, name, action):
        """Do what makes GoldenDict send a note. Returns the line of the router, the requests that Anki got, and what
        GoldenDict wrote into its log about the answer."""
        action()
        requests = self.router.new(wait_for=1)
        answers = self.answers.new(wait_for=1)
        notes = [json.loads(request["body"]) for request in self.anki.new()]
        row.seen[name] = {"router": requests, "Anki": notes, "GoldenDict": answers}
        row.equal(f"{name}: number of requests", len(requests), 1)
        return requests[0], notes, answers

    def select_text(self, element, text):
        """Select a literal word in a dictionary entry before clicking (+)."""
        self.gd.js(f"""(() => {{
          const target = {json.dumps(text)};
          const walker = document.createTreeWalker({element}, NodeFilter.SHOW_TEXT);
          for (let n; (n = walker.nextNode());) {{
            const i = n.data.indexOf(target);
            if (i < 0) continue;
            const range = new Range();
            range.setStart(n, i);
            range.setEnd(n, i + target.length);
            getSelection().removeAllRanges();
            getSelection().addRange(range);
            break;
          }}
        }})()""")

    def plus(self, name):
        """A click on the `(+)` of a dictionary."""
        return lambda: self.gd.click(one(f'a.ankibutton[href="ankicard:{self.ids[name]}"]'))

    def check_card(self, row, name, action, wanted, definition):
        """Send a note, and compare the card with these fields and this definition. Returns the line of the router."""
        request, notes, _ = self.send(row, name, action)
        row.equal(f"{name}: number of notes for Anki", len(notes), 1)
        fields = notes[0]["params"]["note"]["fields"]
        row.equal(f"{name}: card", {field: fields.get(field) for field in wanted}, wanted)
        row.equal(f"{name}: Definition", fields.get("Definition"), definition)
        return request


def anki_answers(log):
    return [line for line in read_lines(log) if line.startswith("Anki response:")]


def blocks(page):
    return [block["id"] for block in page["blocks"]]


def entries(page):
    return sorted(nfc([entry for block in page["blocks"] for entry in block["entries"]]))


def names(found):
    """What `entries` gives for a page with these words of these dictionaries."""
    return sorted(nfc([words.entry(dictionary, word) for dictionary, listed in found.items() for word in listed]))


def check_entries(gate, row, page, found):
    """The page has exactly these words of these dictionaries, no suggestion, and no block of the link table."""
    if "GATE-W3" in found and "GATE-W3" not in gate.ids:
        row.not_run = "GATE-W3.mdx could not be made"
        del found["GATE-W3"]
    row.equal("entries", entries(page), names(found))
    row.equal("suggestions", page["suggestions"], [])
    row.check(gate.ids["link table"] not in blocks(page) and not page["morphology"], "the link table has a block")


def definition_of(request):
    """The text that GoldenDict itself has sent as the definition."""
    return json.loads(request["incoming"])["params"]["note"]["fields"]["VocabDef"]


def trimmed(text):
    """A text without the line breaks and spaces at its ends."""
    while text != (shorter := text.strip().removeprefix("<br>").removesuffix("<br>")):
        text = shorter
    return text


def g1(gate, row):
    """The sentence has a link on every word, and there is nothing else on the page."""
    gate.open_sentence()
    page = gate.look(row)
    row.equal("blocks", blocks(page), [gate.own])
    row.equal("direction", gate.gd.js(one(f"#gd-{gate.own} .gd-arabic") + ".getAttribute('dir')"), "rtl")
    word = one(f"#gd-{gate.own} .gda-sentence a")
    row.equal("preferred Arabic font", gate.gd.js(f"getComputedStyle({word}).fontFamily.split(',')[0]"),
              '"Noto Naskh Arabic"')
    links = f"document.querySelectorAll('#gd-{gate.own} .gda-sentence a')"
    targets = [words.ZAHAB, words.TALIB, words.ILA, words.MAKTABA]
    row.equal("links", gate.gd.js(f"Array.from({links}, link => link.getAttribute('href'))"),
              ["gdlookup://localhost/" + quote(target) for target in targets])
    row.equal("suggestions", page["suggestions"], [])


def g2(gate, row):
    """A click on the second word opens its dictionary form, and the sentence stays."""
    gate.open_student()
    page = gate.look(row)
    row.equal("title", page["title"], words.TALIB)
    row.equal("sentence and highlighted words", gate.sentence(), [SENTENCE_WORDS, [AT_TULLAB]])
    row.equal("line", gate.line(), {
        "lines": [f"ال + طلاب {words.TALIB_KASRA} √ {words.TALAB}"],
        "word": words.TALIB_KASRA,
        "roots": [words.TALAB],
    })


def g3(gate, row):
    """The same page has the word in the spelling of each dictionary, and its root."""
    gate.open_student()
    check_entries(gate, row, gate.look(row), {
        "GATE-W1": [words.TALIB],
        "GATE-W2": [words.TALIB_MARKS, words.TALIB_TANWIN],
        "GATE-W3": [words.TALIB_KASRA],
        "GATE-R1": [words.TALAB],
        "GATE-R2": [words.TLB_NUMBERED],
    })


def g4(gate, row):
    """A root dictionary stays visible. A second headword in the word dictionary can be expanded."""
    gate.open_sentence()
    gate.gd.follow(gate.word_link(4))
    expected = {
        "GATE-W1": [words.MAKTABA],
        "GATE-W2": [words.MAKTABA_MARKS],
        "GATE-R1": [words.KATAB],
        "GATE-R2": [words.KTB_NUMBERED, words.KTB_SPACED],
    }
    check_entries(gate, row, gate.look(row), expected)
    gate.gd.click(one(f"#gd-{gate.ids['GATE-W1']} .gda-other > summary"))
    expected["GATE-W1"].append(words.KATAB)
    row.equal("all entries after expanding", entries(gate.look(row, "expanded")), names(expected))


def g5(gate, row):
    """A verb is found as Lane files it, with a pronoun at its end."""
    gate.gd.lookup(words.KATAB, "Arabic")
    page = gate.look(row)
    row.equal("sentence and highlighted words", gate.sentence(), [[words.KATAB], [words.KATAB]])
    check_entries(gate, row, page, {
        "GATE-W1": [words.KATAB],
        "GATE Lane": [words.KATABAH],
        "GATE-R1": [words.KATAB],
        "GATE-R2": [words.KTB_NUMBERED, words.KTB_SPACED],
    })


def g6(gate, row):
    """Direct lookups show all spellings. A sentence click folds other readings and honours selections."""
    gate.gd.lookup(words.ILM, "Arabic")
    check_entries(gate, row, gate.look(row), {
        "GATE-W2": words.ILM_SPELLINGS,
        "GATE-W3": words.ILM_SPELLINGS,
        "GATE-R1": [words.ILM],
    })
    row.equal("no fold on direct lookup", gate.gd.js("document.querySelectorAll('.gda-other').length"), 0)
    science, flag = words.ILM_SPELLINGS[1:3]
    gate.gd.lookup(f"هذا {science} مفيد", "Arabic")
    gate.gd.follow(gate.word_link(2))
    body = one(f"#gd-{gate.ids['GATE-W2']}")
    fold = one(f"#gd-{gate.ids['GATE-W2']} .gda-other")
    row.equal("main reading", gate.line()["word"], science)
    row.equal("other readings collapsed", gate.gd.js(f"{fold}.open"), False)
    main = gate.gd.js(f"{body}.innerText")
    row.check(science in main and flag not in main, "the visible entries do not match the selected reading")
    row.check(gate.gd.js(f"{fold}.textContent.includes('{flag}')"), "the other reading is missing")
    for state in ("closed", "open"):
        if state == "open":
            gate.gd.click(one(f"#gd-{gate.ids['GATE-W2']} .gda-other > summary"))
            row.equal("expanded", gate.gd.js(f"{fold}.open"), True)
        _, notes, _ = gate.send(row, state, gate.plus("GATE-W2"))
        fields = notes[0]["params"]["note"]["fields"]
        row.equal(f"{state} word", fields["Word"], science)
        definition = fields["Definition"]
        row.check(science in definition and flag not in definition and "Other meanings" not in definition,
                  f"{state}: the card must contain only the preferred entries")
    # A selection within the expanded fold overrides the automatic definition.
    gate.select_text(fold, flag)
    gate.check_card(row, "explicit selection", gate.plus("GATE-W2"), {"Word": science}, flag)

    gate.gd.lookup("وصل الأب إلى البيت", "Arabic")
    gate.gd.follow(gate.word_link(2))
    row.equal("father", gate.line()["word"], "أَب")
    main = gate.text_of("GATE-W2")
    row.check("ART[W2:أب]" in main and "ART[W2:أبّ]" not in main, "a final shadda changes the headword")

    gate.gd.lookup("بلغت النسبة عشرة في المائة", "Arabic")
    gate.gd.follow(gate.word_link(5))
    row.check("ال + مائة" in gate.line()["lines"][0], "the breakdown lost the spelling of مائة")
    _, notes, _ = gate.send(row, "hundred", gate.plus("GATE-W1"))
    fields = notes[0]["params"]["note"]["fields"]
    row.equal("dictionary form of مائة", fields["Word"], "مِئَة")
    row.equal("highlighted مائة", fields["Sentence"], "بلغت النسبة عشرة في <b>المائة</b>")
    row.check("ال + مائة" in fields["Info"], "the card lost the spelling of مائة")

    sentence = "بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ"
    gate.gd.lookup(sentence, "Arabic")
    gate.gd.follow(gate.word_link(1))
    row.equal("contracted name", gate.line()["word"], "اِسْم")
    row.check("ب + اسم" in gate.line()["lines"][0], "the omitted alef was not restored")
    row.equal("original spelling", gate.sentence(), [sentence.split(), ["بِسْمِ"]])
    if "GATE-W3" in gate.ids:
        _, notes, _ = gate.send(row, "marked alias", gate.plus("GATE-W3"))
        fields = notes[0]["params"]["note"]["fields"]
        row.equal("name on card", fields["Word"], "اِسْم")
        row.equal("highlight on card", fields["Sentence"], "<b>بِسْمِ</b> اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ")
        row.check(fields["Definition"].startswith("\u200e"), "English after the Arabic index will read right to left")
        for label, count in [("first-sense", 1), ("second-sense", 1), ("other-reading", 0)]:
            row.equal(f"exported {label}", fields["Definition"].count(label), count)
        body = one(f"#gd-{gate.ids['GATE-W3']}")
        row.check(gate.gd.js(f"{body}.textContent.includes('other-reading')"), "alternate reading was lost")

        for sentence, number, word, kept, folded in [
            ("رجع الطالب إلى البيت", 1, "رَجَع",
             ["verb-with-two-forms", "verb-with-vowel", "verb-without-vowel"], ["noun-like-the-verb"]),
            # The morphology database calls these two prepositions nouns.
            ("جلس الطالب بين الكتب", 3, "بَيْنَ", ["rare-noun", "preposition"], ["verb-like-the-noun"]),
            ("وقف الطالب عند الباب", 3, "عِنْد", ["rare-noun", "preposition"], ["verb-like-the-noun"]),
        ]:
            gate.gd.lookup(sentence, "Arabic")
            gate.gd.follow(gate.word_link(number))
            row.equal(f"word of {sentence}", gate.line()["word"], word)
            shown, whole = gate.text_of("GATE-W3"), gate.gd.js(f"{body}.textContent")
            row.equal(f"entries of {word}", [meaning for meaning in kept + folded if meaning in shown], kept)
            row.equal(f"entries of {word} with the fold", [m for m in kept + folded if m in whole], kept + folded)


def g7(gate, row):
    """A word is found in a dictionary that writes its hamza in another way."""
    gate.gd.lookup(words.MASUL, "Arabic")
    check_entries(gate, row, gate.look(row), {"GATE-W1": [words.MASUL], "GATE-W2": [words.MASUL_YEH]})


def g8(gate, row):
    """A word with vowel marks is found, as after a click in an entry."""
    gate.gd.lookup(KITABUN, "Arabic")
    page = gate.look(row)
    row.equal("sentence and highlighted words", gate.sentence(), [[KITABUN], [KITABUN]])
    check_entries(gate, row, page, {
        "GATE-W1": [words.KITAB, words.KATAB],
        "GATE-W2": [words.KITAB_MARKS],
        "GATE-R1": [words.KATAB],
        "GATE-R2": [words.KTB_NUMBERED, words.KTB_SPACED],
    })


def g9(gate, row):
    """Letters that are no word are plain text, and nothing is found or suggested."""
    # For the second one GoldenDict would suggest words of the link table, if the table let it.
    for word in (NO_WORD, NEAR_WORD):
        gate.gd.lookup(word, "Arabic")
        check_entries(gate, row, gate.look(row, word), {})
        row.equal(f"sentence and highlighted words for {word}", gate.sentence(), [[word], [word]])
        row.equal(f"links for {word}", gate.gd.js(f"document.querySelectorAll('#gd-{gate.own} a').length"), 0)


def g10(gate, row):
    """The Japanese group and its morphology dictionary work as before."""
    for word, found in ((TABETA, words.TABERU), (words.KAKI, words.KAKI)):
        if word == TABETA and "Japanese morphology" not in gate.ids:
            row.not_run = "the system has no morphology dictionary ja_JP"
            continue
        gate.gd.lookup(word, JAPANESE)
        page = gate.look(row, word)
        row.equal(f"entries of {word}", entries(page), names({"GATE-JA": [found]}))
        row.check(gate.own not in blocks(page), f"gd-arabic has a block for {word}")


def g11(gate, row):
    """The `(+)` of a dictionary makes an Arabic card with the text of its block."""
    gate.open_student()
    request, notes, answers = gate.send(row, "(+)", gate.plus("GATE-W2"))
    row.equal("number of notes for Anki", len(notes), 1)
    note = notes[0]["params"]["note"]
    fields = note["fields"]
    row.equal("action, deck, note type and tags",
              [notes[0]["action"], note["deckName"], note["modelName"], note["tags"]],
              ["addNote", "Arabic Mining", "Arabic Sentence", ["gd-arabic"]])
    row.equal("card", {field: fields.get(field) for field in STUDENT}, STUDENT)
    row.equal("Definition", fields.get("Definition"), trimmed(definition_of(request)))
    for entry in names({"GATE-W2": [words.TALIB_MARKS, words.TALIB_TANWIN]}):
        row.check(f"ART[{entry}]" in nfc(definition_of(request)), f"GoldenDict has not sent the entry {entry}")
    row.equal("GoldenDict's log", answers, ['Anki response: {"error":null,"result":1}'])
    with open(f"{LOGS}/g11-request.json", "w", encoding="utf-8") as file:
        file.write(request["incoming"])


def g12(gate, row):
    """The `(+)` of gd-arabic makes a card without a definition, also when its block is collapsed."""
    gate.open_student()
    recognised = {}
    for state, display in (("open", "block"), ("collapsed", "none")):
        if state == "collapsed":
            gate.gd.click(one(f"#gddictname-{gate.own} .gddicttitle"))
            time.sleep(0.5)
        row.equal(f"{state}: display", gate.gd.js(f"getComputedStyle({one(f'#gd-{gate.own}')}).display"), display)
        request = gate.check_card(row, state, gate.plus("gd-arabic"), STUDENT, "")
        text = definition_of(request)
        row.check(text.startswith(MARKER), f"{state}: the text that was sent does not begin with the marker")
        # Is the text recognised without its marker too, by its words?
        changed = json.loads(request["incoming"])
        changed["params"]["note"]["fields"]["VocabDef"] = text.replace(MARKER[0], "")
        call = [PROGRAM, "anki-rewrite"]
        answer = subprocess.run(call, input=json.dumps(changed).encode(), capture_output=True, check=True)
        recognised[state] = json.loads(answer.stdout)["params"]["note"]["fields"]["Definition"] == ""
    row.equal("recognised without the marker", recognised, {"open": True, "collapsed": False})
    row.note = "without the marker the text is recognised too: " + ", ".join(
        f"{state} {'yes' if yes else 'no'}" for state, yes in recognised.items())


def g13(gate, row):
    """The shortcut sends the entry that was clicked, or what is selected. Before that it sends no text, or now and then
    that of gd-arabic's own block, which is no definition."""
    gate.open_student()
    entry = one(f"#gd-{gate.ids['GATE-W1']} .testart")
    screen = VNC()

    def shortcut():
        screen.shortcut(CONTROL, SHIFT, ord("N"))

    gate.check_card(row, "at once", shortcut, STUDENT, "")

    gate.gd.click(entry)
    time.sleep(0.5)
    text = gate.text_of("GATE-W1")
    row.check(words.body("GATE-W1", words.TALIB) in text, f"the entry says {text}")
    gate.check_card(row, "after a click", shortcut, STUDENT, text)

    piece = "ART[W1"
    left, top = corner_of_page(gate.gd, screen)
    start, end, middle = gate.gd.js(f"""(text => {{
      const piece = document.createRange();
      piece.setStart(text, 0);
      piece.setEnd(text, {len(piece)});
      const box = piece.getBoundingClientRect();
      return [box.left + 1, box.right - 1, box.top + box.height / 2];
    }})({entry}.firstChild)""")
    screen.drag((left + start, top + middle), (left + end, top + middle))
    time.sleep(0.5)
    row.equal("selected text", gate.gd.js("getSelection().toString()"), piece)
    gate.check_card(row, "with a selection", shortcut, STUDENT, piece)
    screen.close()
    row.note = "Definition: at once empty, after a click the entry, with a selection the selected text"


def corner_of_page(gd, screen):
    """Where the page begins on the screen. The pointer moves until the page says where it is."""
    gd.js("document.addEventListener('mousemove', event => { window.pointer = [event.clientX, event.clientY]; }); 0")
    for step in range(60):
        gd.js("window.pointer = null")
        x, y = 16 * step, 12 * step
        screen.pointer(x, y)
        place = gd.js("window.pointer")
        if place:
            return x - place[0], y - place[1]
    raise LookupError("the pointer never came to the page")


def g14(gate, row):
    """A Japanese note comes to Anki as GoldenDict has sent it, byte for byte."""
    gate.gd.lookup(words.KAKI, JAPANESE)
    request, _, _ = gate.send(row, "(+)", gate.plus("GATE-JA"))
    row.equal("what the hook made of it", request["hook"], None)
    row.check(gate.anki.read(gate.anki.path)[-1]["body"] == request["incoming"], "Anki got another request")


def g15(gate, row):
    """GoldenDict waits for the program less than 10 ms, and so does the router."""
    times = {}
    for name, command, options in (
        ("lookup", f"{PROGRAM} --word x --sentence '{SENTENCE}'", []),
        ("anki-rewrite", f"{PROGRAM} anki-rewrite", ["--input", f"{LOGS}/g11-request.json"]),
    ):
        result = f"{LOGS}/hyperfine-{name}.json"
        call = ["hyperfine", "-N", "--warmup", "5", *options, "--export-json", result, command]
        subprocess.run(call, capture_output=True, check=True)
        with open(result, encoding="utf-8") as file:
            measured = json.load(file)["results"][0]
        # Since hyperfine 2 the mean stands in a summary for each thing that is measured.
        times[name] = measured.get("summary", {"time_wall_clock": measured})["time_wall_clock"]["mean"] * 1000
        row.check(times[name] < 10, f"{name} takes {times[name]:.1f} ms")
    row.seen["milliseconds"] = times
    row.note = ", ".join(f"{name} {time:.1f} ms" for name, time in times.items())


def g16(gate, row):
    """As long as no word was clicked there is no card, and GoldenDict is told why.

    GoldenDict's window is not looked at. It says only "Anki: post to Anki failed", without the reason. The code that
    writes this also writes the line of the log (GoldenDict-ng 26.11.3, src/ankiconnector.cc).
    """
    gate.open_sentence()
    request, notes, answers = gate.send(row, "(+)", gate.plus("gd-arabic"))
    reason = "gd-arabic: no word chosen: click a word of the sentence first, then send the card"
    row.equal("notes for Anki", notes, [])
    row.equal("answer", json.loads(request["answer"]), {"result": None, "error": reason})
    row.equal("GoldenDict's log", answers, [f'Anki response: {{"error":"{reason}","result":null}}'])


def g17(gate, row):
    """Words that are selected in the sentence are no definition."""
    gate.open_student()
    gate.gd.js(f"""(() => {{
      const words = document.createRange(), last = {gate.word_link(4)};
      words.setStart({gate.word_link(3)}, 0);
      words.setEnd(last, last.childNodes.length);
      getSelection().removeAllRanges();
      getSelection().addRange(words);
    }})()""")
    request = gate.check_card(row, "(+)", gate.plus("GATE-W1"), STUDENT, "")
    row.equal("what GoldenDict has sent", trimmed(definition_of(request)), f"{words.ILA} {AL_MAKTABA}")


def g18(gate, row):
    """After a click on another reading, page and card are about this one, until the root is clicked."""
    gate.open_sentence()
    gate.gd.follow(gate.word_link(1))
    gate.look(row, "the word")
    go = {"word": ZAHAB_GO, "lines": [f"{ZAHAB_GO} √ {words.ZAHAB}", ZAHHAB_GILD], "roots": [words.ZAHAB]}
    row.equal("line for the word", gate.line(), go)

    gate.gd.follow(f"""Array.from(document.querySelectorAll('#gd-{gate.own} .gda-alt a')).find(
      link => link.textContent.normalize('NFC') === {json.dumps(ZAHHAB_GILD)}.normalize('NFC'))""")
    page = gate.look(row, "the other reading")
    row.equal("line for the other reading", gate.line(), {
        "word": ZAHHAB_GILD, "lines": [f"{ZAHHAB_GILD} √ {words.ZAHAB}", ZAHAB_GO], "roots": [words.ZAHAB],
    })
    row.equal("highlighted with the other reading", gate.sentence()[1], [words.ZAHAB])
    row.check(set(names({"GATE-W1": [words.ZAHAB]})) <= set(entries(page)), "the entry of the word is not there")
    text = gate.text_of("GATE-W1")
    card = {
        "Sentence": f"<b>{words.ZAHAB}</b> {AT_TULLAB} {words.ILA} {AL_MAKTABA}",
        "Word": ZAHHAB_GILD,
        "Gloss": "gild",
    }
    gate.check_card(row, "(+)", gate.plus("GATE-W1"), card, text)

    gate.gd.follow(one(f"#gd-{gate.own} .gda-main .gda-root a"))
    gate.look(row, "the root")
    row.equal("line for the root", gate.line(), go)


ROWS = (g1, g2, g3, g4, g5, g6, g7, g8, g9, g10, g11, g12, g13, g14, g15, g16, g17, g18)


def main():
    gate, failed = Gate(), False
    for number, check in enumerate(ROWS, 1):
        row = Row()
        try:
            gate.gd.attach()
            check(gate, row)
        except Exception as error:  # A row that can't be finished has failed. The next ones can still say something.
            row.wrong.append(f"{type(error).__name__}: {error}")
            row.seen["error"] = traceback.format_exc()
        failed = failed or bool(row.wrong)
        result, note = "PASS", row.note
        if row.not_run:
            result, note = "not run", f"{row.not_run}; the rest of the row holds"
        if row.wrong:
            result, note = "FAIL", "; ".join(row.wrong)
        save(f"gate-{number}", {"row": check.__doc__, "result": result, "wrong": row.wrong, "seen": row.seen})
        print(f"G{number:<3} {result:<8} {note}".rstrip(), flush=True)
    return failed


if __name__ == "__main__":
    sys.exit(main())
