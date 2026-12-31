// SPDX-License-Identifier: GPL-3.0-or-later

//! The built-in Anki receiver as GoldenDict and AnkiConnect see it. Windows CI runs the same script
//! on the installed program.
#![cfg(target_os = "linux")]

mod common;

use std::path::Path;
use std::process::Command;

use assert_cmd::prelude::*;
use common::{home_with_data, mini_db};
use gd_arabic::doctor::goldendict_start;

#[test]
fn the_receiver_survives_slow_and_broken_connections_and_restarts() {
    // `setup-anki` refuses to run then, whoever started it.
    if goldendict_start(Path::new("/proc")).is_some() {
        println!("skipped: quit GoldenDict to run this test");
        return;
    }
    let home = home_with_data(&mini_db());
    Command::new("python3")
        .args(["-X", "utf8"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/receiver.py"))
        .arg(assert_cmd::cargo::cargo_bin("gd-arabic"))
        .arg(home.path().join("data/gd-arabic/morph.idx"))
        .assert()
        .success();
}
