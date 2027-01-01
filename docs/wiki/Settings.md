The defaults fit both guided and manual set-up. To change one, write it into `~/.config/gd-arabic/config.toml`.
On Windows the file is `%APPDATA%\gd-arabic\config.toml`.

```toml
group = "Arabic"            # the GoldenDict group with the Arabic dictionaries
include_root = true         # a click shows the entries of the root as well
lane_dictionary = "Lane"    # the dictionary that files a verb under "verb + ه": a part of its name, or its id

[anki]
deck = "Arabic Mining"
model = "Arabic Sentence"   # the next seven fields are used by GoldenDict
word = "Word"               # required, even with a custom note type
sentence = "Sentence"       # an empty name here or below means that the note type has no such field
gloss = "Gloss"
definition = "Definition"
root = "Root"
info = "Info"
audio = "Audio"
allow_duplicate = true
tags = ["gd-arabic"]
connect_port = 8765         # AnkiConnect on this computer
router_file = ""            # set only for an existing external router
```

After a change of one of the first three, run `gd-arabic index && gd-arabic links` again.

## Folders

`data_dir`, `gd_config` and `gd_index_dir` name other places for the data folder, for GoldenDict's settings file and
for its index folder. Write them above the line `[anki]`, like the first three, and give them full paths, without `~`.

## The system's spelling dictionary

gd-arabic does not use the system's Arabic spelling dictionary (`hunspell-ar`), and that dictionary should stay unticked
in GoldenDict's list of morphology dictionaries: it has no dictionary form for verbs or broken plurals and no roots, and
in the Arabic group it adds wrong stems and "Spelling suggestions". The entry "Arabic (GDARABIC) Morphology" in the same
list is gd-arabic's own link table.
