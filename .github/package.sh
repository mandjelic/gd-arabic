#!/usr/bin/env bash
# Build the archive from an explicit list so local dictionaries and indexes stay private.
set -euo pipefail
binary=${1:?Pass the path to the release binary}
archive="gd-arabic-linux-$(uname -m).tar.gz"
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mkdir "$stage/gd-arabic"
git archive HEAD assets docs/wiki/Video-Integration.md | tar -x -C "$stage/gd-arabic"
cp README.md LICENSE install.sh "$stage/gd-arabic/"
install -m755 "$binary" "$stage/gd-arabic/gd-arabic"
tar -czf "dist/$archive" -C "$stage" gd-arabic
(cd dist && sha256sum "$archive" > "$archive.sha256")
