// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional mpvacious setup. Record ownership separately from GoldenDict setup.
mod player;
use crate::{
    cli::{say, Mode},
    container::temporary,
    settings::Settings,
};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};

#[derive(Debug, Default)]
pub(crate) struct Options {
    pub mpv: Option<PathBuf>,
    pub gd: Option<PathBuf>,
    pub dir: Option<PathBuf>,
    pub activate: bool,
    pub install: bool,
}

fn ask(question: &str) -> Result<bool, String> {
    if !io::stdin().is_terminal() {
        return Ok(false);
    }
    crate::cli::prompt(&format!("{question} [y/N]"));
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}
pub(crate) fn offer() -> Result<bool, String> {
    ask("Set up optional subtitle lookups with mpv and mpvacious?")
}

const LIST: &str = "script-opts/subs2srs_profiles.conf";
const PROFILE: &str = "script-opts/gd-arabic.conf";
const PLUGIN: &str = "scripts/mpvacious";
fn state(s: &Settings) -> PathBuf {
    s.data_dir.join("video-setup.json")
}

#[derive(Serialize, Deserialize, Default)]
struct Backup {
    root: PathBuf,
    profile: Option<String>,
    original: Option<String>,
    registered: Option<String>,
    plugin: Option<player::Files>,
    paths: Vec<PathBuf>,
}

fn read(p: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(p) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound && !p.is_symlink() => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}
fn backup(raw: Option<&str>) -> Result<Option<Backup>, String> {
    raw.map(|t| serde_json::from_str(t).map_err(|e| format!("Invalid video setup backup: {e}")))
        .transpose()
}
fn write(p: &Path, before: Option<&str>, after: Option<&str>) -> io::Result<()> {
    if before == after {
        return Ok(());
    }
    let dir = p.parent().expect("a file has a folder");
    fs::create_dir_all(dir)?;
    if p.is_symlink() || read(p).map_err(io::Error::other)?.as_deref() != before {
        return Err(io::Error::other(format!(
            "{} changed or is a symlink",
            p.display()
        )));
    }
    if let Some(text) = after {
        let f = temporary(dir, text.as_bytes())?;
        if before.is_some() {
            f.persist(p)?;
        } else {
            f.persist_noclobber(p)?;
        }
    } else {
        fs::remove_file(p)?;
    }
    Ok(())
}

fn profile(s: &Settings) -> Result<String, String> {
    let mut out = String::new();
    for line in include_str!("../../assets/mpvacious/gd-arabic.conf").lines() {
        let key = line.split_once('=').map_or("", |(key, _)| key);
        let value = match key {
            "deck_name" => Some(&s.anki.deck),
            "model_name" => Some(&s.anki.model),
            "sentence_field" => Some(&s.anki.sentence),
            _ => None,
        };
        if let Some(v) = value {
            if v.contains(['\n', '\r', '\0']) {
                return Err("Invalid newline or NUL in Anki settings".into());
            }
            out.push_str(key);
            out.push('=');
            out.push_str(v);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    Ok(format!(
        "{out}ankiconnect_url=127.0.0.1:{}\n",
        s.anki.connect_port
    ))
}

fn register(old: Option<&str>, base: bool, activate: bool) -> Result<String, String> {
    let fresh = !base && old.is_none();
    let text = old.unwrap_or_default();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::new();
    let mut profiles = false;
    let mut active = false;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        let end = &line[content.len()..];
        match content.split_once('=') {
            Some((key, v)) if matches!(key.trim(), "profiles" | "active") => {
                let seen = if key.trim() == "profiles" {
                    &mut profiles
                } else {
                    &mut active
                };
                if *seen
                    || key != key.trim()
                    || v.split(',')
                        .any(|p| p.is_empty() || p.trim() != p || p.contains(['#', ';']))
                {
                    return Err(format!(
                        "Ambiguous {key} in {LIST}. Please review it first."
                    ));
                }
                *seen = true;
                if key == "profiles" && !v.split(',').any(|n| n == "gd-arabic") {
                    out.push_str(&format!("{content},gd-arabic{end}"));
                } else if key == "active" && activate {
                    out.push_str(&format!("active=gd-arabic{end}"));
                } else {
                    out.push_str(line);
                }
            }
            _ => out.push_str(line),
        }
    }
    if (!profiles || !active) && !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    if !profiles {
        let names = if fresh {
            "subs2srs"
        } else {
            "subs2srs,subs2srs_english"
        };
        out.push_str(&format!("profiles={names},gd-arabic{eol}"));
    }
    if !active {
        let name = if activate || fresh {
            "gd-arabic"
        } else {
            "subs2srs"
        };
        out.push_str(&format!("active={name}{eol}"));
    }
    Ok(out)
}

fn path_change(mode: &str, dirs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    if !cfg!(windows) || dirs.is_empty() {
        return Ok(vec![]);
    }
    if dirs
        .iter()
        .any(|d| d.to_string_lossy().contains([';', '\n', '\r']))
    {
        return Err("Cannot add this directory to PATH".into());
    }
    let ps = PathBuf::from(env::var_os("SystemRoot").ok_or("No SystemRoot")?)
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let r = std::process::Command::new(ps)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("path.ps1"),
        ])
        .env("GDA_MODE", mode)
        .env(
            "GDA_DIRS",
            serde_json::to_string(dirs).map_err(|e| e.to_string())?,
        )
        .output()
        .map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(format!("User PATH: {}", String::from_utf8_lossy(&r.stderr)));
    }
    Ok(String::from_utf8(r.stdout)
        .map_err(|e| e.to_string())?
        .lines()
        .map(PathBuf::from)
        .collect())
}

fn locate(name: &str, explicit: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    let Some(p) = explicit else {
        return Ok(player::find(name));
    };
    if !p.is_file()
        || !p.file_name().is_some_and(|file| {
            file.to_string_lossy()
                .eq_ignore_ascii_case(&format!("{name}{}", env::consts::EXE_SUFFIX))
        })
    {
        return Err(format!("Expected a {name} executable at {}", p.display()));
    }
    Ok(Some(std::path::absolute(p).map_err(|e| e.to_string())?))
}
fn has_plugin(root: &Path) -> bool {
    player::plugin(root)
        || (!cfg!(windows)
            && env::var_os("MPV_HOME").is_none()
            && player::plugin(Path::new("/etc/mpv")))
}

pub(crate) fn setup(s: &Settings, opts: Options, mode: Mode) -> Result<(), String> {
    let mut mpv = locate("mpv", opts.mpv)?;
    let gd = locate("goldendict", opts.gd)?;
    if gd.is_none() {
        say(format_args!("Missing goldendict on PATH. Install GoldenDict-ng or pass --goldendict FILE on Windows."))?;
    }
    if mpv.is_none() {
        mpv = player::install(mode, opts.install)?;
    }
    let root = std::path::absolute(match opts.dir {
        Some(p) => p,
        None => player::config(mpv.as_deref())?,
    })
    .map_err(|e| e.to_string())?;
    let record = state(s);
    let previous = read(&record)?;
    let mut saved = backup(previous.as_deref())?.unwrap_or_else(|| Backup {
        root: root.clone(),
        ..Default::default()
    });
    if saved.root != root {
        return Err(format!(
            "Video setup already manages {}. Run uninstall-video first.",
            saved.root.display()
        ));
    }
    let list = root.join(LIST);
    let arabic = root.join(PROFILE);
    let plugin = root.join(PLUGIN);
    let old = read(&list)?;
    let existing = read(&arabic)?;
    let base = root.join("script-opts/subs2srs.conf").exists()
        || root.join("script-opts/subs2srs_english.conf").exists();
    let new = register(old.as_deref(), base, opts.activate)?;
    let change = Some(&new) != old.as_ref();
    if change && (list.is_symlink() || (saved.registered.is_some() && saved.registered != old)) {
        return Err(format!(
            "{} is linked or changed since setup. Review it manually.",
            list.display()
        ));
    }
    let install = !has_plugin(&root);
    if install && (plugin.exists() || plugin.is_symlink()) {
        return Err(format!(
            "Inspect {} first. It has no main.lua.",
            plugin.display()
        ));
    }
    let dirs: Vec<_> = [mpv.as_ref(), gd.as_ref()]
        .into_iter()
        .flatten()
        .filter_map(|p| p.parent().map(Path::to_owned))
        .collect();
    let paths = path_change("plan", &dirs)?;
    say(format_args!("mpv config: {}", root.display()))?;
    if install {
        say(format_args!(
            "Download mpvacious {} from GitHub and verify SHA-256.",
            player::REV
        ))?;
    } else {
        say(format_args!("Keep existing mpvacious."))?;
    }
    for p in &paths {
        say(format_args!("Add to Windows user PATH: {}", p.display()))?;
    }
    let generated = existing.is_none().then(|| profile(s)).transpose()?;
    if generated.is_some() {
        say(format_args!(
            "Create {} for {} / {}.",
            arabic.display(),
            s.anki.deck,
            s.anki.model
        ))?;
    } else {
        say(format_args!("Keep existing {}.", arabic.display()))?;
    }
    if change {
        say(format_args!("Register gd-arabic in {}.", list.display()))?;
    }
    say(format_args!(
        "Startup profile: {}",
        new.lines()
            .find_map(|l| l.strip_prefix("active="))
            .unwrap_or("subs2srs")
    ))?;
    if mode == Mode::DryRun {
        return Ok(());
    }
    if !install && !change && generated.is_none() && paths.is_empty() {
        say(format_args!(
            "Already configured. Press a then p to cycle profiles."
        ))?;
        return Ok(());
    }
    if mode == Mode::Ask && !ask("Quit mpv first. Apply these video changes?")? {
        return Err("Cancelled. Use --yes for noninteractive setup.".into());
    }
    let ioerr = |e: io::Error| e.to_string();
    let staged = if install {
        fs::create_dir_all(&root).map_err(ioerr)?;
        let tmp = tempfile::tempdir_in(&root).map_err(ioerr)?;
        let src = player::download(tmp.path())?;
        saved.plugin = Some(player::files(&src).map_err(ioerr)?);
        Some((tmp, src))
    } else {
        None
    };
    if generated.is_some() {
        saved.profile.clone_from(&generated);
    }
    if change {
        if saved.registered.is_none() {
            saved.original.clone_from(&old);
        }
        saved.registered = Some(new.clone());
    }
    saved.paths.extend(paths.clone());
    // Journal before making changes. Undo also accepts an unapplied step.

    write(
        &record,
        previous.as_deref(),
        Some(&serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?),
    )
    .map_err(ioerr)?;
    let apply = || -> Result<(), String> {
        if let Some((_tmp, src)) = staged {
            fs::create_dir_all(plugin.parent().expect("a file has a folder")).map_err(ioerr)?;
            fs::rename(src, &plugin).map_err(ioerr)?;
        }
        write(&arabic, None, generated.as_deref()).map_err(ioerr)?;
        write(&list, old.as_deref(), Some(&new)).map_err(ioerr)?;
        path_change("add", &paths)?;
        Ok(())
    };
    apply().map_err(|e| format!("{e}. Run gd-arabic uninstall-video to undo video setup."))?;
    if !paths.is_empty() {
        say(format_args!(
            "Reopen terminals and restart mpv for PATH changes."
        ))?;
    }
    if let Some(p) = mpv {
        player::check(&p)?;
    }
    say(format_args!("Open a video with Arabic text subtitles. Press a then p to cycle profiles, c to select a line and t for autocopy."))?;
    Ok(())
}

pub(crate) fn undo(s: &Settings, dry: bool) -> Result<(), String> {
    let record = state(s);
    let raw = read(&record)?;
    let Some(b) = backup(raw.as_deref())? else {
        say(format_args!("No video setup backup. Nothing changed."))?;
        return Ok(());
    };
    let mut changes = Vec::new();
    for (name, expected, original) in [(LIST, b.registered, b.original), (PROFILE, b.profile, None)]
    {
        let Some(expected) = expected else { continue };
        let p = b.root.join(name);
        let current = read(&p)?;
        if current == original {
            continue;
        }
        if p.is_symlink() || current.as_ref() != Some(&expected) {
            return Err(format!(
                "{} changed after setup. Refusing to overwrite it.",
                p.display()
            ));
        }
        say(format_args!("Undo changes to {}", p.display()))?;
        changes.push((p, expected, original));
    }
    let plugin = b.root.join(PLUGIN);
    let remove = b.plugin.is_some() && plugin.try_exists().map_err(|e| e.to_string())?;
    if remove {
        if plugin.is_symlink()
            || Some(player::files(&plugin).map_err(|e| e.to_string())?) != b.plugin
        {
            return Err("mpvacious changed after setup. Keeping it and the backup.".into());
        }
        say(format_args!("Remove installed {}", plugin.display()))?;
    }
    for p in &b.paths {
        say(format_args!(
            "Remove from Windows user PATH: {}",
            p.display()
        ))?;
    }
    if dry {
        return Ok(());
    }
    path_change("remove", &b.paths)?;
    for (p, expected, original) in changes {
        write(&p, Some(&expected), original.as_deref()).map_err(|e| e.to_string())?;
    }
    if remove {
        fs::remove_dir_all(plugin).map_err(|e| e.to_string())?;
    }
    write(&record, raw.as_deref(), None).map_err(|e| e.to_string())?;
    say(format_args!(
        "Video setup undone. The mpv player is still installed."
    ))?;
    Ok(())
}

/// Without `requested` it checks only a set-up that this program made, and only by reading files.
pub(crate) fn doctor(s: &Settings, requested: bool) -> Result<(), String> {
    let saved = backup(read(&state(s))?.as_deref())?;
    if !requested && saved.is_none() {
        return Ok(());
    }
    let mpv = player::on_path("mpv");
    let root = match saved {
        Some(b) => b.root,
        None => player::config(mpv.as_deref())?,
    };
    let list = read(&root.join(LIST))?.unwrap_or_default();
    say(format_args!("Video checks in {}", root.display()))?;
    let profile_text = read(&root.join(PROFILE))?.unwrap_or_default();
    let sends_to_dictionary = profile_text
        .lines()
        .any(|l| l.trim() == "autoclip_method=goldendict");
    // Only `doctor --video` starts mpv.
    let has_mpv = match &mpv {
        Some(mpv) if requested => player::check(mpv)?,
        found => found.is_some(),
    };
    let mut ok = true;
    for (name, found) in [
        ("mpv on PATH", has_mpv),
        (
            "goldendict on PATH",
            player::on_path("goldendict").is_some(),
        ),
        ("curl", player::find("curl").is_some()),
        ("mpvacious", has_plugin(&root)),
        ("Arabic profile", root.join(PROFILE).is_file()),
        ("GoldenDict subtitle forwarding", sends_to_dictionary),
        (
            "Arabic registration",
            list.lines()
                .filter_map(|l| l.strip_prefix("profiles="))
                .any(|v| v.split(',').any(|n| n == "gd-arabic")),
        ),
    ] {
        say(format_args!(
            "{} {name}",
            if found {
                "OK"
            } else {
                "Missing or unsupported"
            }
        ))?;
        ok &= found;
    }
    if profile_text.lines().any(|l| l.trim() == "use_ffmpeg=yes")
        && player::on_path("ffmpeg").is_none()
    {
        say(format_args!(
            "Missing ffmpeg requested by the Arabic profile."
        ))?;
        ok = false;
    }
    say(format_args!(
        "Use selectable text subtitles such as .srt. Burned-in text cannot be copied."
    ))?;
    if ok {
        Ok(())
    } else {
        Err("Video setup incomplete. Run gd-arabic setup-video.".into())
    }
}
