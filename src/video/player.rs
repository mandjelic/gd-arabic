// SPDX-License-Identifier: GPL-3.0-or-later
use super::{ask, env, fs, io, say, Mode, Path, PathBuf};
use crate::container::hex;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::process::Command;

pub(super) fn find(name: &str) -> Option<PathBuf> {
    search(name, true)
}

pub(super) fn on_path(name: &str) -> Option<PathBuf> {
    search(name, false)
}

fn search(name: &str, common: bool) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let dirs = env::split_paths(&path).filter(|d| d.is_absolute());
    let dirs = dirs.chain(
        [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LOCALAPPDATA",
            "USERPROFILE",
        ]
        .into_iter()
        .filter(|_| cfg!(windows) && common && matches!(name, "mpv" | "goldendict"))
        .filter_map(env::var_os)
        .flat_map(|root| {
            [
                "MPV Player",
                "mpv",
                "GoldenDict",
                "GoldenDict-ng",
                "Programs/mpv",
                "Programs/GoldenDict",
                "Programs/GoldenDict-ng",
                "scoop/apps/mpv/current",
            ]
            .map(|dir| PathBuf::from(&root).join(dir))
        }),
    );
    dirs.map(|dir| dir.join(format!("{name}{}", env::consts::EXE_SUFFIX)))
        .find(|p| p.is_file())
}

pub(super) fn config(mpv: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(home) = env::var_os("MPV_HOME").filter(|s| !s.is_empty()) {
        return Ok(home.into());
    }
    if cfg!(windows) {
        if let Some(dir) = mpv
            .and_then(Path::parent)
            .map(|p| p.join("portable_config"))
            .filter(|p| p.is_dir())
        {
            return Ok(dir);
        }
        return Ok(PathBuf::from(env::var_os("APPDATA").ok_or("Missing APPDATA")?).join("mpv"));
    }
    let root = env::var_os("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|s| PathBuf::from(s).join(".config")))
        .ok_or("Missing HOME")?;
    Ok(root.join("mpv"))
}

pub(super) fn install(mode: Mode, allowed: bool) -> Result<Option<PathBuf>, String> {
    let commands: &[&str] = if cfg!(windows) {
        &["winget install --exact --id shinchiro.mpv --source winget"]
    } else {
        &[
            "apt-get install mpv",
            "dnf install mpv",
            "pacman -S --needed mpv",
            "zypper install mpv",
            "apk add mpv",
        ]
    };
    let Some(line) = commands
        .iter()
        .find(|s| s.split_whitespace().next().and_then(find).is_some())
    else {
        if mode == Mode::DryRun {
            say(format_args!(
                "Missing mpv. Install from https://mpv.io/installation/"
            ))?;
            return Ok(None);
        }
        return Err("Install mpv from https://mpv.io/installation/ or pass --mpv FILE.".into());
    };
    let prefix = if cfg!(windows) { "" } else { "sudo " };
    say(format_args!("Missing mpv. Package command: {prefix}{line}"))?;
    if mode == Mode::DryRun {
        return Ok(None);
    }
    if !allowed && (mode == Mode::Yes || !ask("Install mpv using this command?")?) {
        return Err("Install mpv first or run setup-video --install-mpv.".into());
    }
    let mut args = prefix.split_whitespace().chain(line.split_whitespace());
    let program = args.next().expect("a command begins with a program");
    run(Command::new(find(program).ok_or_else(|| format!("Missing {program}"))?).args(args))?;
    find("mpv").map(Some).ok_or(
        "Cannot locate mpv after installation. Reopen your terminal or pass --mpv FILE.".into(),
    )
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    if cmd.status().map_err(|e| format!("{name}: {e}"))?.success() {
        Ok(())
    } else {
        Err(format!("{name} failed"))
    }
}

pub(super) fn plugin(root: &Path) -> bool {
    [
        "mpvacious/main.lua",
        "mpvacious.lua",
        "subs2srs.lua",
        "subs2srs/main.lua",
    ]
    .iter()
    .any(|p| root.join("scripts").join(p).is_file())
}

pub(super) type Files = BTreeMap<PathBuf, String>;
pub(super) fn files(dir: &Path) -> io::Result<Files> {
    fn visit(base: &Path, dir: &Path, out: &mut Files) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let p = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                visit(base, &p, out)?;
            } else if kind.is_file() {
                out.insert(
                    p.strip_prefix(base)
                        .expect("it was found in this folder")
                        .into(),
                    digest(&fs::read(p)?),
                );
            } else {
                return Err(io::Error::other("Unexpected link in mpvacious"));
            }
        }
        Ok(())
    }
    let mut result = Files::new();
    visit(dir, dir, &mut result)?;
    Ok(result)
}

pub(super) const REV: &str = "4ee90b30bc7e30a179f3e27a4a7d188436d06c39";
pub(super) fn download(tmp: &Path) -> Result<PathBuf, String> {
    let archive = tmp.join("plugin.tar.gz");
    run(Command::new(find("curl").ok_or("Install curl first")?)
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "120",
            "-o",
        ])
        .arg(&archive)
        .arg(format!(
            "https://codeload.github.com/Ajatt-Tools/mpvacious/tar.gz/{REV}"
        )))?;
    let hash = digest(&fs::read(&archive).map_err(|e| e.to_string())?);
    if hash != "41140e8854798141ec7daba0f2d12c6acb3652e122c57b36120dc52bc5916ccd" {
        return Err("mpvacious archive checksum mismatch. Nothing extracted.".into());
    }
    let folder = format!("mpvacious-{REV}/mpvacious");
    run(Command::new(find("tar").ok_or("Install tar first")?)
        .env_remove("TAR_OPTIONS")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(tmp)
        .arg(&folder))?;
    let src = tmp.join(folder);
    if !src.join("main.lua").is_file() {
        return Err("Missing mpvacious entry point".into());
    }
    Ok(src)
}

pub(super) fn check(mpv: &Path) -> Result<bool, String> {
    let probe = |flag: &str| {
        Command::new(mpv)
            .args(["--no-config", "--load-scripts=no", flag])
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout).into_owned()
                    + &String::from_utf8_lossy(&o.stderr)
            })
            .unwrap_or_default()
    };
    let version = probe("--version");
    let line = version.lines().next().unwrap_or("Cannot run mpv");
    say(format_args!("{line}"))?;
    let supported = line
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.trim_start_matches('v').split_once('.'))
        .is_some_and(|(major, minor)| {
            major.parse::<u32>().unwrap_or(0) > 0
                || minor
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .parse::<u32>()
                    .unwrap_or(0)
                    >= 41
        });
    if !supported {
        say(format_args!(
            "Check mpv version. The bundled setup targets mpv 0.41 or newer."
        ))?;
    }
    if !probe("--ovc=help").contains("libwebp") || !probe("--oac=help").contains("libopus") {
        say(format_args!(
            "Media warning: check WebP/Opus encoders or configure use_ffmpeg=yes with FFmpeg."
        ))?;
    } else {
        say(format_args!("mpv supports WebP and Opus."))?;
    }
    Ok(supported)
}
fn digest(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}
