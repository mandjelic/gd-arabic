// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows PATH changes are tested only on the disposable Windows CI runner.
#![cfg(unix)]
mod common;
use assert_cmd::prelude::*;
use std::{fs, process::Command};
use tempfile::TempDir;

fn fixture() -> TempDir {
    let home = tempfile::tempdir().unwrap();
    for dir in [
        "mpv/scripts/mpvacious",
        "mpv/script-opts",
        "config/gd-arabic",
    ] {
        fs::create_dir_all(home.path().join(dir)).unwrap();
    }
    for file in ["mpv/scripts/mpvacious/main.lua", "goldendict"] {
        fs::write(home.path().join(file), "existing").unwrap();
    }
    fs::create_dir(home.path().join("bin")).unwrap();
    fs::write(home.path().join("bin/mpv"), "").unwrap();
    home
}
fn cmd(home: &TempDir, action: &str) -> Command {
    let mut c = common::gd_arabic(home);
    c.env("MPV_HOME", home.path().join("mpv"))
        .env(
            "PATH",
            std::env::join_paths([home.path().join("bin"), home.path().to_owned()]).unwrap(),
        )
        .arg(action);
    c
}
#[test]
fn multilingual_setup_preserves_the_active_profile_and_rolls_back() {
    let h = fixture();
    let dir = h.path().join("mpv/script-opts");
    let list = dir.join("subs2srs_profiles.conf");
    let arabic = dir.join("gd-arabic.conf");
    let original = "# Languages\r\nprofiles=subs2srs,Japanese,French\r\nactive=Japanese";
    fs::write(&list, original).unwrap();
    fs::write(dir.join("subs2srs.conf"), "custom").unwrap();
    fs::write(
        h.path().join("config/gd-arabic/config.toml"),
        "[anki]\ndeck='لغتي'\nmodel='My notes'\nsentence='Text'\nconnect_port=9999",
    )
    .unwrap();
    cmd(&h, "setup-video").arg("--dry-run").assert().success();
    assert!(!arabic.exists() && !h.path().join("data").exists());
    assert_eq!(fs::read_to_string(&list).unwrap(), original);
    for _ in 0..2 {
        cmd(&h, "setup-video").arg("--yes").assert().success();
    }
    assert_eq!(
        fs::read_to_string(&list).unwrap(),
        original.replace("French", "French,gd-arabic")
    );
    let profile = fs::read_to_string(&arabic).unwrap();
    for setting in [
        "deck_name=لغتي",
        "model_name=My notes",
        "sentence_field=Text",
        "ankiconnect_url=127.0.0.1:9999",
    ] {
        assert!(profile.lines().any(|l| l == setting));
    }
    cmd(&h, "setup-video")
        .args(["--yes", "--activate"])
        .assert()
        .success();
    assert!(fs::read_to_string(&list)
        .unwrap()
        .ends_with("active=gd-arabic"));
    cmd(&h, "uninstall-video")
        .arg("--dry-run")
        .assert()
        .success();
    assert!(arabic.exists());
    cmd(&h, "uninstall-video").assert().success();
    assert!(!arabic.exists());
    assert_eq!(fs::read_to_string(list).unwrap(), original);
    assert_eq!(
        fs::read_to_string(dir.join("subs2srs.conf")).unwrap(),
        "custom"
    );
    assert!(h.path().join("mpv/scripts/mpvacious/main.lua").exists());
}
#[test]
fn rollback_refuses_later_edits_before_removing_anything() {
    let h = fixture();
    let dir = h.path().join("mpv/script-opts");
    cmd(&h, "setup-video").arg("--yes").assert().success();
    let list = dir.join("subs2srs_profiles.conf");
    assert!(fs::read_to_string(&list)
        .unwrap()
        .contains("active=gd-arabic"));
    let file = dir.join("gd-arabic.conf");
    fs::write(&file, "edited").unwrap();
    cmd(&h, "uninstall-video").assert().failure();
    assert!(list.exists());
    assert_eq!(fs::read_to_string(file).unwrap(), "edited");
}
#[test]
fn existing_arabic_and_base_are_kept() {
    let h = fixture();
    let dir = h.path().join("mpv/script-opts");
    let file = dir.join("gd-arabic.conf");
    fs::write(&file, "custom").unwrap();
    fs::write(dir.join("subs2srs.conf"), "base").unwrap();
    cmd(&h, "setup-video").arg("--yes").assert().success();
    assert!(fs::read_to_string(dir.join("subs2srs_profiles.conf"))
        .unwrap()
        .contains("active=subs2srs\n"));
    cmd(&h, "uninstall-video").assert().success();
    assert_eq!(fs::read_to_string(file).unwrap(), "custom");
}
#[test]
fn ambiguous_profiles_and_missing_player_do_not_write() {
    let h = fixture();
    let dir = h.path().join("mpv/script-opts");
    let list = dir.join("subs2srs_profiles.conf");
    fs::write(&list, "profiles=a\nprofiles=b").unwrap();
    cmd(&h, "setup-video").arg("--yes").assert().failure();
    fs::remove_file(&list).unwrap();
    fs::remove_file(h.path().join("bin/mpv")).unwrap();
    cmd(&h, "setup-video").arg("--yes").assert().failure();
    assert!(!list.exists() && !dir.join("gd-arabic.conf").exists());
}

#[test]
fn refuses_to_replace_a_linked_language_list() {
    let h = fixture();
    let dir = h.path().join("mpv/script-opts");
    let target = h.path().join("shared.conf");
    fs::write(&target, "profiles=Japanese\nactive=Japanese\n").unwrap();
    let list = dir.join("subs2srs_profiles.conf");
    std::os::unix::fs::symlink(&target, &list).unwrap();
    cmd(&h, "setup-video").arg("--yes").assert().failure();
    assert!(list.is_symlink());
    assert_eq!(
        fs::read_to_string(target).unwrap(),
        "profiles=Japanese\nactive=Japanese\n"
    );
    assert!(!dir.join("gd-arabic.conf").exists());
}

#[test]
fn preview_and_failed_download_leave_profiles_alone() {
    let h = fixture();
    let root = h.path().join("mpv");
    fs::remove_dir_all(root.join("scripts")).unwrap();
    cmd(&h, "setup-video").arg("--dry-run").assert().success();
    // PATH contains only our fixture, so curl cannot start.
    cmd(&h, "setup-video").arg("--yes").assert().failure();
    assert!(!root.join("scripts").exists());
    assert!(fs::read_dir(root.join("script-opts"))
        .unwrap()
        .next()
        .is_none());
    assert!(!h.path().join("data").exists());
}

/// Replaces the player by one that leaves a file behind when it is started.
fn watch_player(home: &TempDir) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let started = home.path().join("started");
    let player = home.path().join("bin/mpv");
    let script = format!(
        "#!/bin/sh\n: > '{}'\necho 'mpv 0.41.0'\n",
        started.display()
    );
    fs::write(&player, script).unwrap();
    fs::set_permissions(&player, fs::Permissions::from_mode(0o755)).unwrap();
    started
}

#[test]
fn doctor_starts_the_player_only_on_request() {
    let h = fixture();
    cmd(&h, "setup-video").arg("--yes").assert().success();
    let started = watch_player(&h);
    let output = cmd(&h, "doctor").output().unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("OK mpv on PATH"));
    assert!(!started.exists());
    cmd(&h, "doctor").arg("--video").output().unwrap();
    assert!(started.exists());
}

#[test]
fn doctor_tells_the_failures_of_both_parts() {
    let h = fixture();
    cmd(&h, "setup-video").arg("--yes").assert().success();
    fs::remove_file(h.path().join("mpv/scripts/mpvacious/main.lua")).unwrap();
    let output = cmd(&h, "doctor").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(message.contains("checks have failed"), "{message}");
    assert!(message.contains("Video setup incomplete"), "{message}");
}

#[test]
fn a_reader_that_has_gone_is_no_error() {
    let h = fixture();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut preview = cmd(&h, "setup-video");
    preview.arg("--dry-run").stdout(writer);
    preview.assert().success().stderr("");
}
