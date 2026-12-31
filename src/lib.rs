// SPDX-License-Identifier: GPL-3.0-or-later

//! gd-arabic: clickable Arabic sentences for GoldenDict. `src/main.rs` only starts `cli::run`.

pub mod anki;
pub mod cli;
/// The small database of the tests in `tests/`. Tests of private functions need it as well.
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;
mod container;
pub mod doctor;
pub mod gd;
pub mod headwords;
pub mod links;
mod marks;
pub mod morph;
pub mod order;
mod order_tables;
pub mod readings;
pub mod render;
pub mod resolve;
pub mod roots;
pub mod select;
pub mod settings;
pub mod text;
mod video;
