<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# The rehearsal in GoldenDict

`gate.sh` installs gd-arabic in a GoldenDict that has nothing to do with yours, uses it like a reader, and compares what
GoldenDict shows and sends to Anki with what has to be there. It takes about a minute. Run it before a release, after a
change of `assets/`, and when a new version of GoldenDict is out:

```sh
cargo build --locked --release
tests/sandbox/gate.sh
```

`cargo test` never starts the sandbox.

## Fresh Anki installation

After installing Anki and [AnkiConnect](https://ankiweb.net/shared/info/2055492159) locally,
run this from the project root. Adjust the last argument if your add-on is elsewhere.

```sh
cargo build --locked --release
tests/sandbox/gate.sh --fresh-anki "$HOME/.local/share/Anki2/addons21/2055492159"
```

This mode uses the system Anki executable and its Python modules. It copies only the four Python
source files of AnkiConnect into an empty profile with fresh settings. Anki starts inside the
sandbox after the isolation checks pass. There is no external router, saved profile or copy of
`assets/anki` inside the test installation. GoldenDict reads the generated morphology folder directly.

The test also runs `setup --yes --anki` on a separate GoldenDict configuration and checks that
`uninstall` restores that file without removing the new Anki deck or changing the main test profile.

The test checks refusal while Anki is closed, conflicting ports and note types, an existing router,
a dry run, creation of the deck and nine fields, backups, reruns and port changes. It clicks **(+)**
in GoldenDict and reads the saved notes and rendered cards back through AnkiConnect. It checks
`الطلاب` in Arabic and mixed-language sentences, a standalone `طالِب`, a manual selection under
**Other meanings**, and `بِسْمِ` with its original marks.
It closes GoldenDict, verifies the receiver has stopped and exports again after restarting.
The six test notes stay in the sandbox. This mode requires the sample MDX. It skips the
multilingual checks and the speed measurement, so it does not need `hyperfine` or `ja_JP`.

## Multilingual router

The rehearsal starts with a Japanese group, an unrelated program and a custom Anki destination.
It checks the preview, refusal to replace the existing route, repeated setup, and rollback before
and after GoldenDict rewrites the XML. It also checks that setup refuses to write while GoldenDict runs.

Row G15 measures how long gd-arabic takes. It fails when the computer is busy with something else, for example with a
build. So start the gate when nothing else is running.

## What it needs

- `bwrap` (bubblewrap), `python3` and `hyperfine`
- `goldendict` (GoldenDict-ng) with Qt's platform plugin `vnc`, which is a part of Qt (`libqvnc.so`)
- `~/.local/share/gd-arabic/morph.idx`, the file that `gd-arabic build-data` makes
- the network, but only the first time: it makes a Python environment in `~/.cache/gd-arabic-dev/mdict-venv` with the
  package `mdict-utils`, which writes the MDX dictionary. Without it the rows G3 and G6 say `not run`.
- the Hunspell dictionary `ja_JP` in `/usr/share/hunspell`. Without it a part of the row G10 is left out, and the row
  says `not run`.

## What it does to your computer

Nothing. GoldenDict runs in a sandbox with a network, processes and a home folder of its own, and it has no window. Your
own GoldenDict and Anki can go on running: the sandbox can't see them, and the rehearsal checks that before it starts
GoldenDict (`logs/preflight.txt`). Apart from the Python environment, it writes only to its own folder,
`~/.cache/gd-arabic-dev/sandbox/sb`. You can name another folder below `~/.cache/gd-arabic-dev/sandbox/`. **The folder
is emptied first.**

G1 checks that the panel requests Noto Naskh Arabic. G4 checks that a root dictionary stays visible and that
a secondary root article in a word dictionary is still readable under **Other meanings**. G6 compares a direct
lookup of `علم` with a sentence containing `عِلْم`, then selects the alternative `عَلَم` and checks the Anki export.
It also distinguishes `أب` from `أبّ` and checks the click on `بِسْمِ`. For `المائة`, the panel and the card
should show `ال + مائة` while the dictionary lookup uses `مئة`. Two MDX keys for one article should
give one copy on the card. A different definition with the same reading should remain visible. All the numbered
senses of the verb `رَجَع` have to stay visible, and so do the prepositions `بَيْنَ` and `عِنْد`, which the morphology
database calls nouns.

## What you see

The default multilingual test prints one line for each of the 19 rows, `PASS`, `FAIL` or `not run`, and at the end the folder with the logs. The exit status
is 0 if no row has failed. What a row looks at stands in `gate_driver.py`, in the function with its number, and for G19
at the end of `gate_session.sh`. In the logs:

- `gate-N.json`: what the row N has seen, and what of it is wrong
- `router.jsonl`: every request that GoldenDict has sent to Anki, what gd-arabic made of it, and the answer
- `anki.jsonl`: what has come to Anki, or rather to `recorder.py`, which stands in for it
- `goldendict-1.log` and `goldendict-2.log`: what GoldenDict itself has written
- `cfgtest.txt`: the tests of `assets/install/add-to-goldendict.py`, the script that changes GoldenDict's settings
