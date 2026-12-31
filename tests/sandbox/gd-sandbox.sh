#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Run a command where it can't reach the GoldenDict, the Anki or the files of the user (bubblewrap).
# usage: SANDBOX_DIR=/absolute/folder gd-sandbox.sh COMMAND [ARGUMENT...]
#
# The command has a network, processes and a home of its own, and the rest of the system is read-only. It sees nothing
# of the home of the user, of /tmp, of /run and of other disks (below /mnt and /media). It sees the folder SANDBOX_DIR
# as /tmp/sb, the only place where what it writes is kept, and the folder of this script as /tmp/harness. The path is
# that short because the name of a Unix socket can have 108 bytes at most.
set -euo pipefail

harness=$(dirname "$(readlink -f "$0")")
folder=${SANDBOX_DIR:?has to be the absolute path of a folder}
user=$(id -u)
home=$(getent passwd "$user" | cut -d: -f6)

mkdir -p "$folder"/{home,xdg/config,xdg/data,xdg/cache,xdg/runtime,tmp}
chmod 700 "$folder/xdg/runtime"

# Other disks are mounted below these two folders (Filesystem Hierarchy Standard 3.0). One of them can hold the home of
# the user a second time, for example the volume that the home is a part of, or a backup of it. A folder that does not
# exist can't be hidden, and need not be. For a link, the folder that it leads to is hidden.
disks=()
for place in /mnt /media; do
  [ ! -d "$place" ] || disks+=(--tmpfs "$(realpath "$place")")
done

# A crash in there is not for the crash reporter of the system, which would call it one of the user's GoldenDict. With a
# core limit of 1 byte the kernel does not tell the reporter about it (Linux, fs/coredump.c).
# With --die-with-parent nothing goes on in there when this script was stopped, however that happened.
exec prlimit --core=1:1 bwrap \
  --unshare-net --unshare-ipc --unshare-pid --unshare-uts --die-with-parent --new-session \
  --ro-bind / / --proc /proc --dev /dev \
  --tmpfs "$home" --tmpfs /tmp --tmpfs /run --tmpfs "/run/user/$user" "${disks[@]}" \
  --bind "$folder" /tmp/sb --ro-bind "$harness" /tmp/harness \
  --clearenv \
  --setenv PATH /usr/bin --setenv LANG C.UTF-8 --setenv LC_ALL C.UTF-8 \
  --setenv HOME /tmp/sb/home \
  --setenv XDG_CONFIG_HOME /tmp/sb/xdg/config --setenv XDG_DATA_HOME /tmp/sb/xdg/data \
  --setenv XDG_CACHE_HOME /tmp/sb/xdg/cache --setenv XDG_RUNTIME_DIR /tmp/sb/xdg/runtime \
  --setenv TMPDIR /tmp/sb/tmp \
  --setenv QT_QPA_PLATFORM offscreen \
  --setenv QTWEBENGINE_DISABLE_SANDBOX 1 \
  --setenv QTWEBENGINE_CHROMIUM_FLAGS "--no-sandbox --disable-gpu --remote-allow-origins=*" \
  --setenv QTWEBENGINE_REMOTE_DEBUGGING 127.0.0.1:19222 \
  --setenv GD_REAL_HOME "$home" \
  --chdir /tmp/sb \
  -- "$@"
