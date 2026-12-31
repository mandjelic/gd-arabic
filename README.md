<h1 align="center">
  <picture>
    <source media="(max-width: 600px)" srcset="assets/header-small.svg">
    <img src="assets/header.svg" alt="gd-arabic" width="100%">
  </picture>
</h1>

<p align="center">
  Click a word in <a href="https://github.com/xiaoyifang/goldendict-ng">GoldenDict-ng</a> to look up its dictionary form and root.<br>
  Save the whole sentence to Anki with that word highlighted.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#anki">Set up Anki</a> ·
  <a href="#video-integration">Video Integration</a> ·
  <a href="#commands">Commands</a> ·
  <a href="#settings">Settings</a> ·
  <a href="#data-and-licences">Data and licences</a>
</p>

## Install

Start with [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng) and your own Arabic dictionaries.
Anki is optional. Choose a package from [GitHub Releases](https://github.com/mandjelic/gd-arabic/releases).

| System | Download | What to do |
|---|---|---|
| Windows 10 (1809+) or 11, x64 | `gd-arabic-windows-x86_64-setup.exe` | Run the installer, then follow the [Windows instructions](packaging/Windows.txt). |
| Linux, most PCs | `gd-arabic-linux-x86_64.tar.gz` | Extract it and run `bash install.sh` in the extracted folder. |
| Linux, ARM64 | `gd-arabic-linux-aarch64.tar.gz` | Extract it and run `bash install.sh` in the extracted folder. |
| Nix on Linux | [Use the flake](#nix) | Install the package and run `gd-arabic-setup`. |

The installers download and verify the [Arabic database](#data-and-licences) and build the offline index.
They leave your GoldenDict and Anki settings alone. Quit GoldenDict before upgrading. On Windows,
close any manually opened Anki receiver window too. Existing databases
and local `src/roots.tsv` files are reused. After upgrading, run `gd-arabic links && gd-arabic doctor`.

**Linux** — Use `uname -m` to identify your CPU. The archive includes a compiled program. You need Bash,
curl, unzip and coreutils. The installer writes to `~/.local/bin`. If it prints a PATH command, run it
in the same terminal. Continue with [guided setup](#guided-setup).

**Standalone binaries** — For an existing setup, download the file for your CPU without
`.tar.gz` or `-setup.exe`. Rename it to `gd-arabic` (Windows: `gd-arabic.exe`) and on Linux run
`chmod +x gd-arabic`. These files contain only the program. For source builds or manual data setup,
see [Set-up](#set-up).

### Nix

With flakes enabled on x86-64 or ARM64 Linux, run

```sh
nix profile install github:mandjelic/gd-arabic
gd-arabic-setup
```

Use `nix profile install .` to install from a local checkout instead. The setup command builds the
database in your user data folder. Continue with [guided setup](#guided-setup).

### Guided setup

1. Add your dictionaries in GoldenDict-ng. Wait for the headword cache to finish, then quit GoldenDict
   completely, including the tray icon.
2. Run `gd-arabic setup` or choose **Start → gd-arabic → Connect GoldenDict** on Windows.
   Choose dictionary numbers separated by spaces and confirm the preview.
3. Reopen GoldenDict and select **Arabic**. Try `ذهب الطلاب إلى المكتبة` and click `الطلاب`.

Setup looks for Arabic script in cached headwords. Review the list because other languages can use the
same script. It keeps all existing members of the target group, puts the program first and morphology last,
builds the indexes and runs `doctor`. To preview without writing, use `gd-arabic setup --dry-run`.
For unattended setup, repeat `--dictionary "Dictionary name"` as needed with `--yes`. With no names,
a new group uses all detected candidates and an existing group keeps its current selection.

**If you use other languages**, setup leaves other groups, programs and Anki routes in place.
Changing how GoldenDict treats punctuation and diacritics affects every language. Setup asks first.
Without that change, some root links may be missing and `doctor` can flag punctuation.
Use `--search-preferences` to opt in explicitly. Use `--anki` for a fresh Anki setup or follow
[existing router instructions](#existing-multilingual-router) for a custom destination.
If you already use other morphology dictionaries, keep their folder and follow [step 5](#connect-goldendict)
to link the two Arabic files before running setup. On Windows see [manual setup](packaging/Windows.txt).

**Undo setup** with `gd-arabic uninstall --dry-run`, then `gd-arabic uninstall` with GoldenDict closed.
The private backup beside the configuration file (`config.before-gd-arabic-setup.json`) contains settings
that may include credentials. Keep it private. Undo preserves unrelated changes and stops if the settings
it needs to restore have been edited. It keeps your executable, data, dictionaries, Anki deck and cards.

## Demo

**From an Arabic subtitle to an Anki card** · 56 seconds

https://github.com/user-attachments/assets/8a10f536-b1a7-446c-8005-671c421ebe84

In this demo, [mpvacious](https://github.com/Ajatt-Tools/mpvacious) sends subtitles from [mpv](https://mpv.io/)
to [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng). The lesson is from [أتقن العربية](https://www.youtube.com/watch?v=hZw_e2hPyJw).

[Set up video integration](https://github.com/mandjelic/gd-arabic/wiki/Video-Integration)

## From a sentence to a card

<p align="center" dir="rtl" lang="ar">ذهب <strong>الطلاب</strong> إلى المكتبة</p>
<p align="center"><em>The students went to the library.</em></p>

1. Choose the **Arabic** group in GoldenDict and paste the sentence into the search box.
   Each word your dictionaries recognise becomes a link.
2. Click **الطلاب**. The panel shows `ال + طلاب`, the dictionary form **طالِب** and the root **طلب**.
   The definitions appear in the dictionaries below. The sentence stays in view as you follow links.
3. Click **(+)** beside the definition you want. The front of the Anki card highlights **الطلاب** in the
   original sentence. The back adds the dictionary form, root and your chosen definition.

gd-arabic works offline with your own Arabic dictionaries. Anki is optional. If you use Anki and AnkiConnect,
[one command](#first-setup) sets up the deck and note type.

<details>
<summary>How gd-arabic handles spelling, vowel marks and multiple meanings</summary>

- **Spelling.** GoldenDict looks up the spellings your dictionaries use, including differences in vowel marks
  and hamza. In `بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ`, click `بِسْمِ` to see `ب + اسم` and open `اِسْم`.
  The lookup restores the omitted alef. The sentence and card keep `بِسْمِ` exactly as typed.
  Unvowelled `بسم الله` also selects `اسم`. The vowels in `بَسَمَ` identify the verb “he smiled”.
- **Other readings.** Click a vowelled form or a root in the panel to look it up. Definitions appear in the
  dictionary entries below. Expand **Other meanings** to see alternatives.
- **Entry order.** gd-arabic compares headings, vowel marks, word classes and roots. In a sentence, clicking
  `مُؤْمِنُونَ` puts `مُؤْمِن` (root `أمن`) first and folds the personal name when the dictionary labels it.
  Looking up `مؤمن` directly shows all entries. Equally likely matches stay together, and senses under one
  heading stay intact.
- **Repeated words.** If several words lead to the same lookup, GoldenDict sends the same query for each.
  The panel and card highlight them all. The analysis describes the first match.
- **Missing entries.** Words absent from your dictionaries stay as plain text. A single unknown word shows
  “no entry found”. Text without Arabic letters leaves lookups in other languages unchanged.

</details>

## Commands

| Command | What it does |
|---|---|
| `gd-arabic setup [--dry-run]` | [Connect GoldenDict](#guided-setup), build indexes and check the result. |
| `gd-arabic uninstall [--dry-run]` | Undo the GoldenDict changes made by setup. |
| `gd-arabic --word W --sentence S` | The lookup. GoldenDict runs it and shows the HTML that it prints. |
| `gd-arabic build-data --db FILE [--root-evidence TSV]` | Compiles the morphology database and optional local dictionary evidence into `morph.idx`. |
| `gd-arabic index` | Builds `headwords.idx` from the headword lists that GoldenDict wrote. |
| `gd-arabic links` | Writes the link table, `ar_GDARABIC.aff` and `ar_GDARABIC.dic`, from the two indexes. |
| `gd-arabic doctor` | Checks the whole set-up and says what is missing or out of date. It only reads. |
| `gd-arabic analyze TEXT…` | Shows for each word of a text which dictionary forms it can belong to, the most probable one first. |
| `gd-arabic lex WORD…` | Shows what `morph.idx` holds for a dictionary form: word class, root and meaning. |
| `gd-arabic dict-id FILE…` | Prints the id that GoldenDict gives the dictionary with this main file. |
| `gd-arabic setup-video [--dry-run]` | [Connect mpv and mpvacious](#video-integration) for subtitle lookups. |
| `gd-arabic uninstall-video [--dry-run]` | Undo video changes and keep the player. |
| `gd-arabic setup-anki` | Sets up the Arabic deck, note type and built-in receiver. See [Anki](#anki). |
| `gd-arabic anki-rewrite` | Reads an AnkiConnect `addNote` request on stdin, writes the request for the Arabic card to stdout. |

`gd-arabic --help` lists the options.

<details>
<summary>How to read the command output</summary>

`lex` prints one line for each entry, and it does not matter whether you type vowel marks. The database hides every و,
every ي and every hamza of a root. Without extra evidence, `قال` can show `ق#ل|WYH`. The `#` is the hidden letter.
gd-arabic first tries و (W), then ي (Y), then a hamza (H). With dictionary support for `قول` you see `ق#ل|W`.
A root with two hidden letters is followed by pairs of these letters
with a score, the most likely pair first.

`analyze` prints the readings of each word, and these are their fields:

| Field | What it says |
|---|---|
| `lemma`, `key` | The dictionary form with vowel marks and without them. A link looks up the `key`. |
| `pos`, `label` | The word class as the database names it, and in English. |
| `rootinfo` | The root, written as `lex` writes it. |
| `lexemes` | The entries of the database that are shown as this one reading. They have the same dictionary form, word class and root. |
| `gloss` | The meaning of the dictionary form. |
| `seg`, `parts` | The word taken apart, as in `و + ال + مكتبة`, and the number of its parts. |
| `respelled` | `yes` if the database spells the word with other letters, for example `إلى` for `الى`. |
| `rescued` | `yes` if this is a command form that the database lacks. gd-arabic makes it from the present tense, so it is always `respelled`. |
| `marks` | How many of the vowel marks in the text this reading repeats. Readings that the marks rule out are not listed. |
| `closed` | `yes` if this is a function word, such as a preposition, that is preferred to more probable words. |
| `score` | How probable the reading is, as a logarithm. Parts such as `و` and other spellings make it smaller. |

The line above the readings has the word and its `form`: the spelling that was analysed. `none` means that a field is
empty.

When `headwords.idx` is there, `analyze` also says what your dictionaries have for the word, and what a lookup makes of
it. `target` and `selected` stand behind the word, the other fields under each reading:

| Field | What it says |
|---|---|
| `target` | What a click on the word looks up. With `none` the word is no link. |
| `content` | `yes` if a dictionary has this dictionary form. |
| `chosen` | `yes` for the reading that the link of the word stands for. It is the first one with `content: yes`, or else the first of all. |
| `roots` | The roots of this reading that your dictionaries have, the most likely one first. `أكل اكل \| وكل` are two roots, and the first one is written in two ways. |
| `selected` | `yes` if a lookup of W highlights this word in the sentence. You give W with `--word W`. |
| `active` | `yes` for the reading that is meant by W. The line under the sentence describes it, for the first highlighted word. |

With `--lines FILE` the texts come from a file, and each line is a sentence of its own. `--format json` prints one JSON
object for each word, for other programs. `--format raw` takes every argument as one word and prints all analyses that
the database has for it, also as JSON, before gd-arabic chooses and orders them.

`index` prints one line for each dictionary in your Arabic group: how many headwords it has, and what they are. Words
go into `headwords.idx`, and so do root notations. These are roots written with spaces, with a bar or with a number,
such as `ك ت ب`, `أتو|أتا` and `أبت3`. The rest is only counted: phrases, because gd-arabic links single words;
`other`, which is written like a root but is too short or too long for one; and headwords that have no Arabic letter or
more than 100 characters.

`no headword list` behind a name means that GoldenDict has not written the list of this dictionary yet (step 3 below),
or that it never writes one, as for Forvo and text-to-speech voices. Programs, web sites, morphology dictionaries and
dictionaries that are switched off are not listed at all.

With `--from-lists DIR` the headwords come from text files instead. Every file `*.txt` in the folder counts as a
dictionary, with one headword on each line.

`links` writes the link table into the folder `hunspell` of the data folder, or into the folder that you give with
`--out DIR`. Each line of the table has a key, which is a word without vowel marks, and a value: one more string that
GoldenDict looks up together with this word. The command prints how many lines there are of each kind:

| Kind | The value |
|---|---|
| `keys` | The key itself. With this line a lookup of `كِتَابٌ` finds `كتاب` as well. |
| `spellings` | The word as one of your dictionaries spells it, for example `كِتَاب`. |
| `twins` | The word with other letters, as another dictionary writes it: `مسئول` for `مسؤول`. |
| `roots` | The root and a comma: `كتب،`. The dictionaries find `كتب` all the same, if "Ignore punctuation while searching" is on in the preferences. The comma keeps GoldenDict from going on to the values of the key `كتب`, which belong to other words. |
| `root notations` | The root as some dictionaries write it: `0 ك ت ب`. |
| `verbs with ه` | A verb with this pronoun, if the dictionary of the setting `lane_dictionary` files it so: `كتبه`. |

`left out` counts what cannot be written into such a file, for example a headword with a `#` in it. `keys cut by the
limit` are words with very many values. A dictionary in the StarDict format ignores all values when there are 100 or
more, so gd-arabic keeps fewer than 90 for each word, the most important ones.

With `--report` the command also lists the twenty keys with the most lines, the keys that were cut and the values that
were left out. `collected` is the number of strings that GoldenDict looks up for a key in the end, besides the key
itself. It can be larger than the number of lines, because GoldenDict takes the values of the values as well.

`doctor` prints a line for each check. `ok` is good. `FAIL` means that something is missing, wrong or out of date, and
the line says what to do about it. `warn` means that something could be better, or that the command cannot know
whether it is right. For example, there is a `warn` for each dictionary without a headword list, and a text-to-speech
voice never has one. If there is a `FAIL`, the command ends with status 1.

The lines with `info` are no checks. They show the data folder, how much is in the indexes and in the link table, where
GoldenDict sends its Anki cards and how it names their fields, the settings for the Arabic cards, and which dictionary
`lane_dictionary` means.

`dict-id` prints the id and the file. GoldenDict knows its dictionaries by these ids, and its settings list the
dictionaries of a group by them. FILE is the main file of the dictionary: `.mdx`, `.ifo`, `.dsl`, `.dsl.dz`, or `.aff`
for a morphology dictionary, which need not be there yet. The command looks for the other files that belong to it.

For a dictionary in another format use `--files`. Then you get one id, made from the names of exactly the files that you
give, so they have to be those that GoldenDict counts. For most formats these are all files of the dictionary. A `.gls`
counts without its archive (`….files.zip`), and for EPWING the folder that has the file `catalogs` counts as well. The
command cannot give the id of a `.zim`, because GoldenDict takes a checksum that stands in the file.

The id that the command prints depends only on the names of the files and their folder, not on what is in them. So give
the full path, with the folder as it stands in GoldenDict's settings. A path through a symbolic link gives another id
than the path that the link leads to.

GoldenDict ignores a wrong id in a group and says nothing about it. So check the id when GoldenDict has read the
dictionary: then there is a file with the id as its name in `~/.cache/goldendict/index`. A morphology dictionary has no
such file.

</details>

## Set-up

For automatic configuration after installation, use [guided setup](#guided-setup). The steps below are the manual alternative.

A script can do the part in GoldenDict's dialogs for you (step 6 and the group of step 3). It is described below these
steps.

1. Build and install the program on Linux with a current Rust toolchain.

   ```sh
   cargo build --locked --release
   install -Dm755 target/release/gd-arabic ~/.local/bin/gd-arabic
   ```

   The next steps start the program by its name. For that, the folder `~/.local/bin` has to be on your `PATH`. If it is
   not, write `~/.local/bin/gd-arabic` instead of `gd-arabic`.

2. Download the morphology database and compile it locally. Lookups work offline.

   ```sh
   mkdir -p ~/.local/share/gd-arabic/src
   cd ~/.local/share/gd-arabic/src
   curl -LO https://github.com/CAMeL-Lab/camel-tools-data/releases/download/2022.03.21/morphology_db_calima-msa-r13-0.4.0.zip
   unzip morphology_db_calima-msa-r13-0.4.0.zip
   gd-arabic build-data --db ~/.local/share/gd-arabic/src/morphology.db
   ```

   The last command takes about a second. It says how much it has found and writes `morph.idx` into the folder
   `~/.local/share/gd-arabic`. Keep `morphology.db`: a later version of gd-arabic may ask you to compile it again.
   After that, run `gd-arabic links` again, because the link table is made from `morph.idx` too.

   If you have Buckwalter's Arabic-English StarDict edition, you can use its vocalised forms and word classes
   to resolve missing root letters. You can also cross-check them against the Dictionary of Contemporary Arabic
   Language. From the project directory, set `BUCKWALTER` to your `.ifo` file and `CONTEMPORARY` to your `.mdx` file.

   ```sh
   src="$HOME/.local/share/gd-arabic/src"
   python3 assets/install/root-evidence.py --buckwalter "$BUCKWALTER" \
       --contemporary "$CONTEMPORARY" > "$src/roots.tsv" &&
   gd-arabic build-data --db "$src/morphology.db" --root-evidence "$src/roots.tsv"
   ```

   Omit `--contemporary "$CONTEMPORARY"` for Buckwalter alone. Only the MDX reader needs the Python package
   `mdict-utils`. The TSV holds the source, headword, word class and root. The compiler keeps its usual guesses
   when the evidence conflicts. The TSV is only read at build time. Keep it locally and supply it on each rebuild.

### Connect GoldenDict

3. Add your Arabic dictionaries to GoldenDict and put them into a group with the name `Arabic`. Start GoldenDict again
   and leave it open until it has written its headword lists. While it works, the status bar says "Now building
   headwords cache". Then close GoldenDict.

4. Build the index of your headwords and the link table.

   ```sh
   gd-arabic index
   gd-arabic links
   ```

   If `index` says `no headword list` for one of these dictionaries, do step 3 again.

5. Open **Edit → Dictionaries → Sources → Morphology**. If you have no other morphology dictionaries,
   you can choose `~/.local/share/gd-arabic/hunspell` directly and skip the commands below.

   If you already use morphology dictionaries, keep that folder. Link the two generated files into it once.
   These commands assume the folder is `/usr/share/hunspell`. Substitute your own folder if it differs.

   ```sh
   sudo ln -s ~/.local/share/gd-arabic/hunspell/ar_GDARABIC.aff /usr/share/hunspell/ar_GDARABIC.aff
   sudo ln -s ~/.local/share/gd-arabic/hunspell/ar_GDARABIC.dic /usr/share/hunspell/ar_GDARABIC.dic
   ```

6. Start GoldenDict and open Edit → Dictionaries.

   - Sources → Morphology: tick "Arabic (GDARABIC) Morphology".
   - Sources → Programs: add an entry, tick "Enabled", choose the type Html, and give it a name and this command
     line. Write the full path of the program: GoldenDict uses no shell, so `~` does not work here.

     ```
     /full/path/to/gd-arabic --word %GDWORD% --sentence %GDSEARCH%
     ```

   - Groups: in the group `Arabic`, put the program first and "Arabic (GDARABIC) Morphology" last. When you go from
     Sources to Groups, GoldenDict asks whether you accept the changes. Choose "Accept", or the two are not listed.

   In Edit → Preferences → Advanced, keep "Ignore punctuation while searching" on and "Ignore diacritics while
   searching" off.

7. Run `gd-arabic doctor` to check the installation. To send cards from GoldenDict, follow [Anki](#anki).

### The script for GoldenDict's settings

`assets/install/add-to-goldendict.py` makes the group, adds the program and ticks the link table. It needs only
Python 3. It adds lines to GoldenDict's settings file and leaves all others as they are. Only an empty element, such as
`<groups/>`, is opened up into a line for its start and one for its end. The file as it was stays beside the new one,
with the name `config.before-gd-arabic`.

In step 3, add your dictionaries but make no group. If the box under Sources → Morphology is empty, choose the folder
there now (step 5), because the id of the link table depends on it. When GoldenDict has written its headword lists and
is closed, ask for the ids of the dictionaries and of the link table. The link table need not be there yet, but its
folder has to be the one that GoldenDict shows there.

```sh
gd-arabic dict-id ~/dictionaries/one/one.ifo ~/dictionaries/lane/lane.mdx /usr/share/hunspell/ar_GDARABIC.aff
```

Then go to the folder of this repository, and give the script each name with its id, in the order in which you want to
see the dictionaries. The link table comes last. The program itself is put before them.

```sh
python3 assets/install/add-to-goldendict.py --dry-run \
  --config ~/.config/goldendict/config \
  --program-name gd-arabic \
  --command "$HOME/.local/bin/gd-arabic --word %GDWORD% --sentence %GDSEARCH%" \
  --group Arabic \
  --member "One=0123456789abcdef0123456789abcdef" \
  --member "Lane=123456789abcdef0123456789abcdef0" \
  --member "link table=23456789abcdef0123456789abcdef01" \
  --hunspell ar_GDARABIC
```

With `--dry-run` it only prints the lines that it would add. If they look right, run it again without `--dry-run`, and
without `sudo`, because the file has to stay yours. Then go on with step 4 and leave out step 6, but look at the two
settings under Preferences → Advanced.

You can choose the names freely, because GoldenDict writes its own over them when it exits the next time. Only the name
of Lane's dictionary has to contain `Lane`, because gd-arabic finds this dictionary by its name. From GoldenDict's next
exit on, the name is the title of the dictionary. If this title has no `Lane` in it, set `lane_dictionary` (see
Settings) to the id of the dictionary. Otherwise the next `gd-arabic links` puts no `verbs with ه` into the link
table, and only an `info` line of `gd-arabic doctor` says so.

GoldenDict says nothing about a wrong id. `gd-arabic doctor` then says that this dictionary has no headword list, or
that the link table is not in the group.

The script changes nothing if GoldenDict is running, or if there already is a program or a group with the same name.
An isolated test instance with its own settings and no access to the desktop settings folder can stay open.

### Later changes

This version corrects several roots and requires version 4 of `morph.idx`. If you are upgrading from an
older index, quit GoldenDict and install the new program as in step 1. Reuse the database from step 2.
If you used local root evidence, make sure `roots.tsv` is alongside `morphology.db` first. You can
regenerate it from the same dictionaries with the script in step 2.

```sh
src="$HOME/.local/share/gd-arabic/src"
if [ -f "$src/roots.tsv" ]; then
    gd-arabic build-data --db "$src/morphology.db" --root-evidence "$src/roots.tsv"
else
    gd-arabic build-data --db "$src/morphology.db"
fi &&
gd-arabic links &&
gd-arabic doctor
```

Reopen GoldenDict after the link table is ready. You can keep your headword lists, Anki settings and cards.

When you add or remove a dictionary later, let GoldenDict write its headword lists again (step 3). Then run
`gd-arabic index && gd-arabic links` and restart GoldenDict. A running GoldenDict uses the old link table until you
restart it or press F5 ("Rescan files"). `gd-arabic doctor` tells you when any of this is due.

### Settings

The defaults fit these steps. To change one, write it into `~/.config/gd-arabic/config.toml`:

```toml
group = "Arabic"            # the GoldenDict group with the Arabic dictionaries
include_root = true         # a click shows the entries of the root as well
lane_dictionary = "Lane"    # the dictionary that files a verb under "verb + ه": a part of its name, or its id

[anki]
deck = "Arabic Mining"
model = "Arabic Sentence"   # the next seven fields are used by GoldenDict
word = "Word"               # an empty name means that the note type has no such field
sentence = "Sentence"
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

`data_dir`, `gd_config` and `gd_index_dir` name other places for the data folder, for GoldenDict's settings file and
for its index folder. Write them above the line `[anki]`, like the first three, and give them full paths, without `~`.

gd-arabic does not use the system's Arabic spelling dictionary (`hunspell-ar`), and that dictionary should stay unticked
in GoldenDict's list of morphology dictionaries: it has no dictionary form for verbs or broken plurals and no roots, and
in the Arabic group it adds wrong stems and "Spelling suggestions". The entry "Arabic (GDARABIC) Morphology" in the same
list is gd-arabic's own link table.

## Video Integration

Video integration uses [mpvacious](https://github.com/Ajatt-Tools/mpvacious), an optional add-on for the [mpv video player](https://mpv.io/).
Pause a video and send the current subtitle to GoldenDict. Click a word to see its dictionary form,
root and meaning. If you use Anki, you can also add the spoken line and a still image to your card.

Quit mpv and choose **Start → gd-arabic → Set up video** on Windows, or run
`gd-arabic setup-video`. The guided GoldenDict setup also offers this step.
Use `gd-arabic setup-video --dry-run` to preview changes.

Setup reuses existing installations. It can install mpv through WinGet or a supported Linux
package manager and download a checksum-verified copy of mpvacious from GitHub using curl and tar.
On Windows, review the folders it proposes adding to your user PATH for mpv and GoldenDict.
Restart mpv and open a new terminal after any PATH change.

Existing language profiles stay active. Open a video with Arabic text subtitles and press
**a** then **p** to cycle to **gd-arabic**. Press **c** to select a line and **t** to toggle autocopy.
Use `gd-arabic doctor --video` for checks or `gd-arabic uninstall-video` to undo setup.
The player stays installed. If you edited a managed file, rollback stops to protect your changes.

[Set up video integration](https://github.com/mandjelic/gd-arabic/wiki/Video-Integration)

## Anki

### First setup

After [setting up Arabic lookups](#set-up), install [Anki](https://apps.ankiweb.net) and
[AnkiConnect](https://ankiweb.net/shared/info/2055492159) (add-on code `2055492159`). The receiver and card
templates are built into `gd-arabic`. You need no separate router, service, Python script or second add-on.

1. Restart Anki after installing AnkiConnect. Open the profile in which you want your cards and leave Anki running.
2. Quit GoldenDict completely with **Ctrl+Q**. It saves its preferences on exit.
3. Run the following command once.

   ```sh
   gd-arabic setup-anki
   ```

4. Reopen GoldenDict and choose the **Arabic** group. Look up `ذهب الطلاب إلى المكتبة`, click `الطلاب`,
   then click **(+)** beside the dictionary entry you want. Open **Arabic Mining** in Anki to check your first card.

The command creates the **Arabic Sentence** note type and **Arabic Mining** deck if needed. It checks an existing
note type before using it and leaves your templates and cards alone. If a different note type already uses that
name, set a different `model` under `[anki]` in [settings](#settings) and run setup again. Use
`gd-arabic setup-anki --dry-run` to check what would change while Anki is open.

GoldenDict has one Anki destination for every language. Setup preserves a configured destination and tells you
when to use the [existing router instructions](#existing-multilingual-router) instead. On a fresh setup it saves
the original GoldenDict settings next to the file as `config.before-gd-arabic-anki`, then changes only the Anki
preference. Later changes use numbered backups. You can disable exports in **Edit → Preferences → Anki**.
If you want to restore the entire backup, quit GoldenDict first and account for any other preferences you
changed since setup.

### What gets saved

- The front shows the original sentence with the clicked word highlighted, for example ذهب **الطلاب** إلى المكتبة.
  For a single-word lookup it shows the word.
- The back adds the dictionary form (`طالِب`), a short gloss, the root (`طلب`) when known, the word class,
  the parts of the word and the dictionary text. The gloss stays off the GoldenDict panel. It comes from the
  morphology database, with “server” added for the plural `خوادم`. An embedded recording plays from the
  **Audio** field. The receiver skips remote audio links.
- **Audio** is for word pronunciation, including Forvo recordings supplied by an external tool.
  The optional **SentenceAudio** and **Thumbnail** appear below the sentence on the back.
  gd-arabic leaves both empty. A card from a book shows no empty media sections.
- The dictionary's **(+)** sends the preferred entries even if **Other meanings** is open. To save a particular
  passage, select it and press **Ctrl+Shift+N**. The **(+)** on the gd-arabic panel saves the reading without a
  dictionary definition.

Lane and Salmoné sometimes list the same article under a plain and a vowelled headword. The card gets one copy
of that article. Separate definitions stay together. A left-to-right mark keeps English paragraphs readable
when the dictionary puts the Arabic headword first.

### How the receiver works

On Windows and Linux, your first Arabic lookup in GoldenDict starts the receiver in the background.
It stops when you quit GoldenDict. Keep Anki open when you click **(+)**. If you already set up Anki on
Windows, you can keep your settings and skip the receiver shortcut after upgrading.

The receiver accepts Arabic cards and GoldenDict's Anki search on `127.0.0.1:8767`. It talks to
AnkiConnect on `127.0.0.1:8765` with AnkiConnect's default settings. It checks the open profile on each
export, so make sure the right profile is active. It does not queue or retry failed sends.
GoldenDict waits only 3 seconds, so when Anki is slow the receiver gives up in time without saving, and you
can click **(+)** again. If Anki was already saving the card, it can still appear, so check there first.

If automatic startup fails on Windows, open **Start → gd-arabic → Anki receiver** and leave that
window open while saving cards. Close it before rerunning setup so the port is available.

If an export fails, check that Anki is open and run `gd-arabic doctor`. It shows the reason of the last failure
and checks the local configuration. To check AnkiConnect, quit GoldenDict and run
`gd-arabic setup-anki --dry-run`. If port 8767 is taken,
choose a free port with `gd-arabic setup-anki --listen-port 8877`. If you changed AnkiConnect's own port,
set `connect_port` in `config.toml` to match it. Keep the two ports distinct. Restart GoldenDict after
changing these settings. Automatic startup on Linux requires kernel 5.3 or newer.

### Existing multilingual router

Keep your current GoldenDict Anki destination and field names. To prepare only the Anki deck and note type,
open Anki and run `gd-arabic setup-anki --collection-only`. This mode does not read or change GoldenDict's
settings. The built-in receiver stays off for external routes.

Have your router pass the original AnkiConnect JSON to `gd-arabic anki-rewrite` on stdin.
[The Python example](assets/anki/router_hook.py) shows how to integrate it. The exit status tells the router
what to do.

| Status | Action |
|---|---|
| 0 | Send the rewritten request from stdout to AnkiConnect. |
| 3 | Continue normal routing for this request. |
| 1 | Return the error from stderr to GoldenDict. |

GoldenDict exports to the seven fields in [settings](#settings). With an external router and
a custom note type, you can rename those fields or omit optional ones by setting their names to `""`.
Keep the word as the first field. The [templates](assets/anki/) and optional `create-notetype.py` script
are provided for manual integrations.

### Arabic fonts

The GoldenDict panel and both sides of the card use Noto Naskh Arabic, including Arabic in mixed-language
definitions. They fall back to Scheherazade New and then Amiri. For phones without the font, add a regular
TTF to Anki media with a leading underscore. Use the exact filename Anki returns in the `Noto Naskh Arabic`
and `GDA Arabic` font faces under **Arabic Sentence → Cards → Styling** and sync media on both devices.

## Testing

Run `cargo test --locked` for the Rust suite. On Linux it also needs `python3`. Tests with real Arabic data use `~/.local/share/gd-arabic`
by default. Set `GD_ARABIC_TEST_DATA` to a separate data folder if your installed index is from an
older version. Use `GD_ARABIC_TEST_DATA= cargo test --locked` to run with the built-in fixtures alone.
The [sandbox instructions](tests/sandbox/README.md)
cover both the fresh Anki profile and an existing multilingual router. They exercise GoldenDict's real **(+)**
button without contacting your desktop collection.

### Release packages

GitHub Actions builds Linux musl binaries on both CPU architectures, tests the Nix package on x86-64
and runs the Inno Setup installer on Windows x64. Release downloads include SHA-256 checksums. To test a package locally on Linux, run

```sh
cargo build --locked --release
bash .github/package.sh target/release/gd-arabic
bash tests/install.sh
```

The install test downloads the real database into a temporary home and repeats the install offline.
To prepare a release, push a tag matching the Cargo version (for example, `v0.2.1`).
After all jobs pass, review the draft in GitHub Releases and publish it.

## Data and licences

- gd-arabic is free software under the GNU General Public License, version 3 or later. The text is in
  [LICENSE](LICENSE).
- The morphology database (`calima-msa-r13` of the CAMeL Lab) is a separate download under the GNU General Public
  License, version 2 only. It is not part of this package.
- The files that are compiled from it, `morph.idx` and the link table, stay on your machine. They must not be
  redistributed with the program.

gd-arabic is part of **AAATT** (All Arabic All the Time), a family of tools for Arabic immersion.
The [معجم icon](assets/icon.svg) uses lettering adapted from Noto Naskh Arabic Bold by the Noto Project Authors.
The [banner](assets/header.svg) pairs it with Libertinus Serif and IBM Plex Sans.
