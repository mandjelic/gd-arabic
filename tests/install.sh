#!/usr/bin/env bash
# Run against the actual release archive with isolated settings and data.
set -euo pipefail
test_dir=$(realpath "$(dirname "$0")")
archive="gd-arabic-linux-$(uname -m).tar.gz"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
(
    cd dist
    sha256sum -c "$archive.sha256" "${archive%.tar.gz}.sha256"
    tar -xzf "$archive" -C "$work"
    cmp "${archive%.tar.gz}" "$work/gd-arabic/gd-arabic"
)
cd "$work"
export HOME="$work/new user"
unset XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME
bin="$HOME/.local/bin/gd-arabic"
data="$HOME/.local/share/gd-arabic"
bash gd-arabic/install.sh
test -s "$data/src/LICENSE"
test -s "$data/morph.idx"
"$bin" analyze الطلاب | grep 'طالب'
# Repeat with downloads disabled. An upgrade must reuse the local database.
mkdir offline
printf '#!/bin/sh\nexit 1\n' > offline/curl
chmod +x offline/curl
PATH="$work/offline:$PATH" bash gd-arabic/install.sh
"$bin" --version
python3 "$test_dir/setup.py" "$bin" "$data/morph.idx"

# A corrupt download must leave an existing executable and index untouched.
mv "$data/src/morphology.db" "$work/saved.db"
printf 'previous version\n' > "$bin"
sha256sum "$bin" "$data/morph.idx" > before.sha256
cat > offline/curl <<'CURL'
#!/bin/sh
while [ "$1" != -o ]; do shift; done
touch LICENSE morphology.db
zip -q "$2" LICENSE morphology.db
CURL
if PATH="$work/offline:$PATH" bash gd-arabic/install.sh > failure.log 2>&1; then
    echo 'Unexpected success with corrupt data' >&2
    exit 1
fi
grep 'morphology.db: FAILED' failure.log
test ! -e "$data/src/morphology.db"
sha256sum -c before.sha256
