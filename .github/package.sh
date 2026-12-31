#!/usr/bin/env bash
# Build the archive from an explicit list so local dictionaries and indexes stay private.
set -euo pipefail
binary=${1:?Pass the path to the release binary}
arch=${2:-$(uname -m)}
case "$arch" in
    x86_64|aarch64) ;;
    *) echo "Unsupported architecture: $arch" >&2; exit 1 ;;
esac
name="gd-arabic-linux-$arch"
archive="$name.tar.gz"
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mkdir "$stage/gd-arabic"
git archive HEAD assets docs/wiki/Video-Integration.md | tar -x -C "$stage/gd-arabic"
cp packaging/linux.sh "$stage/gd-arabic/install.sh"
cp README.md LICENSE "$stage/gd-arabic/"
install -m755 "$binary" "$stage/gd-arabic/gd-arabic"
install -m755 "$binary" "dist/$name"
tar -czf "dist/$archive" -C "$stage" gd-arabic
(
    cd dist
    sha256sum "$name" > "$name.sha256"
    sha256sum "$archive" > "$archive.sha256"
)
