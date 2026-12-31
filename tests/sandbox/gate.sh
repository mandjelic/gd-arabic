#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Rehearse gd-arabic in a GoldenDict that can't reach the one of the user. README.md in this folder says what it needs.
# usage: gate.sh [--fresh-anki ANKICONNECT_DIR] [FOLDER]     FOLDER is emptied first. It has to be below ~/.cache/gd-arabic-dev/sandbox/
set -euo pipefail

harness=$(dirname "$(readlink -f "$0")")
repository=$(dirname "$(dirname "$harness")")
work=$(realpath -m "$HOME/.cache/gd-arabic-dev")

stop() {
  echo "gate.sh: $*" >&2
  exit 1
}

addon=
if [ "${1:-}" = --fresh-anki ]; then
  [ $# -ge 2 ] && [ -f "$2/__init__.py" ] || stop "give the directory of the AnkiConnect add-on"
  [ -x /usr/bin/anki ] || stop "there is no /usr/bin/anki"
  addon=$2
  shift 2
fi
[ $# -le 1 ] || stop "give one folder at most"
folder=$(realpath -m -- "${1-$work/sandbox/sb}") || stop "this is no folder: '$1'"
# The real path is compared: a path as it was typed could lead out again with a `..` or a link.
case $folder in
  "$work"/sandbox/?*) ;;
  *) stop "$folder is not below $work/sandbox/, so it is not emptied" ;;
esac

required=(bwrap goldendict python3)
[ -n "$addon" ] || required+=(hyperfine)
for name in "${required[@]}"; do
  [ -x "/usr/bin/$name" ] || stop "there is no /usr/bin/$name"
done
program=$repository/target/release/gd-arabic
morph=${XDG_DATA_HOME:-$HOME/.local/share}/gd-arabic/morph.idx
[ -x "$program" ] || stop "there is no $program: run cargo build --release"
[ -e "$morph" ] || stop "there is no $morph: make it with gd-arabic build-data"

# A rehearsal that was cut off in the test of a write that fails leaves a folder without the right to write.
[ ! -e "$folder" ] || chmod -R u+rwX -- "$folder"
rm -rf -- "$folder"
mkdir -p "$folder"/{home/.local/bin,xdg/data/gd-arabic,dicts,mdx,logs}
cp "$program" "$folder/home/.local/bin/"
cp "$morph" "$folder/xdg/data/gd-arabic/"
mkdir "$folder/assets"
cp -r "$repository/assets"/{goldendict,install} "$folder/assets/"
if [ -n "$addon" ]; then
  # Code only. No add-on preferences, profile, network access or external router.
  dest=$folder/Anki2/addons21/2055492159
  mkdir -p "$dest"
  cp "$addon"/{__init__.py,edit.py,util.py,web.py} "$dest/"
  echo '{"apiKey":null,"apiLogPath":null,"webBindAddress":"127.0.0.1","webBindPort":8765,"webCorsOriginList":["http://localhost"],"ignoreOriginList":[]}' > "$dest/config.json"
else
  cp -r "$repository/assets/anki" "$folder/assets/"
fi

# An MDX file needs a program that writes the format. It gets a Python environment of its own, and pip keeps no copy of
# it in ~/.cache/pip.
make_mdx() {
  local environment=$work/mdict-venv
  [ -x "$environment/bin/mdict" ] \
    || { python3 -m venv "$environment" && "$environment/bin/pip" install --no-cache-dir mdict-utils==1.3.14; } \
    || return
  python3 -I -B "$harness/gate_dicts.py" --mdx-source "$folder/mdx" \
    && cd "$folder/mdx" \
    && "$environment/bin/mdict" --title title.txt --description description.txt -a GATE-W3.txt GATE-W3.mdx \
    && mv GATE-W3.mdx "$folder/dicts/"
}
if ! (make_mdx) > "$folder/logs/mdx.txt" 2>&1; then
  [ -z "$addon" ] || stop "the fresh Anki test needs the sample MDX. See $folder/logs/mdx.txt"
  echo "GATE-W3.mdx could not be made: see $folder/logs/mdx.txt" >&2
fi

# It runs in the background, because bash would only react to a signal after a command in the foreground has ended.
SANDBOX_DIR=$folder "$harness/gd-sandbox.sh" /tmp/harness/gate_session.sh &
sandbox=$! status=0
trap '{ kill -KILL "$sandbox"; wait "$sandbox"; } 2> /dev/null || true' INT TERM HUP
wait "$sandbox" || status=$?
# Everything in the sandbox ends together with it, but some of it a moment later.
processes=$(cat "$folder/logs/processes.txt" 2> /dev/null || true)
while grep -qxF "$processes" <(readlink /proc/[0-9]*/ns/pid); do sleep 0.1; done
echo "What was seen is in $folder/logs"
exit "$status"
