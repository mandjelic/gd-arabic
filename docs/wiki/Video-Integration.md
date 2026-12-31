**From an Arabic subtitle to an Anki card** · 56 seconds

https://github.com/user-attachments/assets/8a10f536-b1a7-446c-8005-671c421ebe84

This demo uses [mpvacious](https://github.com/Ajatt-Tools/mpvacious) to send subtitles from [mpv](https://mpv.io/) to [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng).
Thanks to the **mpvacious** and **GoldenDict-ng** contributors for the tools that make this workflow possible.
The Arabic lesson is from [أتقن العربية](https://www.youtube.com/watch?v=hZw_e2hPyJw).

![مشهد · ذهب الطلاب إلى المكتبة](https://raw.githubusercontent.com/wiki/mandjelic/gd-arabic/images/subtitles.png)

<p align="center"><a href="https://github.com/mandjelic/gd-arabic/wiki">All guides</a> · <a href="#before-you-start">Setup</a> · <a href="#the-video-profile">Video profile</a> · <a href="#try-your-first-lookup">First lookup</a> · <a href="#troubleshooting">Troubleshooting</a></p>

Suppose you’re watching a video and the subtitles say **ذهب الطلاب إلى المكتبة**.
Pause the video, press <kbd>a</kbd> to open the menu, then <kbd>c</kbd> to select the line.
If autocopy is off, press <kbd>t</kbd> to send the subtitle to GoldenDict.
Click **الطلاب** to see its dictionary form **طالِب** and read the definition.

Choose a video with Arabic text subtitles,
such as an Arabic `.srt` file. Text printed directly on the video won’t work.

You can stop at the lookup. If you use Anki, save the sentence and definition with <kbd>(+)</kbd> in GoldenDict.
Then press <kbd>m</kbd> in the mpvacious menu to add the speaker’s voice and a still image to the same card.

## Before you start

1. [Set up gd-arabic](https://github.com/mandjelic/gd-arabic/wiki/Installation) and select the **Arabic** group in GoldenDict.
   Run `goldendict "ذهب الطلاب إلى المكتبة"` in a terminal. Check that you can click **الطلاب** to look up **طالِب**.
2. Quit mpv. Run `gd-arabic setup-video` or choose **Start → gd-arabic → Set up video** on Windows.
   Review the proposed changes, then open a video with Arabic **text subtitles** in mpv.
   Press <kbd>a</kbd> to check that the add-on’s menu opens.
3. For cards, [set up Anki](https://github.com/mandjelic/gd-arabic/wiki/Anki#first-setup) and leave it open.
   For lookups alone, skip to [your first lookup](#try-your-first-lookup).

### Guided setup

Preview with `gd-arabic setup-video --dry-run`. The guided setup targets mpv 0.41 or later.
On Windows it can install mpv through WinGet and add missing mpv and GoldenDict folders
to the current user's PATH. For portable copies, specify `--mpv "D:\Tools\mpv\mpv.exe"`
and `--goldendict "D:\Tools\GoldenDict\GoldenDict.exe"`. Reopen your terminal afterward.
Use `--mpv-config-dir DIR` for a custom config directory.

Setup reuses existing installations. On Linux it can install mpv through a supported package manager.
It downloads a checksum-verified copy of mpvacious from GitHub using curl and tar.

A fresh setup starts with Arabic. Existing users can press **a** then **p** to cycle profiles
or run `gd-arabic setup-video --activate` to start with Arabic. Setup keeps existing
`subs2srs.conf` and `gd-arabic.conf` files. New Arabic profiles use your configured Anki
deck, note type, sentence field and AnkiConnect port.

For unattended setup, `gd-arabic setup --yes` skips video unless you add `--video`.
`gd-arabic setup-video --yes` accepts the plugin download and user PATH changes.
Add `--install-mpv` to allow a missing player to be installed. The package manager
may still ask for confirmation or administrator access.

Run `gd-arabic doctor --video` to check the installation. It starts mpv for a moment to ask for its
version and encoders, which plain `gd-arabic doctor` never does. To undo video changes separately
from GoldenDict, preview `gd-arabic uninstall-video --dry-run` and then run
`gd-arabic uninstall-video`. This leaves mpv installed and stops if managed files changed.

## Check the note type

In Anki, open **Tools → Manage Note Types → Arabic Sentence → Fields**.

| Field | What appears on the back |
| --- | --- |
| `Audio` | The word pronunciation, such as a Forvo recording, next to the word |
| `SentenceAudio` | The spoken line from the video, below the sentence |
| `Thumbnail` | A still frame from the video |

Empty fields stay hidden. The front still shows the sentence with the word highlighted.

If either video field is missing or your template doesn’t show it, see [Upgrading an older note type](#upgrading-an-older-note-type).

## The video profile

Skip this manual alternative if guided setup succeeded.
[Install mpv](https://mpv.io/installation/) and [mpvacious](https://github.com/Ajatt-Tools/mpvacious#installation).

On Linux, create `~/.config/mpv/script-opts/gd-arabic.conf` with the following contents.
Keep your existing `subs2srs.conf` as the base profile.

```ini
# Optional mpvacious profile for gd-arabic's standard Arabic Sentence notes.
# Press a to open the menu. Use c to select the line and t to toggle autocopy.
autoclip=no
autoclip_method=goldendict
nuke_spaces=no
clipboard_trim_enabled=no
custom_subtitle_filter_mode=none
secondary_sub_auto_load=no

# In the menu, m adds media to the newest note and b updates selected notes.
reload_config_before_card_creation=yes
enable_new_note_timer=no
deck_name=Arabic Mining
model_name=Arabic Sentence
sentence_field=Sentence
audio_field=SentenceAudio
append_media=yes
image_field=Thumbnail
snapshot_format=webp
snapshot_quality=75
snapshot_width=400
snapshot_height=-2
screenshot=no
animated_snapshot_enabled=no
image_template=<img src="%s" alt="Video frame">
secondary_field=
miscinfo_enable=no
miscinfo_field=
use_forvo=no
note_tag=
```

If you renamed the deck or note type, change `deck_name` or `model_name` to match.
[mpvacious](https://github.com/Ajatt-Tools/mpvacious) talks directly to AnkiConnect, normally on port 8765. If you changed that port,
set `ankiconnect_url` in the profile to the AnkiConnect address. Port 8767 is for GoldenDict.

In the same folder, create `subs2srs_profiles.conf` with these two lines.

```ini
profiles=subs2srs,gd-arabic
active=gd-arabic
```

If the file already exists, add `,gd-arabic` to the existing list and change only the active profile.
Restart mpv. Press <kbd>a</kbd> to check the active profile. To switch back, set `active=subs2srs` and restart mpv.

## Try your first lookup

1. Select Arabic as the primary subtitle track. Pause on a line you want to learn.
2. Press <kbd>a</kbd> to open the menu, then <kbd>c</kbd> to select the current subtitle and its timing.
3. If autocopy is off, press <kbd>t</kbd>. GoldenDict opens the line. Leave autocopy on for subsequent subtitles or press <kbd>t</kbd> again to turn it off.
4. Click a word in GoldenDict to look it up.

**For more detailed usage of mpvacious, refer to the full [key bindings documentation](https://github.com/Ajatt-Tools/mpvacious#key-bindings) on the mpvacious repository**
## Save the sentence to Anki (optional)

Keep the video paused on the same line.

1. Click <kbd>(+)</kbd> beside the definition you want in GoldenDict. Wait for the note to save.
2. Return to mpv. If the menu has closed, press <kbd>a</kbd> to reopen it.
3. Press <kbd>m</kbd>. [mpvacious](https://github.com/Ajatt-Tools/mpvacious) adds the clip and frame to the newest note **across all decks**.
   If another note might be newer, select the intended note in Anki's browser and use <kbd>b</kbd> in the mpvacious menu instead.
4. Preview the card in Anki. Check that the clip matches the highlighted sentence and the word pronunciation still plays separately.

## Troubleshooting

- **GoldenDict receives nothing.** Check that `goldendict` runs from your terminal. Hardcoded captions and image subtitles have no text for the add-on to send.
- **The sentence does not match.** Cancel the update, return to the original subtitle and select the correct note in Anki before pressing <kbd>b</kbd> in the mpvacious menu.
- **Media is saved but invisible.** Check the note's fields in Anki. If they contain the clip and image, check the conditional blocks in the back template.
- **You only want audio.** Clear the value after `image_field=` in the Arabic profile and restart mpv.

## Upgrading an older note type

Older builds of gd-arabic expect exactly seven fields. Check that your build supports the two extra fields
before changing a working note type. In a source checkout, look for `SentenceAudio` and `Thumbnail` in
`src/anki/collection.rs`. If your build only supports seven fields, you can still use subtitle lookups.

1. Sync your devices first. Adding fields can trigger a full Anki sync.
2. In **Fields**, keep `Audio` and append `SentenceAudio`, then `Thumbnail`. Leave the original fields in order.
3. In **Cards → Back Template**, insert these lines immediately above `<hr id="answer">`.

```html
{{#SentenceAudio}}<div class="sentence-audio">{{SentenceAudio}}</div>{{/SentenceAudio}}
{{#Thumbnail}}<div class="thumbnail">{{Thumbnail}}</div>{{/Thumbnail}}
```

4. Append these rules under **Styling** and save.

```css
.sentence-audio { margin-bottom: 8px; }
.thumbnail img { display: block; margin: 8px auto; max-width: min(100%, 400px); height: auto; }
```
