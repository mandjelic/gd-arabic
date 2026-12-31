# SPDX-License-Identifier: GPL-3.0-or-later
"""Hand a request that may be an Arabic note to gd-arabic (gd-arabic anki-rewrite)."""
import os
import re
import subprocess

GD_ARABIC = os.path.expanduser("~/.local/bin/gd-arabic")
# The UTF-8 bytes of an Arabic character (U+0600 to U+06FF, or a presentation form U+FB50 to U+FDFF and
# U+FE70 to U+FEFC), or such a character as a JSON escape. Only a first sieve: gd-arabic itself decides
# whether the note is Arabic. Letters of the Arabic supplements (U+0750 to U+077F, U+0870 to U+08FF,
# U+10EC0 to U+10EFF) are not matched: a request whose only Arabic characters are of these blocks is
# handled as before. No Arabic word is written with these letters alone.
MAYBE_ARABIC = re.compile(
    rb"[\xd8-\xdb]|\xef(?:\xad[\x90-\xbf]|[\xae-\xb7\xba]|\xb9[\xb0-\xbf]|\xbb[\x80-\xbc])"
    rb"|\\u(?:06|[fF][b-dB-D]|[fF][eE][7-9a-fA-F])"
)


def arabic(body):
    """Let gd-arabic rewrite a request that may be an Arabic note.

    Returns None if the request is not for gd-arabic (it is then handled as before), the rewritten
    request as bytes, or an error message as str.
    """
    if not MAYBE_ARABIC.search(body):
        return None
    try:
        done = subprocess.run([GD_ARABIC, "anki-rewrite"], input=body, capture_output=True, timeout=2.5)
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"gd-arabic: {error}"
    if done.returncode == 3:
        return None
    if done.returncode != 0 or not done.stdout.strip():
        return "gd-arabic: " + (done.stderr.decode(errors="replace").strip() or f"exit status {done.returncode}")
    return done.stdout
