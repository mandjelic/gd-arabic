// SPDX-License-Identifier: GPL-3.0-or-later

//! The headword lists that GoldenDict keeps beside the indexes of its dictionaries: one file for each
//! dictionary, whatever format the dictionary has (GoldenDict-ng 26.11.3, src/headwordscache.hh).
//!
//! ```text
//! file = MAGIC | version: u32 | number of headwords: u32 | where the table begins: u32
//!      | the headwords in UTF-8, each followed by a NUL byte
//!      | the table: for each headword where it begins, a u32 that counts from the end of the header
//! ```
//!
//! All integers are little-endian. The headwords are sorted as GoldenDict compares them, without
//! regard to capitals, and not by their bytes. So the table cannot be searched by bytes.

use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"GDBTHDW0";
const FILE_VERSION: u32 = 3;
const HEADER_SIZE: usize = 20;

const DAMAGED: &str =
    "this headword list is damaged: start GoldenDict once and let it write the list again";

/// The headword list of the dictionary with this id.
pub fn path(index_dir: &Path, id: &str) -> PathBuf {
    index_dir.join(format!("{id}_HW_x"))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

/// The content of a headword list.
pub struct HwCache<'a> {
    data: &'a [u8],
    count: usize,
    /// Where the table begins.
    table: usize,
}

impl<'a> HwCache<'a> {
    /// Refuses the files that GoldenDict refuses as well (src/headwordscache.cc). It writes such a
    /// file again when it starts.
    pub fn parse(data: &'a [u8]) -> Result<HwCache<'a>, String> {
        if data.len() < HEADER_SIZE || &data[..8] != MAGIC {
            return Err(DAMAGED.to_string());
        }
        let version = u32_at(data, 8);
        if version != FILE_VERSION {
            return Err(format!(
                "this headword list has version {version}, but gd-arabic can only read version \
                 {FILE_VERSION}"
            ));
        }
        let (count, table) = (u32_at(data, 12) as usize, u32_at(data, 16) as usize);
        if table < HEADER_SIZE || table + 4 * count > data.len() {
            return Err(DAMAGED.to_string());
        }
        Ok(HwCache { data, count, table })
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    /// The headword in this row of the table.
    pub fn at(&self, row: usize) -> Option<&'a [u8]> {
        if row >= self.count {
            return None;
        }
        let start = HEADER_SIZE + u32_at(self.data, self.table + 4 * row) as usize;
        if start >= self.table {
            return None;
        }
        let rest = &self.data[start..self.table];
        rest.split(|&byte| byte == 0).next()
    }

    pub fn iter(&self) -> impl Iterator<Item = &'a [u8]> + '_ {
        (0..self.count).filter_map(|row| self.at(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::headword_list;

    fn headwords(data: &[u8]) -> Vec<&str> {
        let cache = HwCache::parse(data).unwrap();
        cache.iter().map(|h| str::from_utf8(h).unwrap()).collect()
    }

    fn error(data: &[u8]) -> String {
        HwCache::parse(data).err().expect("an error")
    }

    #[test]
    fn a_list_is_read_in_the_order_of_its_table() {
        // GoldenDict has written a file of 79 bytes for a dictionary with these headwords.
        let words = ["bjj", "bjjs", "jjj", "部件检索", "部件檢索"];
        let mut data = headword_list(&words);
        assert_eq!(data.len(), 79);
        assert_eq!(headwords(&data), words);

        // The first and the last entry of the table exchanged.
        let table = data.len() - 20;
        let (first, last) = (data[table..table + 4].to_vec(), data[75..].to_vec());
        data[table..table + 4].copy_from_slice(&last);
        data[75..].copy_from_slice(&first);
        let exchanged = ["部件檢索", "bjjs", "jjj", "部件检索", "bjj"];
        assert_eq!(headwords(&data), exchanged);

        let cache = HwCache::parse(&data).unwrap();
        assert_eq!(cache.at(1), Some(&b"bjjs"[..]));
        assert_eq!(cache.at(5), None);
    }

    #[test]
    fn a_list_without_headwords() {
        assert_eq!(headwords(&headword_list(&[])), [""; 0]);
    }

    #[test]
    fn a_file_that_goldendict_would_refuse_is_refused() {
        let data = headword_list(&["كتاب", "مكتبة"]);
        let changed = |at: usize, value: u32| {
            let mut changed = data.clone();
            changed[at..at + 4].copy_from_slice(&value.to_le_bytes());
            changed
        };
        // Cut off at every possible place.
        for length in 0..data.len() {
            assert_eq!(error(&data[..length]), DAMAGED, "length {length}");
        }
        assert_eq!(error(&changed(0, 0)), DAMAGED);
        for version in [2, 4] {
            let message = error(&changed(8, version));
            assert!(
                message.contains(&format!("version {version},")),
                "{message}"
            );
        }
        // One headword more than the table has.
        assert_eq!(error(&changed(12, 3)), DAMAGED);
        // A table that begins inside the header.
        assert_eq!(error(&changed(16, 19)), DAMAGED);
        assert_eq!(error(&changed(16, u32::MAX)), DAMAGED);
    }

    #[test]
    fn a_row_that_leads_out_of_the_headwords_is_left_out() {
        let mut data = headword_list(&["كتاب", "مكتبة"]);
        let row = data.len() - 8;
        // To the start of the table, out of the file, and out of any file.
        for start in [row - HEADER_SIZE, data.len(), u32::MAX as usize] {
            let start = start as u32;
            data[row..row + 4].copy_from_slice(&start.to_le_bytes());
            assert_eq!(headwords(&data), ["مكتبة"]);
        }
    }
}
