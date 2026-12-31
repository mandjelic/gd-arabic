# SPDX-License-Identifier: GPL-3.0-or-later
"""Print the settings with which GoldenDict starts for the first time, before gd-arabic is added to them.

usage: gate_config.py DICTIONARIES MORPHOLOGY JAPANESE_ID [JAPANESE_MORPHOLOGY_ID]

DICTIONARIES and MORPHOLOGY are the two folders. There is one group, with the Japanese dictionary and, if its id is
given, the Japanese morphology dictionary. This one is ticked in any case, because GoldenDict passes over what it does
not find. And there is one program that has nothing to do with gd-arabic. When GoldenDict exits, it writes all this in
its own form.
"""
import sys
from xml.sax.saxutils import escape, quoteattr

PREFERENCES = {
    "interfaceLanguage": "en_US",
    # GoldenDict stands alone here: there is no tray, no clipboard, no keyboard of a desktop, and no network.
    "enableTrayIcon": 0,
    "enableMainWindowHotkey": 0,
    "enableClipboardHotkey": 0,
    "trackClipboardScan": 0,
    "trackSelectionScan": 0,
    "checkForNewReleases": 0,
    "storeHistory": 0,
    # The two that gd-arabic needs.
    "ignoreDiacritics": 0,
    "ignorePunctuation": 1,
}
ANKI = {
    "host": "127.0.0.1",
    "port": 18766,
    "deck": "Any deck",
    "model": "Any note type",
    "text": "VocabDef",
    "word": "VocabKanji",
    "sentence": "SentKanji",
    "addAudio": 0,
}


def elements(values, indent):
    return [f"{indent}<{name}>{escape(str(value))}</{name}>" for name, value in values.items()]


def settings(dictionaries, morphology, japanese, japanese_morphology=None, fresh=False):
    members = [f'   <dictionary name="GATE-JA">{japanese}</dictionary>']
    if japanese_morphology:
        members.append(f'   <dictionary name="Japanese (JP) Morphology">{japanese_morphology}</dictionary>')
    anki = [] if fresh else [
        '  <ankiConnectServer enabled="1">',
        *elements(ANKI, "   "),
        "  </ankiConnectServer>",
    ]
    return [
        '<config version="2">',
        f' <paths>\n  <path recursive="1">{escape(dictionaries)}</path>\n </paths>',
        " <groups>",
        '  <group id="1" name="\u65e5\u672c\u8a9e">',  # 日本語
        *members,
        "  </group>",
        " </groups>",
        f" <hunspell dictionariesPath={quoteattr(morphology)}>",
        "  <enabled>ja_JP</enabled>",
        " </hunspell>",
        " <mediawikis/>",
        " <websites/>",
        " <dictservers/>",
        " <programs>",
        '  <program id="0123456789abcdef0123456789abcdef" name="Another program" commandLine="/usr/bin/true"'
        ' enabled="1" type="1" icon=""/>',
        " </programs>",
        " <preferences>",
        *elements(PREFERENCES, "  "),
        *anki,
        " </preferences>",
        "</config>",
    ]


args = [arg for arg in sys.argv[1:] if arg != "--fresh-anki"]
print("\n".join(settings(*args, fresh="--fresh-anki" in sys.argv)))
