Save the sentence you are reading with the clicked word highlighted. Anki is optional.

## First setup

After [setting up Arabic lookups](https://github.com/mandjelic/gd-arabic/wiki/Installation), install [Anki](https://apps.ankiweb.net) and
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
name, set a different `model` under `[anki]` in [settings](https://github.com/mandjelic/gd-arabic/wiki/Settings) and run setup again. Use
`gd-arabic setup-anki --dry-run` to check what would change while Anki is open.

GoldenDict has one Anki destination for every language. Setup preserves a configured destination and tells you
when to use the [existing router instructions](#existing-multilingual-router) instead. On a fresh setup it saves
the original GoldenDict settings next to the file as `config.before-gd-arabic-anki`, then changes only the Anki
preference. Later changes use numbered backups. You can disable exports in **Edit → Preferences → Anki**.
If you want to restore the entire backup, quit GoldenDict first and account for any other preferences you
changed since setup.

## What gets saved

- The front shows the original sentence with the clicked word highlighted, for example ذهب **الطلاب** إلى المكتبة.
  Mixed-language sentences keep their surrounding text. A single-word lookup leaves `Sentence` empty
  and shows `Word` instead. If you use an existing template, include a fallback such as
  `{{^Sentence}}{{Word}}{{/Sentence}}` on the front.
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

## How the receiver works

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

## Existing multilingual router

Keep your current GoldenDict Anki destination and field names. To prepare only the Anki deck and note type,
open Anki and run `gd-arabic setup-anki --collection-only`. This mode does not read or change GoldenDict's
settings. The built-in receiver stays off for external routes.

Have your router pass the original AnkiConnect JSON to `gd-arabic anki-rewrite` on stdin.
[The Python example](https://github.com/mandjelic/gd-arabic/blob/main/assets/anki/router_hook.py) shows how to integrate it. The exit status tells the router
what to do.

| Status | Action |
|---|---|
| 0 | Send the rewritten request from stdout to AnkiConnect. |
| 3 | Continue normal routing for this request. |
| 1 | Return the error from stderr to GoldenDict. |

GoldenDict exports to the seven fields in [settings](https://github.com/mandjelic/gd-arabic/wiki/Settings). With an external router and
a custom note type, you can rename those fields or omit optional ones by setting their names to `""`.
Keep the word as the first field and give each enabled field a distinct name. The [templates](https://github.com/mandjelic/gd-arabic/tree/main/assets/anki/) and optional `create-notetype.py` script
are provided for manual integrations.

## Arabic fonts

The GoldenDict panel and both sides of the card use Noto Naskh Arabic, including Arabic in mixed-language
definitions. They fall back to Scheherazade New and then Amiri. For phones without the font, add a regular
TTF to Anki media with a leading underscore. Use the exact filename Anki returns in the `Noto Naskh Arabic`
and `GDA Arabic` font faces under **Arabic Sentence → Cards → Styling** and sync media on both devices.
