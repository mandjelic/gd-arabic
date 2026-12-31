#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd -- "$(dirname -- "$0")"

bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-}"
[[ $data == /* ]] || data="$HOME/.local/share"
data="$data/gd-arabic"
src="$data/src"
config="${XDG_CONFIG_HOME:-}"
[[ $config == /* ]] || config="$HOME/.config"
config="$config/gd-arabic/config.toml"
if [[ -f $config ]] && grep -Eq '^[[:space:]]*data_dir[[:space:]]*=' "$config"; then
    echo "Check data_dir in $config. For a custom data folder, follow the manual setup in README.md." >&2
    exit 1
fi

if [[ -f Cargo.toml ]]; then
    cargo build --release --locked --target-dir target
    binary=target/release/gd-arabic
else
    binary=./gd-arabic
fi
"$binary" --version

mkdir -p "$bin" "$src"
stage=$(mktemp -d "$bin/.gd-arabic.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
install -m755 "$binary" "$stage/gd-arabic"
if [[ ! -f $src/morphology.db ]]; then
    for tool in curl unzip sha256sum; do
        command -v "$tool" >/dev/null || { echo "Install $tool and try again." >&2; exit 1; }
    done
    echo "Downloading CAMeL Lab's CALIMA MSA database (GPL-2.0-only)…"
    curl -fL --retry 2 --proto '=https' -o "$stage/data.zip" \
        https://github.com/CAMeL-Lab/camel-tools-data/releases/download/2022.03.21/morphology_db_calima-msa-r13-0.4.0.zip
    (
        cd "$stage"
        unzip -q data.zip LICENSE morphology.db
        sha256sum -c <<'HASHES'
195bc25a333237a2126470da888d7936b59ed3729f9210e0a4194ba43497dd70  morphology.db
7a71f85f07e46759dcc1c16dba64352d9932447759cf71ca3deae3729d85d23e  LICENSE
HASHES
    )
    mv -nT "$stage/LICENSE" "$src/LICENSE"
    mv -nT "$stage/morphology.db" "$src/morphology.db"
fi

args=(build-data --db "$src/morphology.db")
if [[ -f $src/roots.tsv ]]; then
    args+=(--root-evidence "$src/roots.tsv")
fi
"$stage/gd-arabic" "${args[@]}"
mv -fT "$stage/gd-arabic" "$bin/gd-arabic"
echo "Installed $bin/gd-arabic"
if [[ :$PATH: != *":$bin:"* ]]; then
    echo 'For this terminal, run: export PATH="$HOME/.local/bin:$PATH"'
fi
if [[ -f $data/headwords.idx ]]; then
    echo 'Quit GoldenDict, then run gd-arabic links && gd-arabic doctor'
else
    echo 'Next, add your dictionaries to the Arabic group in GoldenDict. Follow step 3 in README.md.'
    echo "GoldenDict program command: $bin/gd-arabic --word %GDWORD% --sentence %GDSEARCH%"
fi
