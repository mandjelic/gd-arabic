// SPDX-License-Identifier: GPL-3.0-or-later

//! The files of GoldenDict that gd-arabic reads. Only explicit setup commands edit the settings.

pub mod config;
pub mod dictid;
pub mod hwcache;
pub(crate) mod setup;

/// Whether a process with this name is GoldenDict. Windows adds an ending and ignores case.
pub(crate) fn is_goldendict(name: &str) -> bool {
    if cfg!(windows) {
        let name = name.to_ascii_lowercase();
        matches!(name.as_str(), "goldendict.exe" | "goldendict-ng.exe")
    } else {
        matches!(name, "goldendict" | "goldendict-ng")
    }
}
