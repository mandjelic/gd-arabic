`gd-arabic --help` lists the options. [Guided setup](https://github.com/mandjelic/gd-arabic/wiki/Installation#guided-setup) runs `index`, `links` and `doctor` for you.
The package installers run `build-data`.

| Command | What it does |
|---|---|
| `gd-arabic setup [--dry-run]` | [Connect GoldenDict](https://github.com/mandjelic/gd-arabic/wiki/Installation#guided-setup), build indexes and check the result. |
| `gd-arabic uninstall [--dry-run]` | Undo the GoldenDict changes made by setup. |
| `gd-arabic --word W --sentence S` | The lookup. GoldenDict runs it and shows the HTML that it prints. |
| `gd-arabic build-data --db FILE [--root-evidence TSV]` | Compiles the morphology database and optional local dictionary evidence into `morph.idx`. |
| `gd-arabic index` | Builds `headwords.idx` from the headword lists that GoldenDict wrote. |
| `gd-arabic links` | Writes the link table, `ar_GDARABIC.aff` and `ar_GDARABIC.dic`, from the two indexes. |
| `gd-arabic doctor` | Checks the whole set-up and says what is missing or out of date. It only reads. With `--video` it also asks mpv for its version. |
| `gd-arabic analyze TEXT…` | Shows for each word of a text which dictionary forms it can belong to, the most probable one first. |
| `gd-arabic lex WORD…` | Shows what `morph.idx` holds for a dictionary form: word class, root and meaning. |
| `gd-arabic dict-id FILE…` | Prints the id that GoldenDict gives the dictionary with this main file. |
| `gd-arabic setup-video [--dry-run]` | [Connect mpv and mpvacious](https://github.com/mandjelic/gd-arabic/wiki/Video-Integration) for subtitle lookups. |
| `gd-arabic uninstall-video [--dry-run]` | Undo video changes and keep the player. |
| `gd-arabic setup-anki` | Sets up the Arabic deck, note type and built-in receiver. See [Anki](https://github.com/mandjelic/gd-arabic/wiki/Anki). |
| `gd-arabic anki-rewrite` | Reads an AnkiConnect `addNote` request on stdin, writes the request for the Arabic card to stdout. |

## How to read the output

### lex

`lex` prints one line for each entry, and it does not matter whether you type vowel marks. The database hides every و,
every ي and every hamza of a root. Without extra evidence, `قال` can show `ق#ل|WYH`. The `#` is the hidden letter.
gd-arabic first tries و (W), then ي (Y), then a hamza (H). With dictionary support for `قول` you see `ق#ل|W`.
A root with two hidden letters is followed by pairs of these letters
with a score, the most likely pair first.

### analyze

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

### index

`index` prints one line for each dictionary in your Arabic group: how many headwords it has, and what they are. Words
go into `headwords.idx`, and so do root notations. These are roots written with spaces, with a bar or with a number,
such as `ك ت ب`, `أتو|أتا` and `أبت3`. The rest is only counted: phrases, because gd-arabic links single words;
`other`, which is written like a root but is too short or too long for one; and headwords that have no Arabic letter or
more than 100 characters.

`no headword list` behind a name means that GoldenDict has not written the list of this dictionary yet ([step 3](https://github.com/mandjelic/gd-arabic/wiki/Manual-Setup#connect-goldendict)),
or that it never writes one, as for Forvo and text-to-speech voices. Programs, web sites, morphology dictionaries and
dictionaries that are switched off are not listed at all.

With `--from-lists DIR` the headwords come from text files instead. Every file `*.txt` in the folder counts as a
dictionary, with one headword on each line.

### links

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

### doctor

`doctor` prints a line for each check. `ok` is good. `FAIL` means that something is missing, wrong or out of date, and
the line says what to do about it. `warn` means that something could be better, or that the command cannot know
whether it is right. For example, there is a `warn` for each dictionary without a headword list, and a text-to-speech
voice never has one. If there is a `FAIL`, the command ends with status 1.

The lines with `info` are no checks. They show the data folder, how much is in the indexes and in the link table, where
GoldenDict sends its Anki cards and how it names their fields, the settings for the Arabic cards, and which dictionary
`lane_dictionary` means.

### dict-id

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
