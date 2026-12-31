// SPDX-License-Identifier: GPL-3.0-or-later

//! The headwords of the user's dictionaries: `headwords.idx` is built from the lists that GoldenDict
//! has written, and it says which dictionaries have a word and how they spell it.
//!
//! GoldenDict shows an article only when it is asked for the headword as the dictionary spells it, with
//! all vowel marks and even with invisible characters. With the preferences that the manual set-up guide asks for,
//! it brings both strings into NFC, ignores capitals and drops the punctuation at both ends, but no
//! more (GoldenDict-ng 26.11.3, src/dict/btreeidx.cc, `findArticles`). So a spelling is stored as it
//! is, and found under a key without marks and invisible characters.
//!
//! ```text
//! headwords.idx = MAGIC and five parts, joined as `container.rs` says:
//!                 dictionaries | words.fst | roots.fst | twins.fst | lists
//! dictionaries  = their number | for each: id | name | the numbers of `Counts`
//!               | size of its headword list | when that was changed, in nanoseconds since 1970
//! list          = number of entries | for each: text | number of dictionaries | their places
//! ```
//!
//! The three maps lead from a key to the place where its list begins. The texts of a list are the
//! spellings of a word, the notations of a root, or the keys that share a twin key. A number takes as
//! many bytes as it needs (`push_number`). A text is its length in bytes and its bytes.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::fs;
use std::io::{self, ErrorKind};
use std::iter::Sum;
use std::panic;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fst::{Map, MapBuilder, Streamer};
use memmap2::Mmap;
use unicode_normalization::UnicodeNormalization;

use crate::container::{self, replace_file};
use crate::gd::config::Config;
use crate::gd::dictid::md5_hex;
use crate::gd::hwcache::{self, HwCache};
use crate::text::{self, is_arabic_letter};

/// The name of the file in the data folder.
pub const FILE_NAME: &str = "headwords.idx";

/// To be changed whenever the builder writes something else for the same headwords. The reader refuses
/// a file with another one.
const MAGIC: &[u8; 8] = b"GDARHW02";
const OTHER_VERSION: &str = "headwords.idx was built by another version: run gd-arabic index";
pub(crate) const DAMAGED: &str = "headwords.idx is damaged: run gd-arabic index";

/// The number of characters that a headword may have. GoldenDict cuts the headwords of StarDict and
/// MDX files off there (src/dict/btreeidx.hh, `addWord`), so a longer one is a phrase.
const MAX_LENGTH: usize = 100;

/// A dictionary whose headwords are in the index.
#[derive(Debug, PartialEq)]
pub struct Dictionary {
    pub id: String,
    pub name: String,
    pub counts: Counts,
    /// The size of its headword list, and when that was changed.
    pub size: u64,
    pub modified: SystemTime,
}

/// What the headwords of a dictionary are. Only words and root notations are stored.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub words: u64,
    pub root_notations: u64,
    pub phrases: u64,
    /// Written like a root, but too short or too long for one: `0 أ خ ط ب و ط`.
    pub other: u64,
    /// Without an Arabic letter, or longer than `MAX_LENGTH`.
    pub left_out: u64,
}

impl Counts {
    pub fn total(&self) -> u64 {
        self.words + self.root_notations + self.phrases + self.other + self.left_out
    }
}

impl Sum for Counts {
    fn sum<I: Iterator<Item = Counts>>(counts: I) -> Counts {
        counts.fold(Counts::default(), |sum, counts| Counts {
            words: sum.words + counts.words,
            root_notations: sum.root_notations + counts.root_notations,
            phrases: sum.phrases + counts.phrases,
            other: sum.other + counts.other,
            left_out: sum.left_out + counts.left_out,
        })
    }
}

/// A headword as it is written in the dictionaries.
#[derive(Debug, PartialEq)]
pub struct Spelling<'a> {
    pub text: &'a str,
    /// The dictionaries that have it, by their places in `Headwords::dictionaries`.
    pub dictionaries: Vec<usize>,
}

/// What a headword with an Arabic letter is.
#[derive(Debug, PartialEq)]
enum Kind {
    /// One word, with the key that it is filed under.
    Word(String),
    /// The notation of one or more roots, with the letters of each.
    Roots(Vec<String>),
    Phrase,
    Other,
}

impl Kind {
    fn of(headword: &str) -> Kind {
        let clean = clean(headword);
        if let Some(mut roots) = roots_of_notation(&clean) {
            roots.retain(|root| (2..=5).contains(&root.chars().count()) && is_letters(root));
            if roots.is_empty() {
                Kind::Other
            } else {
                Kind::Roots(roots)
            }
        } else if clean.split_whitespace().count() > 1 {
            Kind::Phrase
        } else {
            Kind::Word(clean)
        }
    }
}

/// The skeleton of a headword without what does not belong to it at both ends: `كتاب` for `(كِتَابٌ)`,
/// and `أحد` for `أَحَد١`. ASCII digits stay, because they are used in the notations of roots, and so
/// does a `b` directly behind a letter or a digit: Lane's dictionary has it like a number (`توىb`).
fn clean(headword: &str) -> String {
    let skeleton = text::skeleton(headword);
    let is_letter_or_digit = |c: char| is_arabic_letter(c) || c.is_ascii_digit();
    let is_cut = |c: char| !is_letter_or_digit(c) && !matches!(c, '|' | '/');
    let start = skeleton.trim_start_matches(is_cut);
    let end = start.trim_end_matches(is_cut).len();
    let has_b = start[..end].ends_with(is_letter_or_digit) && start[end..].starts_with('b');
    start[..end + usize::from(has_b)].to_string()
}

/// The roots that a headword names if it is written like the notation of a root. `None` when it is
/// not. Four ways to write one are known:
///
/// - two spellings of a root with a bar between them: `أتو|أتا`, `آب | أيب |`
/// - a zero and single letters, also for more than one root: `0 ك ت ب`, `0 ب ل و/ ب ل ي`
/// - single letters: `ك ت ب`
/// - a root and a number, where a dictionary has several entries for it: `أبت3`, `توىb`
fn roots_of_notation(clean: &str) -> Option<Vec<String>> {
    if clean.contains('|') {
        let roots = clean.split('|').map(|root| root.trim().to_string());
        return Some(roots.collect());
    }
    if let Some(roots) = clean.strip_prefix("0 ") {
        let roots = roots.replace("/ ", "/");
        return roots.split('/').map(joined_letters).collect();
    }
    if let Some(root) = joined_letters(clean) {
        return Some(vec![root]);
    }
    let root = clean.trim_end_matches(|c: char| c.is_ascii_digit() || c == 'b');
    (root.len() < clean.len() && is_letters(root)).then(|| vec![root.to_string()])
}

/// `كتب` for `ك ت ب`: two or more letters with one space between them. A single letter is a word.
fn joined_letters(spaced: &str) -> Option<String> {
    let letters: Vec<&str> = spaced.split(' ').collect();
    let is_letter = |piece: &&str| piece.chars().count() == 1 && is_letters(piece);
    (letters.len() > 1 && letters.iter().all(is_letter)).then(|| letters.concat())
}

fn is_letters(s: &str) -> bool {
    s.chars().all(is_arabic_letter)
}

/// What a build has done.
#[derive(Debug)]
pub struct Report {
    /// The dictionaries that were read.
    pub dictionaries: Vec<Dictionary>,
    /// The names of the members of the group for which there is no headword list.
    pub without_list: Vec<String>,
    /// The number of keys in the word map, and of the spellings under them.
    pub words: usize,
    pub spellings: usize,
    /// The number of keys in the root map.
    pub roots: usize,
}

/// Builds the file `index` from the headword lists that GoldenDict has written for the dictionaries of
/// a group. After an error an older `index` is still there, unchanged.
pub fn build(
    gd_config: &Path,
    gd_index_dir: &Path,
    group: &str,
    index: &Path,
) -> Result<Report, String> {
    let config = Config::read(gd_config)?;
    let members = config.members(group);
    let members = members.ok_or_else(|| config.no_group(gd_config, group))?;
    let mut builder = Builder::default();
    for member in members {
        let path = hwcache::path(gd_index_dir, &member.id);
        let list = match List::read(&path) {
            Ok(list) => list,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                builder.without_list.push(member.name.clone());
                continue;
            }
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        let cache = HwCache::parse(&list.content)
            .map_err(|error| format!("{} ({}): {error}", path.display(), member.name))?;
        let headwords = cache.iter().map(String::from_utf8_lossy);
        builder.add(&member.id, &member.name, &list, headwords);
    }
    builder.write(index)
}

/// Builds the file `index` from the text files `*.txt` of a folder. Each of them is a dictionary with
/// one headword on each line. The name of the file is its name, and the MD5 of that name its id.
pub fn build_from_lists(folder: &Path, index: &Path) -> Result<Report, String> {
    let cannot_read = |path: &Path, error: io::Error| {
        let path = path.display();
        format!("cannot read {path}: {error}")
    };
    let entries = fs::read_dir(folder).and_then(Iterator::collect::<io::Result<Vec<_>>>);
    let entries = entries.map_err(|error| cannot_read(folder, error))?;
    let mut files: Vec<PathBuf> = entries.iter().map(std::fs::DirEntry::path).collect();
    files.retain(|file| file.extension().is_some_and(|ending| ending == "txt"));
    files.sort();
    if files.is_empty() {
        return Err(format!("there is no .txt file in {}", folder.display()));
    }
    let mut builder = Builder::default();
    for file in files {
        let list = List::read(&file).map_err(|error| cannot_read(&file, error))?;
        let text = str::from_utf8(&list.content)
            .map_err(|_| format!("{} is not written in UTF-8", file.display()))?;
        let name = file.file_name().unwrap_or_default();
        let headwords = text.lines().filter(|line| !line.is_empty());
        builder.add(
            &md5_hex(name.as_encoded_bytes()),
            &name.to_string_lossy(),
            &list,
            headwords.map(Cow::Borrowed),
        );
    }
    builder.write(index)
}

/// A file with headwords.
struct List {
    content: Vec<u8>,
    modified: SystemTime,
}

impl List {
    fn read(path: &Path) -> io::Result<List> {
        Ok(List {
            modified: fs::metadata(path)?.modified()?,
            content: fs::read(path)?,
        })
    }
}

/// What was read so far.
#[derive(Default)]
struct Builder {
    dictionaries: Vec<Dictionary>,
    without_list: Vec<String>,
    /// What the maps are made of: a key, a spelling, and the place of a dictionary that has it.
    words: Vec<(String, String, usize)>,
    roots: Vec<(String, String, usize)>,
}

impl Builder {
    fn add<'a>(
        &mut self,
        id: &str,
        name: &str,
        list: &List,
        headwords: impl Iterator<Item = Cow<'a, str>>,
    ) {
        let place = self.dictionaries.len();
        let mut counts = Counts::default();
        for headword in headwords {
            if !text::has_arabic(&headword) || headword.chars().count() > MAX_LENGTH {
                counts.left_out += 1;
                continue;
            }
            let spelling: String = headword.nfc().collect();
            match Kind::of(&headword) {
                Kind::Word(key) => {
                    counts.words += 1;
                    self.words.push((key, spelling, place));
                }
                Kind::Roots(roots) => {
                    counts.root_notations += 1;
                    let roots = roots.into_iter();
                    self.roots
                        .extend(roots.map(|root| (root, spelling.clone(), place)));
                }
                Kind::Phrase => counts.phrases += 1,
                Kind::Other => counts.other += 1,
            }
        }
        self.dictionaries.push(Dictionary {
            id: id.to_string(),
            name: name.to_string(),
            counts,
            size: list.content.len() as u64,
            modified: list.modified,
        });
    }

    fn write(mut self, index: &Path) -> Result<Report, String> {
        let (file, words, roots) = self
            .compile()
            .map_err(|error| format!("cannot build {FILE_NAME}: {error}"))?;
        replace_file(index, &file)
            .map_err(|error| format!("cannot write {}: {error}", index.display()))?;
        Ok(Report {
            dictionaries: self.dictionaries,
            without_list: self.without_list,
            words: words.keys,
            spellings: words.texts,
            roots: roots.keys,
        })
    }

    /// The content of the file, and the sizes of the word map and of the root map.
    fn compile(&mut self) -> Result<(Vec<u8>, Size, Size), fst::Error> {
        let mut dictionaries = Vec::new();
        push_number(&mut dictionaries, self.dictionaries.len() as u64);
        for dictionary in &self.dictionaries {
            dictionary.write(&mut dictionaries);
        }
        let mut lists = Vec::new();
        let (words, word_size) = compile_map(&mut self.words, &mut lists)?;
        let (roots, root_size) = compile_map(&mut self.roots, &mut lists)?;
        let twins = self.words.iter();
        let twins = twins.map(|(key, _, place)| (text::twin_key(key), key.as_str(), *place));
        let (twins, _) = compile_map(&mut twins.collect(), &mut lists)?;
        let file = container::join(MAGIC, &[dictionaries, words, roots, twins, lists]);
        Ok((file, word_size, root_size))
    }
}

/// How much is in a map: its keys, and the texts in all its lists.
#[derive(Default)]
struct Size {
    keys: usize,
    texts: usize,
}

/// Makes a map of entries of key, text and dictionary, and appends its lists to `lists`. In a list
/// the text that most dictionaries have comes first, and texts with equally many are in byte order.
fn compile_map<K, T>(
    entries: &mut Vec<(K, T, usize)>,
    lists: &mut Vec<u8>,
) -> Result<(Vec<u8>, Size), fst::Error>
where
    K: AsRef<str> + Ord,
    T: AsRef<str> + Ord,
{
    entries.sort_unstable();
    entries.dedup();
    let mut map = MapBuilder::memory();
    let mut size = Size::default();
    for same_key in entries.chunk_by(|a, b| a.0 == b.0) {
        let mut list: Vec<_> = same_key.chunk_by(|a, b| a.1 == b.1).collect();
        // This sort keeps the order of texts that are equal for it.
        list.sort_by_key(|same_text| Reverse(same_text.len()));
        map.insert(same_key[0].0.as_ref(), lists.len() as u64)?;
        push_number(lists, list.len() as u64);
        for same_text in &list {
            push_text(lists, same_text[0].1.as_ref());
            push_number(lists, same_text.len() as u64);
            for (_, _, place) in *same_text {
                push_number(lists, *place as u64);
            }
        }
        size.keys += 1;
        size.texts += list.len();
    }
    Ok((map.into_inner()?, size))
}

/// Appends a number: seven bits in a byte, the lowest first. The highest bit of a byte says that one
/// more follows.
fn push_number(out: &mut Vec<u8>, mut number: u64) {
    while number >= 0x80 {
        out.push(number as u8 | 0x80);
        number >>= 7;
    }
    out.push(number as u8);
}

fn push_text(out: &mut Vec<u8>, text: &str) {
    push_number(out, text.len() as u64);
    out.extend(text.as_bytes());
}

/// Reads what `push_number` and `push_text` have written. `None` means that they cannot have written
/// these bytes, so the file is damaged.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, length: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(bytes)
    }

    fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..u64::BITS).step_by(7) {
            let byte = self.bytes(1)?[0];
            number |= u64::from(byte & 0x7F) << shift;
            if byte < 0x80 {
                return Some(number);
            }
        }
        None
    }

    fn text(&mut self) -> Option<&'a str> {
        let length = self.number()? as usize;
        str::from_utf8(self.bytes(length)?).ok()
    }
}

impl Dictionary {
    fn write(&self, out: &mut Vec<u8>) {
        push_text(out, &self.id);
        push_text(out, &self.name);
        let counts = &self.counts;
        let modified = self.modified.duration_since(UNIX_EPOCH);
        for number in [
            counts.words,
            counts.root_notations,
            counts.phrases,
            counts.other,
            counts.left_out,
            self.size,
            modified.unwrap_or_default().as_nanos() as u64,
        ] {
            push_number(out, number);
        }
    }

    /// The fields are read in the order in which they stand here, which is that of `write`.
    fn read(from: &mut Reader) -> Option<Dictionary> {
        Some(Dictionary {
            id: from.text()?.to_string(),
            name: from.text()?.to_string(),
            counts: Counts {
                words: from.number()?,
                root_notations: from.number()?,
                phrases: from.number()?,
                other: from.number()?,
                left_out: from.number()?,
            },
            size: from.number()?,
            modified: UNIX_EPOCH + Duration::from_nanos(from.number()?),
        })
    }
}

/// The opened `headwords.idx`.
///
/// A lookup has no time to test every byte of the file. So damage is noticed only where it is read, if at
/// all: a function then panics with the message `DAMAGED`, which the lookup shows in its page, or its
/// answer is wrong. A command calls `verify` first and ends with the message as its error.
pub struct Headwords {
    file: Mmap,
}

impl Headwords {
    /// Opens the file and checks that it was built by this version of the program and that nothing of
    /// it is missing.
    pub fn open(path: &Path) -> Result<Headwords, String> {
        let file = container::map(path).map_err(|error| {
            let path = path.display();
            format!("cannot read {path}: {error}; run gd-arabic index")
        })?;
        Index::new(&file)?;
        Ok(Headwords { file })
    }

    fn index(&self) -> Index<'_> {
        Index::new(&self.file).expect("`open` has checked the file")
    }

    /// Reads the whole file and gives damage as an error. After that none of the other functions panics.
    /// Only the maps have a checksum, so a wrong letter in a spelling or in a name is not noticed.
    pub fn verify(&self) -> Result<(), String> {
        let index = self.index();
        let number = index.table().ok_or(DAMAGED)?.len();
        for map in [&index.words, &index.roots, &index.twins] {
            map.as_fst().verify().map_err(|_| DAMAGED)?;
            let mut entries = map.stream();
            while let Some((_, start)) = entries.next() {
                let list = index.list_at(start).ok_or(DAMAGED)?;
                let mut places = list.iter().flat_map(|spelling| &spelling.dictionaries);
                if places.any(|&place| place >= number) {
                    return Err(DAMAGED.to_string());
                }
            }
        }
        Ok(())
    }

    /// The dictionaries that were read, in the order of the group.
    pub fn dictionaries(&self) -> Vec<Dictionary> {
        self.index().table().expect(DAMAGED)
    }

    /// How the dictionaries spell the word with this key, which is a skeleton (`text::skeleton`). The
    /// spelling that most dictionaries have comes first, and equally frequent ones are in byte order.
    pub fn spellings(&self, key: &str) -> Vec<Spelling<'_>> {
        let index = self.index();
        index.list(&index.words, key)
    }

    /// The headwords that write a root with spaces, with a bar or with a number, in the same order. The
    /// root is given as its letters: `كتب` finds `0 ك ت ب`.
    pub fn root_notations(&self, letters: &str) -> Vec<Spelling<'_>> {
        let index = self.index();
        index.list(&index.roots, letters)
    }

    /// The keys that are another way to write this one: those with the same `text::twin_key` that some
    /// dictionary has which does not have this key. The key that most dictionaries have comes first.
    ///
    /// A dictionary that has both keys takes them for two words, as with على and علي. One that has only
    /// the other key may write this word so.
    pub fn twins(&self, key: &str) -> Vec<&str> {
        let index = self.index();
        let keys = index.list(&index.twins, &text::twin_key(key));
        let own = keys.iter().find(|other| other.text == key);
        let has_key = |place: &usize| own.is_some_and(|own| own.dictionaries.contains(place));
        // This leaves out `key` itself as well.
        let twins = keys
            .iter()
            .filter(|other| !other.dictionaries.iter().all(has_key));
        twins.map(|twin| twin.text).collect()
    }

    /// Whether a dictionary can answer a link to the dictionary form with this key, if need be by one
    /// of the other spellings that the link table gives GoldenDict for it.
    pub fn has_content(&self, key: &str) -> bool {
        let index = self.index();
        list_start(&index.words, key).is_some()
            || list_start(&index.roots, key).is_some()
            || !self.twins(key).is_empty()
    }

    /// The key to link to for a string that is no dictionary form: itself if a dictionary has it, else
    /// its first twin. The link table knows nothing of such a string, so it has to be one that a
    /// dictionary has.
    pub fn stored_key<'a>(&'a self, key: &'a str) -> Option<&'a str> {
        if self.dict_count(key) > 0 {
            Some(key)
        } else {
            self.twins(key).into_iter().next()
        }
    }

    /// How many dictionaries have this key as a word or as a root.
    pub fn dict_count(&self, key: &str) -> usize {
        let headwords = self.spellings(key).into_iter();
        let headwords = headwords.chain(self.root_notations(key));
        let mut places: Vec<usize> = headwords.flat_map(|h| h.dictionaries).collect();
        places.sort_unstable();
        places.dedup();
        places.len()
    }

    /// The keys of all words, in byte order.
    pub fn word_keys(&self) -> Vec<String> {
        keys(&self.index().words)
    }

    /// The letters of all roots that have a notation, in byte order.
    pub fn root_keys(&self) -> Vec<String> {
        keys(&self.index().roots)
    }
}

/// The parts of the file. Everything in it borrows from the map.
struct Index<'a> {
    dictionaries: &'a [u8],
    words: Map<&'a [u8]>,
    roots: Map<&'a [u8]>,
    twins: Map<&'a [u8]>,
    lists: &'a [u8],
}

impl<'a> Index<'a> {
    fn new(file: &'a [u8]) -> Result<Index<'a>, String> {
        let [dictionaries, words, roots, twins, lists] =
            container::parts(file, MAGIC, OTHER_VERSION, DAMAGED)?;
        let map = |bytes: &'a [u8]| Map::new(bytes).map_err(|_| DAMAGED);
        Ok(Index {
            dictionaries,
            words: map(words)?,
            roots: map(roots)?,
            twins: map(twins)?,
            lists,
        })
    }

    /// The table of the dictionaries, `None` when it is damaged. No memory is reserved for the number that
    /// it begins with: a wrong one can be so large that the program would be aborted.
    fn table(&self) -> Option<Vec<Dictionary>> {
        let mut table = Reader(self.dictionaries);
        let mut dictionaries = Vec::new();
        for _ in 0..table.number()? {
            dictionaries.push(Dictionary::read(&mut table)?);
        }
        Some(dictionaries)
    }

    /// The list of a key in one of the three maps. Empty when the map does not have the key.
    fn list(&self, map: &Map<&'a [u8]>, key: &str) -> Vec<Spelling<'a>> {
        match list_start(map, key) {
            Some(start) => self.list_at(start).expect(DAMAGED),
            None => Vec::new(),
        }
    }

    /// The list that begins at this place, `None` when it is damaged. No list is empty, and every text
    /// has a dictionary, so a zero in the place of a number is damage as well.
    fn list_at(&self, start: u64) -> Option<Vec<Spelling<'a>>> {
        let mut lists = Reader(self.lists.get(start as usize..)?);
        let mut list = Vec::new();
        for _ in 0..lists.number()? {
            let text = lists.text()?;
            let mut dictionaries = Vec::new();
            for _ in 0..lists.number()? {
                dictionaries.push(lists.number()? as usize);
            }
            if dictionaries.is_empty() {
                return None;
            }
            list.push(Spelling { text, dictionaries });
        }
        (!list.is_empty()).then_some(list)
    }
}

/// Where the list of a key begins, `None` when the map does not have the key. `fst` does not test the
/// bytes that it reads: a wrong one can make it panic, and its own text would not say what to do.
fn list_start(map: &Map<&[u8]>, key: &str) -> Option<u64> {
    panic::catch_unwind(|| map.get(key)).unwrap_or_else(|_| panic!("{DAMAGED}"))
}

/// All keys of a map, in byte order. The checksum comes first, because with a wrong byte `fst` can also
/// give wrong keys. Testing it takes much less time than reading the keys.
fn keys(map: &Map<&[u8]>) -> Vec<String> {
    assert!(map.as_fst().verify().is_ok(), "{DAMAGED}");
    map.stream().into_str_keys().expect(DAMAGED)
}

#[cfg(test)]
impl Headwords {
    /// The index of dictionaries with these headwords.
    pub(crate) fn of(dictionaries: &[&[&str]]) -> Headwords {
        let folder = tempfile::tempdir().unwrap();
        for (number, headwords) in dictionaries.iter().enumerate() {
            let list = folder.path().join(format!("{number}.txt"));
            fs::write(list, headwords.join("\n")).unwrap();
        }
        let file = folder.path().join(FILE_NAME);
        build_from_lists(folder.path(), &file).unwrap();
        // The map stays valid when the folder is removed at the end of this function.
        Headwords::open(&file).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(key: &str) -> Kind {
        Kind::Word(key.to_string())
    }

    fn roots<const N: usize>(roots: [&str; N]) -> Kind {
        Kind::Roots(roots.map(String::from).to_vec())
    }

    #[test]
    fn a_word_is_filed_under_its_skeleton_without_what_stands_around_it() {
        for headword in [
            "كتاب",
            "كِتَاب",
            "كِتَابٌ",
            "كتاب.",
            "(كتاب)",
            "«كِتاب»، ",
            "كـتاب",
            "كتا\u{200F}ب",
            "كتاب \u{200F}",
            "ﻛﺘﺎﺏ",
            "book كتاب",
            "كتاب book",
            "كتاب٢",
            "٢ كتاب",
            "كتاب^",
            "b كتاب b",
        ] {
            assert_eq!(Kind::of(headword), word("كتاب"), "{headword}");
        }
        assert_eq!(Kind::of("أَحَد١"), word("أحد"));
        // No letter is changed, and nothing inside the word is dropped.
        for key in [
            "أكل",
            "اكل",
            "على",
            "علي",
            "علی",
            "مسئول",
            "ج.م.ع",
            "3كتاب",
            "ك",
        ] {
            assert_eq!(Kind::of(key), word(key), "{key}");
        }
        assert_eq!(Kind::of("ج.م.ع."), word("ج.م.ع"));
        // A `b` at the end stays only directly behind a letter or a digit.
        assert_eq!(Kind::of("ج.م3b"), word("ج.م3b"));
        assert_eq!(Kind::of("كتاب/b"), word("كتاب/"));
    }

    #[test]
    fn a_notation_is_filed_under_each_root_that_it_names() {
        for (headword, expected) in [
            ("أتو|أتا", roots(["أتو", "أتا"])),
            ("آب | أيب |", roots(["آب", "أيب"])),
            ("كتب|", roots(["كتب"])),
            // A part with another number of letters does not count, nor does one with something else in it.
            ("أتو|أ|أحبوشة|أ ت|ab", roots(["أتو"])),
            ("0 ك ت ب", roots(["كتب"])),
            ("0 كَ تَ بَ", roots(["كتب"])),
            ("0 ب ل و/ ب ل ي", roots(["بلو", "بلي"])),
            ("0 ب ل و/ب ل ي", roots(["بلو", "بلي"])),
            ("0 أ خ ط ب و ط/ ب ل ي", roots(["بلي"])),
            ("ك ت ب", roots(["كتب"])),
            ("د د", roots(["دد"])),
            ("إ ب ر ي ق", roots(["إبريق"])),
            ("(ك ت ب)", roots(["كتب"])),
            ("أبت3", roots(["أبت"])),
            ("أبت12", roots(["أبت"])),
            ("توىb", roots(["توى"])),
            ("توى3b", roots(["توى"])),
            ("توىb.", roots(["توى"])),
        ] {
            assert_eq!(Kind::of(headword), expected, "{headword}");
        }
        for headword in [
            "0 أ خ ط ب و ط",
            "أ خ ط ب و ط",
            "أ123",
            "استعمال2",
            "أ|ب",
            "أحبوشة|أحبوشات",
        ] {
            assert_eq!(Kind::of(headword), Kind::Other, "{headword}");
        }
    }

    #[test]
    fn everything_else_with_a_space_in_it_is_a_phrase() {
        for headword in [
            "على كل حال",
            "كتاب\u{A0}كبير",
            "كتاب\tكبير",
            "كتاب 2",
            // Nearly a root: two spaces, no space, another digit, a slash without the zero, a word.
            "ك  ت ب",
            "0  ك ت ب",
            "0 كتب",
            "0 ك ت ب/",
            "0 ك ت ب/ كتب",
            "1 ك ت ب",
            "ب ل و/ ب ل ي",
            "ك ت بي",
        ] {
            assert_eq!(Kind::of(headword), Kind::Phrase, "{headword}");
        }
    }

    #[test]
    fn numbers_and_texts_are_read_as_they_were_written() {
        let numbers = [0, 1, 127, 128, 16_383, 16_384, u64::MAX - 1, u64::MAX];
        let texts = ["", "كتاب", &"ك".repeat(100)];
        let mut bytes = Vec::new();
        for number in numbers {
            push_number(&mut bytes, number);
        }
        for text in texts {
            push_text(&mut bytes, text);
        }
        let mut reader = Reader(&bytes);
        assert_eq!(numbers.map(|_| reader.number()), numbers.map(Some));
        assert_eq!(texts.map(|_| reader.text()), texts.map(Some));
        assert_eq!(reader.0, [0; 0]);

        let mut bytes = Vec::new();
        push_number(&mut bytes, 127);
        assert_eq!(bytes.len(), 1);
        push_number(&mut bytes, 128);
        assert_eq!(bytes.len(), 3);
    }

    #[test]
    fn damaged_bytes_give_nothing() {
        assert_eq!(Reader(b"\x02ab").text(), Some("ab"));
        for bytes in [
            &b""[..],
            // Longer than what follows, no UTF-8, a number without an end, one with too many bytes.
            b"\x03ab",
            b"\x01\xFF",
            b"\x80",
            &[0xFF; 20],
        ] {
            assert_eq!(Reader(bytes).text(), None, "{bytes:?}");
        }
        assert_eq!(Reader(b"\x80").number(), None);
        assert_eq!(Reader(&[0xFF; 20]).number(), None);
    }
}
