#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The rehearsal itself: index some dictionaries, install gd-arabic as README.md of the repository says it, and use it.
# gate.sh starts this in the sandbox.
set -euo pipefail
shopt -s nullglob

case $(readlink -f "$0") in
  /tmp/harness/*) ;;
  *) echo "gate_session.sh must run inside the sandbox: start gate.sh" >&2; exit 2 ;;
esac

harness=/tmp/harness
logs=/tmp/sb/logs
dictionaries=/tmp/sb/dicts
morphology=/tmp/sb/hunspell
# New users without another morphology dictionary can select this folder directly.
[ ! -d /tmp/sb/Anki2 ] || morphology=$XDG_DATA_HOME/gd-arabic/hunspell
config=$XDG_CONFIG_HOME/goldendict/config
index=$XDG_CACHE_HOME/goldendict/index
program=/tmp/sb/home/.local/bin/gd-arabic
installer=/tmp/sb/assets/install/add-to-goldendict.py

stop() {
  echo "The rehearsal stops: $*" >&2
  exit 1
}

# start_goldendict NUMBER PLATFORM. The log of each start has its number.
start_goldendict() {
  log=$logs/goldendict-$1.log
  QT_LOGGING_TO_CONSOLE=1 QT_QPA_PLATFORM=$2 goldendict > "$log" 2>&1 &
  goldendict=$!
  for _ in {1..300}; do
    # It is there when the DevTools of its page answer.
    (exec 3<> /dev/tcp/127.0.0.1/19222) 2> /dev/null && return
    if ! kill -0 "$goldendict" 2> /dev/null; then
      tail -n 5 "$log" >&2
      stop "GoldenDict ended right after its start on the platform $2; its last lines are above"
    fi
    sleep 0.2
  done
  stop "GoldenDict has shown no page within a minute: see ${log##*/}"
}

# GoldenDict writes its settings when it exits, and the next step reads them. So it has to end by itself.
stop_goldendict() {
  kill "$goldendict" 2> /dev/null || stop "GoldenDict has ended too early: see the end of ${log##*/}"
  for _ in {1..200}; do
    kill -0 "$goldendict" 2> /dev/null || return 0
    sleep 0.1
  done
  kill -9 "$goldendict"
  stop "GoldenDict did not end within 20 seconds, so its settings may not be written"
}

id_of() {
  "$program" dict-id "$1" | cut -f 1
}

# The name of the sandbox's process namespace: gate.sh looks with it whether anything is left.
readlink /proc/self/ns/pid > "$logs/processes.txt"

python3 -B "$harness/gate_preflight.py" > "$logs/preflight.txt" 2>&1 \
  || { cat "$logs/preflight.txt" >&2; stop "the sandbox does not hold, so GoldenDict was not started"; }

echo "GoldenDict indexes the dictionaries of the rehearsal."
python3 -B "$harness/gate_dicts.py" "$dictionaries" > "$logs/dictionaries.txt"
while IFS=$'\t' read -r name file; do
  printf '%s\t%s\n' "$name" "$(id_of "$file")"
done < "$logs/dictionaries.txt" > "$logs/ids.txt"
number=$(wc -l < "$logs/ids.txt")
mkdir "$morphology"
japanese=("$(grep '^GATE-JA' "$logs/ids.txt" | cut -f 2)")
if [ ! -d /tmp/sb/Anki2 ] && [ -e /usr/share/hunspell/ja_JP.aff ] && [ -e /usr/share/hunspell/ja_JP.dic ]; then
  ln -s /usr/share/hunspell/ja_JP.{aff,dic} "$morphology"
  japanese+=("$(id_of "$morphology/ja_JP.aff")")
  printf 'Japanese morphology\t%s\n' "${japanese[1]}" >> "$logs/ids.txt"
fi
mkdir "$XDG_CONFIG_HOME/goldendict"
[ ! -d /tmp/sb/Anki2 ] || japanese+=(--fresh-anki)
python3 -B "$harness/gate_config.py" "$dictionaries" "$morphology" "${japanese[@]}" > "$config"

start_goldendict 1 offscreen
for _ in {1..600}; do
  lists=("$index"/*_HW_x)
  [ "${#lists[@]}" -lt "$number" ] && kill -0 "$goldendict" 2> /dev/null || break
  sleep 0.2
done
stop_goldendict
[ "${#lists[@]}" = "$number" ] || stop "GoldenDict wrote ${#lists[@]} headword lists for $number dictionaries"

echo "The script that changes GoldenDict's settings is tested with copies of them."
python3 -B "$harness/gate_cfgtest.py" "$installer" "$config" /tmp/sb/cfgtest > "$logs/cfgtest.txt" 2>&1 \
  || { grep -v '^ok' "$logs/cfgtest.txt" | cut -c 1-200 >&2; stop "a test has failed: see cfgtest.txt"; }

echo "gd-arabic is installed."
members=()
selection=()
while IFS=$'\t' read -r name id; do
  [ "$name" != "Japanese morphology" ] || continue
  [ -e "$index/${id}_HW_x" ] || stop "dict-id gives $name the id $id, but GoldenDict has no headword list with this id"
  case $name in
    GATE-JA | GATE-ID*) ;;
    *) members+=(--member "gd-arabic: $name=$id"); selection+=(--dictionary "$id") ;;
  esac
done < "$logs/ids.txt"
table=$(id_of "$morphology/ar_GDARABIC.aff")
printf 'link table\t%s\ngd-arabic\t%s\n' "$table" "$(printf gd-arabic | md5sum | cut -c 1-32)" >> "$logs/ids.txt"

install=(python3 -B "$installer" --config "$config" --program-name gd-arabic
  --command "$program --word %GDWORD% --sentence %GDSEARCH%" --group Arabic
  "${members[@]}" --member "gd-arabic: link table=$table" --hunspell ar_GDARABIC)
"${install[@]}" --dry-run > "$logs/install-dry-run.txt"
"${install[@]}" > "$logs/install.txt" 2> "$logs/install-note.txt" || stop "$(cat "$logs/install-note.txt")"
cmp "$logs/install-dry-run.txt" "$logs/install.txt" || stop "the dry run has shown other lines"
diff "$config.before-gd-arabic" "$config" > "$logs/install.diff" || true
[ "$(grep -c '^<' "$logs/install.diff")" = 0 ] || stop "a line of the settings was changed: see install.diff"
[ "$(grep -c '^>' "$logs/install.diff")" = "$(wc -l < "$logs/install.txt")" ] || stop "see install.diff"
# Restore the pre-install profile after the legacy script checks. Exercise
# native setup against the real multilingual config and the actual caches.
cp "$config.before-gd-arabic" "$config"
if [ ! -d /tmp/sb/Anki2 ]; then
  ln -s "$XDG_DATA_HOME"/gd-arabic/hunspell/ar_GDARABIC.{aff,dic} "$morphology"
fi
"$program" setup --dry-run "${selection[@]}" > "$logs/setup-preview.txt"
cmp "$config.before-gd-arabic" "$config"
if [ ! -d /tmp/sb/Anki2 ]; then
  if "$program" setup --yes --anki "${selection[@]}" > "$logs/router-conflict.txt" 2>&1; then
    stop "setup replaced the multilingual Anki route"
  fi
  grep -q 'custom Anki settings' "$logs/router-conflict.txt"
  cmp "$config.before-gd-arabic" "$config"
fi
"$program" setup --yes "${selection[@]}" > "$logs/setup.txt"
cp "$config" "$logs/first-setup.xml"
"$program" setup --yes > "$logs/setup-again.txt"
cmp "$logs/first-setup.xml" "$config"
"$program" uninstall > "$logs/uninstall.txt"
cmp "$config.before-gd-arabic" "$config"
"$program" setup --yes "${selection[@]}" > "$logs/setup-final.txt"

if [ -d /tmp/sb/Anki2 ]; then
  echo "Testing a fresh Anki profile with only AnkiConnect."
  fresh=(python3 -B "$harness/fresh_anki.py" "$program")
  "${fresh[@]}" init
  env -u QTWEBENGINE_REMOTE_DEBUGGING ANKI_SOFTWAREOPENGL=1 anki -b /tmp/sb/Anki2 -l en > "$logs/anki.log" 2>&1 &
  anki=$!
  trap 'kill "$anki" 2> /dev/null || true' EXIT
  "${fresh[@]}" setup
  start_goldendict 2 vnc:size=1280x900
  "${fresh[@]}" export
  stop_goldendict
  "${fresh[@]}" closed
  start_goldendict 3 vnc:size=1280x900
  "${fresh[@]}" reopened
  stop_goldendict
  "${fresh[@]}" closed
  exit 0
fi

python3 -B "$harness/recorder.py" 18765 "$logs/anki.jsonl" 2> "$logs/recorder.log" &
python3 -B "$harness/gate_router.py" /tmp/sb/assets/anki/router_hook.py 18766 18765 "$logs/router.jsonl" \
  2> "$logs/router.log" &
start_goldendict 2 vnc:size=1280x900
"$program" doctor > "$logs/doctor.txt" 2>&1 || { grep '^FAIL' "$logs/doctor.txt" >&2; stop "see doctor.txt"; }
! grep '^warn' "$logs/doctor.txt" >&2 || stop "doctor warns, although everything is in its place"

# The file with the settings must not be changed now, because GoldenDict would write its own over it.
again=(python3 -B "$installer" --config "$config" --program-name another --command "$program" --group Another
  --member "another: GATE-W1=$(id_of "$dictionaries/GATE-W1/GATE-W1.ifo")" --hunspell ar_TEST)
before=$(sha256sum < "$config")
if "$program" setup --yes > "$logs/setup-running.txt" 2>&1; then
  stop "setup changed a running profile"
fi
grep -q 'Quit GoldenDict' "$logs/setup-running.txt"
"${again[@]}" --dry-run > "$logs/running-dry-run.txt" 2>&1 || stop "the dry run beside GoldenDict failed"
for line in 'note: GoldenDict is running; a real run would refuse' '  <enabled>ar_TEST</enabled>'; do
  grep -qxF "$line" "$logs/running-dry-run.txt" || stop "the dry run beside GoldenDict did not print: $line"
done
status=0
"${again[@]}" > "$logs/running.txt" 2>&1 || status=$?
wanted="GoldenDict is running. Close it first, because it writes its settings anew when it exits."
[ "$status" = 1 ] && [ "$(cat "$logs/running.txt")" = "$wanted" ] \
  || stop "add-to-goldendict.py did not refuse to work beside GoldenDict: see running.txt"
[ "$(sha256sum < "$config")" = "$before" ] || stop "add-to-goldendict.py changed the settings beside GoldenDict"

echo "GoldenDict is used:"
failed=0
python3 -B "$harness/gate_driver.py" "$program" || failed=1
stop_goldendict

# GoldenDict has replaced the names that the installation gave the dictionaries, if it knows their ids.
left=$(grep -c 'name="gd-arabic: ' "$config" || true)
name=$(sed -n "s|^ *<dictionary name=\"\(.*\)\">$table</dictionary>$|\1|p" "$config")
result=PASS note=
if [ "$left" != 0 ] || [ "$name" != "Arabic (GDARABIC) Morphology" ]; then
  result=FAIL note="$left names of the installation are left, and the link table is called: $name" failed=1
fi
printf '{"result": "%s", "names left": %s, "name of the link table": "%s"}\n' "$result" "$left" "$name" \
  > "$logs/gate-19.json"
echo "G19  $result${note:+     $note}"
"$program" uninstall > "$logs/after-exit.txt"
grep -q 'name="日本語"' "$config"
grep -q 'name="Another program"' "$config"
grep -q 'VocabKanji' "$config"
! grep -q 'name="Arabic"' "$config" || stop "Arabic group left after uninstall"
exit "$failed"
