Start with [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng) and your own Arabic dictionaries. Anki is optional.
The [README](https://github.com/mandjelic/gd-arabic#install) lists the download for each system. This page has the details.

## What the installers do

The installers download and verify the [Arabic database](https://github.com/mandjelic/gd-arabic#data-and-licences) and build the offline index.
They leave your GoldenDict and Anki settings alone. Quit GoldenDict before upgrading. On Windows,
close any manually opened Anki receiver window too. Existing databases and local `src/roots.tsv` files are reused.

## Linux

Use `uname -m` to identify your CPU. The archive holds a compiled program, so you need no Rust toolchain. You need Bash,
curl, unzip and coreutils. The installer writes to `~/.local/bin`. If it prints a PATH command, run it
in the same terminal.

## Windows

Run `gd-arabic-windows-x86_64-setup.exe`, then follow the [Windows instructions](https://github.com/mandjelic/gd-arabic/blob/main/packaging/Windows.txt).
They also cover setting up GoldenDict by hand on Windows.

## Nix

With flakes enabled on x86-64 or ARM64 Linux, run

```sh
nix profile install github:mandjelic/gd-arabic
gd-arabic-setup
```

Use `nix profile install .` to install from a local checkout instead. The setup command builds the
database in your user data folder. Continue with [guided setup](#guided-setup).

## Standalone binaries

For an existing setup, download the file for your CPU without
`.tar.gz` or `-setup.exe`. Rename it to `gd-arabic` (Windows: `gd-arabic.exe`) and on Linux run
`chmod +x gd-arabic`. These files contain only the program. For source builds or manual data setup,
see [manual set-up](https://github.com/mandjelic/gd-arabic/wiki/Manual-Setup).

## Guided setup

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

### If you use other languages

Setup leaves other groups, programs and Anki routes in place.
Changing how GoldenDict treats punctuation and diacritics affects every language. Setup asks first.
Without that change, some root links may be missing and `doctor` can flag punctuation.
Use `--search-preferences` to opt in explicitly. Use `--anki` for a fresh Anki setup or follow
[existing router instructions](https://github.com/mandjelic/gd-arabic/wiki/Anki#existing-multilingual-router) for a custom destination.
If you already use other morphology dictionaries, keep their folder and follow [step 5](https://github.com/mandjelic/gd-arabic/wiki/Manual-Setup#connect-goldendict)
to link the two Arabic files before running setup. On Windows see [manual setup](https://github.com/mandjelic/gd-arabic/blob/main/packaging/Windows.txt).

## Undo setup

Preview with `gd-arabic uninstall --dry-run`, then run `gd-arabic uninstall` with GoldenDict closed.
The private backup beside the configuration file (`config.before-gd-arabic-setup.json`) contains settings
that may include credentials. Keep it private. Undo preserves unrelated changes and stops if the settings
it needs to restore have been edited. It keeps your executable, data, dictionaries, Anki deck and cards.

## Upgrade

Quit GoldenDict, install the new version the same way as before and run

```sh
gd-arabic links && gd-arabic doctor
```

If `doctor` says that an index is out of date, [rebuild it](https://github.com/mandjelic/gd-arabic/wiki/Manual-Setup#rebuild-after-an-upgrade).
