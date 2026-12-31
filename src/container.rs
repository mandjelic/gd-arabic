// SPDX-License-Identifier: GPL-3.0-or-later

//! What `morph.idx` and `headwords.idx` have in common: one file made of several parts, written in
//! one go, and used in place by a reader that maps it.
//!
//! ```text
//! file = magic: 8 bytes | the lengths of the parts: a little-endian u64 for each
//!      | the parts, each filled up to a multiple of 8 bytes
//! ```

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use memmap2::Mmap;
use tempfile::NamedTempFile;

pub fn join(magic: &[u8; 8], parts: &[Vec<u8>]) -> Vec<u8> {
    let mut file = magic.to_vec();
    for part in parts {
        file.extend((part.len() as u64).to_le_bytes());
    }
    for part in parts {
        file.extend(part);
        file.resize(file.len().next_multiple_of(8), 0);
    }
    file
}

/// The parts of a file. The error is `other_version` when the file begins with another magic, and
/// `damaged` when something of it is missing or something else follows it.
pub fn parts<'a, const N: usize>(
    file: &'a [u8],
    magic: &[u8; 8],
    other_version: &'static str,
    damaged: &'static str,
) -> Result<[&'a [u8]; N], &'static str> {
    match file.get(..8) {
        Some(start) if start == magic => {}
        Some(_) => return Err(other_version),
        None => return Err(damaged),
    }
    let mut parts = [&file[..0]; N];
    let mut start = 8 + 8 * N;
    if file.len() < start {
        return Err(damaged);
    }
    for (i, part) in parts.iter_mut().enumerate() {
        let end = start.checked_add(u64_at(file, 8 + 8 * i));
        *part = end.and_then(|end| file.get(start..end)).ok_or(damaged)?;
        start = (start + part.len()).next_multiple_of(8);
    }
    if start != file.len() {
        return Err(damaged);
    }
    Ok(parts)
}

pub fn u64_at(bytes: &[u8], at: usize) -> usize {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes")) as usize
}

/// Maps a file that was written with `replace_file`.
pub fn map(path: &Path) -> io::Result<Mmap> {
    let file = File::open(path)?;
    // SAFETY: the map is only read, and the file does not change under it, because `replace_file`
    // renames a new file over the old one and never writes into it.
    unsafe { Mmap::map(&file) }
}

/// A private file in this folder with this content, safely on the disk. The caller gives it its name with
/// `persist`; until then it goes away by itself.
pub(crate) fn temporary(folder: &Path, content: &[u8]) -> io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(folder)?;
    file.write_all(content)?;
    file.as_file().sync_all()?;
    Ok(file)
}

/// The digest of a file as programs usually write it: two small hexadecimal digits for each byte.
pub(crate) fn hex(digest: &[u8]) -> String {
    let mut text = String::with_capacity(2 * digest.len());
    for byte in digest {
        // Writing into a string cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// Writes the file under another name in the same folder and then renames it. So a lookup sees the
/// old file or the new one, never a part of it, and after an error the old one is still there. The
/// folder is made when it is missing.
pub fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let written = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(content)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        // When this fails too, there is nothing more to be done about it.
        let _ = fs::remove_file(&temporary);
    }
    written
}
