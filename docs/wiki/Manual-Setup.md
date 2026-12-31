Use this page to build from source or to connect GoldenDict by hand on Linux. Otherwise [guided setup](https://github.com/mandjelic/gd-arabic/wiki/Installation#guided-setup) does it for you.

A script can do the part in GoldenDict's dialogs for you (step 6 and the group of step 3). It is [described below these
steps](#the-script-for-goldendicts-settings).

## Build the program and its data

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

## Connect GoldenDict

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

7. Run `gd-arabic doctor` to check the installation. To send cards from GoldenDict, follow [Anki](https://github.com/mandjelic/gd-arabic/wiki/Anki).

## The script for GoldenDict's settings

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
[Settings](https://github.com/mandjelic/gd-arabic/wiki/Settings)) to the id of the dictionary. Otherwise the next `gd-arabic links` puts no `verbs with ه` into the link
table, and only an `info` line of `gd-arabic doctor` says so.

GoldenDict says nothing about a wrong id. `gd-arabic doctor` then says that this dictionary has no headword list, or
that the link table is not in the group.

The script changes nothing if GoldenDict is running, or if there already is a program or a group with the same name.
An isolated test instance with its own settings and no access to the desktop settings folder can stay open.

## Rebuild after an upgrade

A new version of gd-arabic can need a new `morph.idx`. `gd-arabic doctor` tells you when. Quit GoldenDict,
install the new program and reuse the database from step 2. If you used local root evidence, make sure `roots.tsv`
is alongside `morphology.db` first. You can regenerate it from the same dictionaries with the script in step 2.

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

## Add or remove a dictionary

When you add or remove a dictionary later, let GoldenDict write its headword lists again (step 3). Then run
`gd-arabic index && gd-arabic links` and restart GoldenDict. A running GoldenDict uses the old link table until you
restart it or press F5 ("Rescan files"). `gd-arabic doctor` tells you when any of this is due.
