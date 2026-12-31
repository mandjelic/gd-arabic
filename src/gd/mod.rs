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

/// Whether a GoldenDict is running. It writes its settings on exit, over any change made meanwhile.
pub(crate) fn running() -> Result<bool, String> {
    #[cfg(windows)]
    {
        let system = std::env::var_os("SystemRoot").ok_or("Cannot find Windows")?;
        let tasklist = std::path::PathBuf::from(system).join("System32/tasklist.exe");
        let output = std::process::Command::new(tasklist)
            .args(["/FO", "CSV", "/NH"])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("Cannot check running programs".into());
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| is_goldendict(line.split(',').next().unwrap_or("").trim_matches('"'))))
    }
    #[cfg(not(windows))]
    Ok(crate::doctor::goldendict_start(std::path::Path::new("/proc")).is_some())
}
