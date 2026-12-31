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
  <a href="#try-it">Try it</a> ·
  <a href="#anki">Anki</a> ·
  <a href="#video">Video</a> ·
  <a href="#guides">Guides</a> ·
  <a href="#data-and-licences">Data and licences</a>
</p>

<p align="center">
  <picture>
    <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="assets/readme/workflow-dark-small.png">
    <source media="(max-width: 600px)" srcset="assets/readme/workflow-light-small.png">
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/workflow-dark.png">
    <img src="assets/readme/workflow-light.png" width="100%" alt="The sentence ذهب الطلاب إلى المكتبة, “The students went to the library”, with الطلاب marked. GoldenDict shows its dictionary form طالِب and its root طلب. The Anki card shows the sentence, then طالِب, student, the root طلب and noun.">
  </picture>
</p>

gd-arabic works offline with your own Arabic dictionaries. Anki is optional.

## Install

Start with [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng) and at least one Arabic dictionary, then
download gd-arabic from [GitHub Releases](https://github.com/mandjelic/gd-arabic/releases).

| System | Download | What to do |
|---|---|---|
| Windows 10 (1809+) or 11, x64 | `gd-arabic-windows-x86_64-setup.exe` | Run the installer. |
| Linux, most PCs | `gd-arabic-linux-x86_64.tar.gz` | Extract it and run `bash install.sh` in the extracted folder. |
| Linux, ARM64 | `gd-arabic-linux-aarch64.tar.gz` | Extract it and run `bash install.sh` in the extracted folder. |
| Nix on Linux | No download | Run `nix profile install github:mandjelic/gd-arabic`, then `gd-arabic-setup`. |

Then connect GoldenDict:

1. Add your dictionaries in GoldenDict. Wait for the headword cache to finish, then quit GoldenDict completely,
   including the tray icon.
2. Run `gd-arabic setup`, or choose **Start → gd-arabic → Connect GoldenDict** on Windows. Choose your dictionaries
   and confirm the preview.

Setup keeps your other groups and programs, and asks before it changes a search setting that affects every language.
To see the changes first, run `gd-arabic setup --dry-run`. To undo them, quit GoldenDict and run `gd-arabic uninstall`.

[Installation](https://github.com/mandjelic/gd-arabic/wiki/Installation) covers upgrades, other languages and
standalone binaries. To build from source or connect GoldenDict by hand, see
[Manual set-up](https://github.com/mandjelic/gd-arabic/wiki/Manual-Setup).

## Try it

1. Open GoldenDict, choose the **Arabic** group and paste ذهب الطلاب إلى المكتبة into the search box. Each word your
   dictionaries recognise becomes a link.
2. Click **الطلاب**. The panel shows its dictionary form **طالِب** and its root **طلب**. The definitions appear below,
   and the sentence stays in view.
3. If you use Anki, click **(+)** beside the definition you want.

A word that none of your dictionaries has stays plain text.
[How lookups work](https://github.com/mandjelic/gd-arabic/wiki/How-Lookups-Work) explains spelling, vowel marks and
words with several meanings.

If something looks wrong, run `gd-arabic doctor`. It changes nothing and says what is missing or out of date.
After you add or remove a dictionary, let GoldenDict finish its headword cache, run
`gd-arabic index && gd-arabic links` and restart GoldenDict.

## Anki

1. Install [Anki](https://apps.ankiweb.net) and [AnkiConnect](https://ankiweb.net/shared/info/2055492159) (add-on code
   `2055492159`). Restart Anki and leave it open.
2. Quit GoldenDict with **Ctrl+Q** and run `gd-arabic setup-anki`.
3. Reopen GoldenDict, look up a sentence and click **(+)**. Your card is in the **Arabic Mining** deck.

Setup leaves your existing cards and note types alone. If GoldenDict already sends cards somewhere else, it keeps that
destination. The [Anki guide](https://github.com/mandjelic/gd-arabic/wiki/Anki) covers this case, what each card holds,
fonts and failed exports.

## Video

**From an Arabic subtitle to an Anki card** · 56 seconds

https://github.com/user-attachments/assets/8a10f536-b1a7-446c-8005-671c421ebe84

Pause a video in [mpv](https://mpv.io/) and send its subtitle to GoldenDict with
[mpvacious](https://github.com/Ajatt-Tools/mpvacious). You can add the spoken line and a still image to your card.
The video needs Arabic text subtitles.

Quit mpv and run `gd-arabic setup-video`, or choose **Start → gd-arabic → Set up video** on Windows. Then follow
[Video integration](https://github.com/mandjelic/gd-arabic/wiki/Video-Integration).

The lesson in the demo is from [أتقن العربية](https://www.youtube.com/watch?v=hZw_e2hPyJw).

## Guides

| Guide | What you can do |
|---|---|
| [Installation](https://github.com/mandjelic/gd-arabic/wiki/Installation) | Upgrade, undo setup or keep other languages working |
| [Manual set-up](https://github.com/mandjelic/gd-arabic/wiki/Manual-Setup) | Build from source and connect GoldenDict by hand |
| [How lookups work](https://github.com/mandjelic/gd-arabic/wiki/How-Lookups-Work) | See how spelling, vowel marks and several meanings are handled |
| [Anki](https://github.com/mandjelic/gd-arabic/wiki/Anki) | Set up cards, use your own router or fix a failed export |
| [Video integration](https://github.com/mandjelic/gd-arabic/wiki/Video-Integration) | Look up subtitles and add audio and images to cards |
| [Commands](https://github.com/mandjelic/gd-arabic/wiki/Commands) | Look up every command and read its output |
| [Settings](https://github.com/mandjelic/gd-arabic/wiki/Settings) | Change the group, deck, note type or folders |
| [Testing and releases](https://github.com/mandjelic/gd-arabic/wiki/Testing-and-Releases) | Run the tests and build a package |

To change the code, start with [CONTRIBUTING.md](CONTRIBUTING.md). Report vulnerabilities [privately](SECURITY.md).

## Data and licences

- gd-arabic is free software under the GNU General Public License, version 3 or later. The text is in
  [LICENSE](LICENSE).
- The morphology database is a separate download under the GNU General Public License, version 2 only. It is
  [`calima-msa-r13` 0.4.0](https://github.com/CAMeL-Lab/camel-tools-data/releases/download/2022.03.21/morphology_db_calima-msa-r13-0.4.0.zip)
  of the CAMeL Lab and is not part of this package.
- The files that are compiled from it, `morph.idx` and the link table, stay on your machine. They must not be
  redistributed with the program.

gd-arabic is part of **AAATT** (All Arabic All the Time), a family of tools for Arabic immersion.
The [معجم icon](assets/icon.svg) uses lettering adapted from Noto Naskh Arabic Bold by the Noto Project Authors.
The [banner](assets/header.svg) and the pictures above also use Libertinus Serif and IBM Plex Sans.
