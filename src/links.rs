// SPDX-License-Identifier: GPL-3.0-or-later

//! The link table. A link looks up the dictionary form without vowel marks, but many dictionaries do
//! not have that string: they write the word with its marks or with its hamza on another letter, or they
//! have only its root. The table tells GoldenDict what to look up together with a word.
//!
//! It is a pair of files in the format of the spelling checker Hunspell (`man 5 hunspell`). GoldenDict
//! calls such a pair a morphology dictionary. It has no articles, but GoldenDict asks it for other forms
//! of a word and looks these up in every dictionary of the group (GoldenDict-ng 26.11.3,
//! src/dict/hunspell.cc).
//!
//! ```text
//! 3                       the number of lines that follow
//! كتاب/!                  a key, which is one of its own values
//! كتاب/!<TAB>st:كِتَاب      another value of the key
//! كتاب/!<TAB>st:كتب،      and one more
//! ```

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::iter;
use std::path::Path;

use crate::container::replace_file;
use crate::headwords::{Dictionary, Headwords};
use crate::morph::{lemma_key, Lexeme, Morph};
use crate::roots::candidates;
use crate::text;

/// The folder of the two files in the data folder.
pub const FOLDER: &str = "hunspell";

/// The names of the two files.
pub const AFF_FILE: &str = "ar_GDARABIC.aff";
pub const DIC_FILE: &str = "ar_GDARABIC.dic";
pub(crate) const FILES: [&str; 2] = [AFF_FILE, DIC_FILE];

/// The name without an ending. The settings of GoldenDict list the pair under it when it is switched on.
pub const NAME: &str = "ar_GDARABIC";

/// The name that GoldenDict makes out of it and shows.
pub(crate) const TITLE: &str = "Arabic (GDARABIC) Morphology";

/// Arabic comma, written behind a root. The dictionaries find the root all the same, because GoldenDict
/// drops punctuation at both ends of a word as long as its preference "ignore punctuation" is on. But a
/// root with a comma is no key. Without the comma GoldenDict would go on to the values of the key `كتب`,
/// and those belong to other words with this root.
const COMMA: char = '\u{060C}';

/// How many times GoldenDict asks the table: first for the word, then for the values that it has got the
/// time before (`collectWordForms`).
const ROUNDS: usize = 4;

/// A StarDict dictionary looks up none of the values when there are 100 or more
/// (src/dict/stardict.cc). GoldenDict adds what other morphology dictionaries of the group give, so the
/// table stays below that number.
const LIMIT: usize = 90;

/// What a value is. The values of a key are written in this order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The key as a dictionary spells it: with vowel marks, with a full stop, with an invisible character.
    Spelling,
    /// The same word with other letters (`Headwords::twins`).
    Twin,
    /// A root of the word, with a comma.
    Root,
    /// A headword that writes such a root with spaces, with a bar or with a number: `0 ك ت ب`.
    RootNotation,
    /// A verb with the pronoun `ه`.
    VerbWithObject,
}

/// The kinds in the order of their importance. A key with too many values loses the last ones first.
const BY_IMPORTANCE: [Kind; 5] = [
    Kind::Spelling,
    Kind::Root,
    Kind::RootNotation,
    Kind::VerbWithObject,
    Kind::Twin,
];

#[derive(Debug, PartialEq)]
struct Line {
    kind: Kind,
    value: String,
}

/// The link table, and what could not become a part of it.
#[derive(Debug, Default)]
pub struct Table {
    /// The keys with their lines. The line that makes a key one of its own values is not in the list,
    /// because every key has it.
    keys: BTreeMap<String, Vec<Line>>,
    /// The number of keys that the file format cannot carry.
    pub keys_left_out: usize,
    /// The values that it cannot carry, each with its key in front.
    pub values_left_out: Vec<(String, String)>,
    /// The keys that had too many values, with the number of lines that they have lost.
    pub cut: Vec<(String, usize)>,
}

/// Whether the setting `lane_dictionary` means this dictionary. Every name contains an empty string, but
/// an empty setting says that there is no such dictionary.
pub fn is_lane(dictionary: &Dictionary, setting: &str) -> bool {
    !setting.is_empty() && (dictionary.name.contains(setting) || dictionary.id == setting)
}

/// Makes the table out of the two indexes. `include_root` says whether a word brings the entries of its
/// root as well, and `lane_dictionary` which dictionary files a verb under "verb + ه".
pub fn build(
    morph: &Morph,
    headwords: &Headwords,
    include_root: bool,
    lane_dictionary: &str,
) -> Table {
    let dictionaries = headwords.dictionaries();
    let is_in_lane = |word: &str| {
        let spellings = headwords.spellings(word).into_iter();
        let mut places = spellings
            .filter(|spelling| spelling.text == word)
            .flat_map(|spelling| spelling.dictionaries);
        places.any(|place| is_lane(&dictionaries[place], lane_dictionary))
    };
    let lemmas = lemmas(morph, headwords, include_root);
    let mut keys = headwords.word_keys();
    keys.extend(headwords.root_keys());
    keys.extend(lemmas.keys().cloned());
    keys.sort_unstable();
    keys.dedup();

    let mut table = Table::default();
    for key in keys {
        let lemma = lemmas.get(&key);
        let mut values: Vec<(Kind, String)> = Vec::new();
        let mut add = |kind, value: &str| values.push((kind, value.to_string()));
        let spellings = headwords.spellings(&key);
        for spelling in &spellings {
            add(Kind::Spelling, spelling.text);
        }
        // Only a word has twins. Some keys are nothing but the letters of a root.
        if lemma.is_some() || !spellings.is_empty() {
            for twin in headwords.twins(&key) {
                add(Kind::Twin, twin);
            }
        }
        let roots = lemma.map_or(&[][..], |lemma| &lemma.roots);
        for root in roots {
            add(Kind::Root, &format!("{root}{COMMA}"));
        }
        for root in roots.iter().chain([&key]) {
            for notation in headwords.root_notations(root) {
                add(Kind::RootNotation, notation.text);
            }
        }
        if lemma.is_some_and(|lemma| lemma.is_verb) {
            let with_object = format!("{key}ه");
            if is_in_lane(&with_object) {
                add(Kind::VerbWithObject, &with_object);
            }
        }
        let is_link = lemma.is_some() && headwords.has_content(&key);
        table.add(key, values, is_link);
    }
    table.keep_below_limit();
    table
}

/// What the table has to know about a dictionary form.
#[derive(Default)]
struct Lemma {
    /// The roots that it brings, in all their spellings. A root that is spelled like the dictionary form
    /// is not among them: a verb such as `كتب` is found without it.
    roots: Vec<String>,
    // Hunspell cannot tell which vowelled reading led to this unvowelled key.
    conflicting_roots: bool,
    is_verb: bool,
}

/// The dictionary forms of the database under the keys that links look up. Several lexemes can have the
/// same key.
fn lemmas(morph: &Morph, headwords: &Headwords, include_root: bool) -> BTreeMap<String, Lemma> {
    let mut lemmas: BTreeMap<String, Lemma> = BTreeMap::new();
    for lexeme in morph.lexemes() {
        let key = lemma_key(lexeme.lemma);
        let lemma = lemmas.entry(key.clone()).or_default();
        lemma.is_verb |= lexeme.pos == "verb";
        if !include_root || lemma.conflicting_roots {
            continue;
        }
        let mut roots = linked_roots(&lexeme, headwords);
        if roots.is_empty() {
            continue;
        }
        if headwords.has_content(&key) {
            // When a dictionary can answer the lemma directly, only expand a root common to
            // its readings. The individual readings keep their own clickable roots in the panel.
            if !lemma.roots.is_empty() && lemma.roots != roots {
                lemma.roots.clear();
                lemma.conflicting_roots = true;
            } else {
                lemma.roots = roots;
            }
        } else {
            // In a root-only collection these links can be the only way to reach an article.
            lemma.roots.append(&mut roots);
        }
    }
    for (key, lemma) in &mut lemmas {
        lemma.roots.retain(|root| root != key);
    }
    lemmas
}

/// The roots that a lexeme brings, in all their spellings. The first candidate is the right root for most
/// words. But dictionaries do not agree whether a root ends in و or in ي, so the second candidate is
/// taken as well when the last letter is hidden and no other one: `دع#|WYH`.
fn linked_roots(lexeme: &Lexeme, headwords: &Headwords) -> Vec<String> {
    let letters = lexeme.rootinfo.split('|').next().unwrap_or_default();
    let first_hidden = letters.find('#');
    let only_last_is_hidden = first_hidden.is_some_and(|at| at + 1 == letters.len());
    let mut roots = candidates(lexeme.rootinfo, lexeme.pos, headwords);
    roots.truncate(1 + usize::from(only_last_is_hidden));
    roots.concat()
}

/// The characters that Hunspell drops from a word before it looks for the key, so that `كِتَابٌ` finds the
/// values of `كتاب`. They are the characters that `text::skeleton` drops. Hunspell knows only
/// characters below U+10000.
fn is_ignored(c: char) -> bool {
    c < '\u{10000}' && (text::is_mark(c) || text::is_tatweel(c) || text::is_invisible(c))
}

/// Whether GoldenDict can ask for this key. A `/` ends a key in the file, a word with white space in it is
/// a phrase for GoldenDict, and Hunspell would find the key without the characters that it drops.
fn can_be_key(key: &str) -> bool {
    let is_one_piece = key.split_whitespace().eq([key]);
    is_one_piece && !key.contains(|c| c == '/' || is_ignored(c))
}

/// Whether GoldenDict reads this value as it is written. It cuts a line at a `#`, and the value ends in
/// front of a space when the next field seems to begin there: with `-`, with `+`, or with a name of two
/// characters and a colon, such as `po:` (the pattern `cutStem` in src/dict/hunspell.cc).
fn can_be_value(value: &str) -> bool {
    let is_in_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let is_field = |part: &str| match part.as_bytes() {
        [b'-' | b'+', ..] => true,
        [first, second, b':', ..] => is_in_name(first) && is_in_name(second),
        _ => false,
    };
    !value.contains(['#', '\t', '\n', '\r'])
        && !value.contains("  ")
        && !value.split(' ').skip(1).any(is_field)
}

impl Table {
    /// Adds a key. A value that comes twice is written once. A key without another value than itself is
    /// left out, unless a link can lead to it.
    fn add(&mut self, key: String, values: Vec<(Kind, String)>, is_link: bool) {
        let mut lines: Vec<Line> = Vec::new();
        let mut left_out: Vec<String> = Vec::new();
        for (kind, value) in values {
            if value == key || lines.iter().any(|line| line.value == value) {
                continue;
            }
            if can_be_value(&value) {
                lines.push(Line { kind, value });
            } else if !left_out.contains(&value) {
                left_out.push(value);
            }
        }
        let is_needed = is_link || !lines.is_empty();
        if is_needed && !can_be_key(&key) {
            self.keys_left_out += 1;
            return;
        }
        let left_out = left_out.into_iter().map(|value| (key.clone(), value));
        self.values_left_out.extend(left_out);
        if is_needed {
            self.keys.insert(key, lines);
        }
    }

    /// The values of a string: those of its skeleton, if that is a key.
    fn values(&self, word: &str) -> impl Iterator<Item = &str> {
        let found = self.keys.get_key_value(&text::skeleton(word));
        found.into_iter().flat_map(|(key, lines)| {
            let others = lines.iter().map(|line| line.value.as_str());
            iter::once(key.as_str()).chain(others)
        })
    }

    /// What GoldenDict looks up together with this word.
    fn collect<'a>(&'a self, word: &'a str) -> Vec<&'a str> {
        let mut seen = HashSet::from([word]);
        let mut collected = Vec::new();
        let mut last = vec![word];
        for _ in 0..ROUNDS {
            let values = last.iter().flat_map(|word| self.values(word));
            last = values.filter(|value| seen.insert(value)).collect();
            collected.extend(&last);
        }
        collected
    }

    /// Takes lines away from the keys for which GoldenDict would collect too many values. That can only
    /// shorten what it collects for other keys, so it is enough to look at every key once.
    fn keep_below_limit(&mut self) {
        let keys: Vec<String> = self.keys.keys().cloned().collect();
        for key in keys {
            let mut lost = 0;
            // Every line brings at least its own value. So with that many lines there is no need to count
            // the values, which takes much longer.
            while self.keys[&key].len() >= LIMIT || self.collect(&key).len() >= LIMIT {
                let lines = self.keys.get_mut(&key).expect("it is one of the keys");
                let last_of = |&kind| lines.iter().rposition(|line| line.kind == kind);
                if let Some(last) = BY_IMPORTANCE.iter().rev().find_map(last_of) {
                    lines.remove(last);
                    lost += 1;
                }
            }
            if lost > 0 {
                self.cut.push((key, lost));
            }
        }
    }

    /// The number of keys. Each has a line that makes it one of its own values.
    pub fn number_of_keys(&self) -> usize {
        self.keys.len()
    }

    /// The number of lines with a value of this kind.
    pub fn number_of(&self, kind: Kind) -> usize {
        let lines = self.keys.values().flatten();
        lines.filter(|line| line.kind == kind).count()
    }

    /// The number of all lines.
    pub fn number_of_lines(&self) -> usize {
        self.keys.len() + self.keys.values().map(Vec::len).sum::<usize>()
    }

    /// The keys with the most lines, each with the number of its lines and the number of values that
    /// GoldenDict collects for it.
    pub fn longest(&self, number: usize) -> Vec<(&str, usize, usize)> {
        let keys = self.keys.iter();
        let mut keys: Vec<_> = keys.map(|(key, lines)| (key, 1 + lines.len())).collect();
        // This sort leaves keys with equally many lines in the order of their bytes.
        keys.sort_by_key(|&(_, lines)| Reverse(lines));
        let keys = keys.into_iter().take(number);
        keys.map(|(key, lines)| (key.as_str(), lines, self.collect(key).len()))
            .collect()
    }

    /// Writes the two files into a folder, which is made when it is missing, and returns the number of
    /// bytes in each: `AFF_FILE`, `DIC_FILE`.
    pub fn write(&self, folder: &Path) -> Result<[usize; 2], String> {
        let files = [(AFF_FILE, aff()), (DIC_FILE, self.dic())];
        for (name, text) in &files {
            let path = folder.join(name);
            replace_file(&path, text.as_bytes())
                .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        }
        Ok(files.map(|(_, text)| text.len()))
    }

    /// The text of the file with the lines. Hunspell gives all lines of a key only when each of them has a
    /// flag.
    fn dic(&self) -> String {
        let mut text = format!("{}\n", self.number_of_lines());
        for (key, lines) in &self.keys {
            text.push_str(&format!("{key}/!\n"));
            for Line { value, .. } in lines {
                text.push_str(&format!("{key}/!\tst:{value}\n"));
            }
        }
        text
    }
}

/// The text of the file that says how to read the other one. The flag of every line stands for "never
/// suggest this word". Without that, GoldenDict would show spelling suggestions for words that the table does
/// not have. With `MAXNGRAMSUGS 0` it does not lose time looking for them.
fn aff() -> String {
    let ignored: String = ('\0'..='\u{FFFF}').filter(|&c| is_ignored(c)).collect();
    format!("SET UTF-8\nNOSUGGEST !\nMAXNGRAMSUGS 0\nIGNORE {ignored}\n")
}

#[cfg(test)]
mod tests {
    use super::Kind::{Root, RootNotation, Spelling, Twin, VerbWithObject};
    use super::*;
    use crate::common::{mini_db_with, vocalised};
    use crate::gd::dictid::md5_hex;

    /// The table for the small database with these stems added to it, and for these dictionaries. Their
    /// names are `0.txt`, `1.txt` and so on.
    fn table(stems: &str, dictionaries: &[&[&str]], include_root: bool, lane: &str) -> Table {
        let morph = Morph::compiled(&mini_db_with(stems));
        build(&morph, &Headwords::of(dictionaries), include_root, lane)
    }

    /// The values of a key besides itself, `None` when the table does not have the key.
    fn values_of<'a>(table: &'a Table, key: &str) -> Option<Vec<(Kind, &'a str)>> {
        let lines = table.keys.get(key)?.iter();
        Some(lines.map(|line| (line.kind, &*line.value)).collect())
    }

    /// A table with these keys and their values. All of them are spellings.
    fn hand_made(keys: &[(&str, &[&str])]) -> Table {
        let mut table = Table::default();
        for (key, values) in keys {
            let values = values.iter().map(|value| (Spelling, value.to_string()));
            table.add(key.to_string(), values.collect(), false);
        }
        table
    }

    #[test]
    fn a_word_has_every_spelling_that_differs_from_its_key() {
        let dictionaries: &[&[&str]] = &[
            &["كِتَاب", "كتاب.", "قلم", "شَمْس"],
            &["كتاب", "كتا\u{200D}ب", "كِتَابٌ"],
            &["كِتَابٌ"],
        ];
        let table = table("", dictionaries, true, "");
        // The spelling that two dictionaries have comes first, the others are in the order of their bytes.
        let spellings = ["كِتَابٌ", "كتاب.", "كتا\u{200D}ب", "كِتَاب"].map(|text| (Spelling, text));
        assert_eq!(values_of(&table, "كتاب"), Some(spellings.to_vec()));
        assert_eq!(values_of(&table, "شمس"), Some(vec![(Spelling, "شَمْس")]));
        // It is spelled like its key, and it is no dictionary form of the small database.
        assert_eq!(values_of(&table, "قلم"), None);
    }

    #[test]
    fn a_dictionary_form_is_a_key_when_a_dictionary_can_answer_it() {
        let table = table("", &[&["کتاب", "شمس", "استطاع", "ط ل ب"]], true, "");
        // Nobody has كتاب, but one dictionary writes it with the kaf of a Persian keyboard.
        assert_eq!(values_of(&table, "كتاب"), Some(vec![(Twin, "کتاب")]));
        // The other way round, کتاب is a word with a line of its own only when somebody has كتاب.
        assert_eq!(values_of(&table, "کتاب"), None);
        // This one has no other value than itself, and so has the next one. The database writes that with
        // an alef wasla, but a link does not.
        assert_eq!(values_of(&table, "شمس"), Some(vec![]));
        assert_eq!(values_of(&table, "استطاع"), Some(vec![]));
        assert_eq!(values_of(&table, "ٱستطاع"), None);
        // This one brings only its root.
        let root = vec![(Root, "طلب،"), (RootNotation, "ط ل ب")];
        assert_eq!(values_of(&table, "طالب"), Some(root));
        assert_eq!(values_of(&table, "تلفاز"), None);
    }

    #[test]
    fn a_key_that_is_only_a_root_has_no_twin() {
        let root_only = table("", &[&["ع ل ي"], &["على"]], true, "");
        assert_eq!(
            values_of(&root_only, "علي"),
            Some(vec![(RootNotation, "ع ل ي")])
        );
        let word = table("", &[&["ع ل ي", "علي"], &["على"]], true, "");
        let values = vec![(Twin, "على"), (RootNotation, "ع ل ي")];
        assert_eq!(values_of(&word, "علي"), Some(values));
    }

    #[test]
    fn a_word_brings_its_most_likely_root() {
        let stems = "\
دعاء\tnoun\tdiac:دُعاء lex:دُعاء_1 root:د.ع.# pattern:1ُ2اء gloss:prayer pos_lex_logprob:-4.5
دعا\tperfect\tdiac:دَعا lex:دَعا-u_1 root:د.ع.# pattern:1َ2ا gloss:call pos_lex_logprob:-4.5
";
        let dictionary = &[
            "دعو",
            "دعا",
            "دعي",
            "قول",
            "قيل",
            "ق ي ل",
            "جيء",
            "جوء",
            "0 د ع و",
            "د ع ا",
            "أنن",
        ];
        let table = table(stems, &[dictionary], true, "");
        // Two roots, when only the last letter is hidden. They have the spelling دعا in common.
        let of_prayer = [
            (Root, "دعو،"),
            (Root, "دعا،"),
            (Root, "دعي،"),
            (RootNotation, "0 د ع و"),
            (RootNotation, "د ع ا"),
        ];
        assert_eq!(values_of(&table, "دعاء"), Some(of_prayer.to_vec()));
        // The verb is spelled like its root. So the root is no value, but its notation is one.
        let of_call = [
            (Root, "دعو،"),
            (Root, "دعي،"),
            (RootNotation, "0 د ع و"),
            (RootNotation, "د ع ا"),
        ];
        assert_eq!(values_of(&table, "دعا"), Some(of_call.to_vec()));
        // One root, when another letter is hidden or two are.
        assert_eq!(values_of(&table, "قال"), Some(vec![(Root, "قول،")]));
        assert_eq!(values_of(&table, "جاء"), Some(vec![(Root, "جوء،")]));
        // None for a conjunction, although the database has a root for it.
        assert_eq!(values_of(&table, "أن"), None);
        // The table knows it as a root, but it is no dictionary form.
        assert_eq!(
            values_of(&table, "قيل"),
            Some(vec![(RootNotation, "ق ي ل")])
        );
    }

    #[test]
    fn a_shared_lemma_does_not_automatically_search_two_different_roots() {
        let dictionary = &["باع", "بيع", "بوع", "0 ب ي ع", "0 ب و ع", "باعه"];
        let table = table("", &[dictionary], true, &md5_hex(b"0.txt"));
        assert_eq!(
            values_of(&table, "باع"),
            Some(vec![(VerbWithObject, "باعه")])
        );
    }

    #[test]
    fn lexemes_with_the_same_key_share_their_values() {
        let dictionary = &["بيع", "بوع", "بوع|بيع", "بوع|بيع #", "باعه", "علمه"];
        let table = table("", &[dictionary], true, &md5_hex(b"0.txt"));
        // The noun and the verb have a hidden letter in the same place, but it is not the same one.
        let values = [
            (Root, "بوع،"),
            (Root, "بيع،"),
            (RootNotation, "بوع|بيع"),
            (VerbWithObject, "باعه"),
        ];
        assert_eq!(values_of(&table, "باع"), Some(values.to_vec()));
        // Both roots have the other notation as well. It is counted once for each key.
        let left_out = ["باع", "بوع", "بيع"].map(|key| (key.to_string(), "بوع|بيع #".to_string()));
        assert_eq!(table.values_left_out, left_out);
        // In the database this verb stands between two nouns.
        let value = vec![(VerbWithObject, "علمه")];
        assert_eq!(values_of(&table, "علم"), Some(value));
    }

    #[test]
    fn a_word_need_not_bring_its_root() {
        let dictionaries: &[&[&str]] = &[&["كِتَاب", "كتب"], &["0 ك ت ب"]];
        let table = table("", dictionaries, false, "");
        assert_eq!(values_of(&table, "كتاب"), Some(vec![(Spelling, "كِتَاب")]));
        assert_eq!(values_of(&table, "مكتبة"), None);
        // A click on the root still finds all its notations.
        let notation = vec![(RootNotation, "0 ك ت ب")];
        assert_eq!(values_of(&table, "كتب"), Some(notation));
    }

    #[test]
    fn a_verb_brings_what_the_dictionary_with_the_pronouns_has() {
        let dictionaries: &[&[&str]] =
            &[&["كتب", "كتبه", "كتابه", "علمها", "بَاعَه"], &["كتب", "قاله"]];
        let id = md5_hex(b"0.txt");
        for (setting, expected) in [("0.t", true), (&id, true), ("Lane", false), ("", false)] {
            let table = table("", dictionaries, true, setting);
            let value = expected.then_some((VerbWithObject, "كتبه"));
            let value: Vec<_> = value.into_iter().collect();
            assert_eq!(values_of(&table, "كتب"), Some(value), "{setting}");
            // Only one dictionary is meant, only its spelling without marks, and only verbs.
            assert_eq!(table.number_of(VerbWithObject), usize::from(expected));
        }
    }

    #[test]
    fn the_values_of_a_key_stand_in_the_order_of_their_kinds() {
        let stem = "\
شكا\tperfect\tdiac:شَكا lex:شَكا-u_1 root:ش.ك.# pattern:1َ2ا gloss:complained pos_lex_logprob:-4.5";
        let dictionaries: &[&[&str]] = &[&["شكاه", "ش ك و", "شكو", "شَكَا"], &["شکا"]];
        let table = table(stem, dictionaries, true, "0.t");
        // GoldenDict looks a phrase up with other forms of its words as well, but it takes only the first
        // two values of each word (`getSuggestionsForExpression`).
        let values = [
            (Spelling, "شَكَا"),
            (Twin, "شکا"),
            (Root, "شكو،"),
            (RootNotation, "ش ك و"),
            (VerbWithObject, "شكاه"),
        ];
        assert_eq!(values_of(&table, "شكا"), Some(values.to_vec()));
    }

    #[test]
    fn a_value_that_would_not_arrive_as_it_is_written_is_left_out() {
        for value in [
            "كِتَاب",
            "كتب،",
            "0 ك ت ب",
            "أتو|أتا",
            "0 ب ل و/ ب ل ي",
            "-كتاب",
            "+كتاب",
            "ab:كتاب",
            " كتاب ",
            "كتاب a:",
            "كتاب abc:",
            "كتاب a.:",
            "كتاب .a:",
            "كتاب ك:",
            "كتاب كت:",
            "كتاب: a",
        ] {
            assert!(can_be_value(value), "{value}");
        }
        for value in [
            "كتاب #2",
            "كتاب#",
            "كتاب\tقلم",
            "كتاب\nقلم",
            "كتاب\r",
            "كتاب  قلم",
            "كتاب - قلم",
            "كتاب -2",
            "كتاب +ه",
            " -كتاب",
            "كتاب po:noun",
            "كتاب 1a:",
            "كتاب a_:",
            "كتاب قلم st:",
        ] {
            assert!(!can_be_value(value), "{value}");
        }
    }

    #[test]
    fn what_the_format_cannot_carry_is_left_out_and_counted() {
        let dictionaries: &[&[&str]] = &[
            &["كِتَاب", "كِتَاب #", "قلم #", "شمس #", "كتاب/كتب"],
            &["كِتَاب #", "كِتَاب/كُتُب", "قلم/دفتر"],
        ];
        let table = table("", dictionaries, true, "");
        assert_eq!(values_of(&table, "كتاب"), Some(vec![(Spelling, "كِتَاب")]));
        let left_out = [("شمس", "شمس #"), ("قلم", "قلم #"), ("كتاب", "كِتَاب #")];
        let left_out = left_out.map(|(key, value)| (key.to_string(), value.to_string()));
        assert_eq!(table.values_left_out, left_out);
        // Nothing is left for this word, which is no dictionary form of the small database. A link can
        // lead to the other one.
        assert_eq!(values_of(&table, "قلم"), None);
        assert_eq!(values_of(&table, "شمس"), Some(vec![]));
        // The other key with a slash would have no line.
        assert_eq!(values_of(&table, "كتاب/كتب"), None);
        assert_eq!(table.keys_left_out, 1);
        assert!(can_be_key("كتاب") && can_be_key("ا-ب") && can_be_key("0"));
        for key in [
            "",
            "كتاب/كتب",
            "كتاب كتب",
            " كتاب",
            "كتاب\t",
            "كتاب\u{A0}كتب",
            "كِتاب",
            "كـتاب",
            "كتا\u{200D}ب",
        ] {
            assert!(!can_be_key(key), "{key:?}");
        }
    }

    #[test]
    fn goldendict_asks_the_table_four_times() {
        let chain = hand_made(&[
            ("ا", &["ب"]),
            ("ب", &["ت", "خ"]),
            ("ت", &["ث", "ا", "ب"]),
            ("ث", &["ج"]),
            ("ج", &["ح"]),
        ]);
        assert_eq!(chain.collect("ا"), ["ب", "ت", "خ", "ث", "ج"]);
        assert_eq!(chain.collect("ث"), ["ج", "ح"]);
        assert_eq!(chain.collect("خ"), [""; 0]);
    }

    #[test]
    fn goldendict_goes_on_from_a_value_with_vowel_marks_but_not_from_one_with_a_comma() {
        let table = hand_made(&[
            ("نهر", &["كَتَبَ"]),
            ("بحر", &["كتب،", "ك ت ب"]),
            ("كتب", &["0 ك ت ب"]),
        ]);
        assert_eq!(table.collect("نهر"), ["كَتَبَ", "كتب", "0 ك ت ب"]);
        assert_eq!(table.collect("بحر"), ["كتب،", "ك ت ب"]);
        // The looked-up word can have vowel marks as well.
        assert_eq!(table.collect("نَهْر"), ["نهر", "كَتَبَ", "كتب", "0 ك ت ب"]);
    }

    #[test]
    fn a_key_with_too_many_values_keeps_the_spellings_that_most_dictionaries_have() {
        let words = vocalised(120);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let table = table("", &[&words, &words[110..]], true, "");
        let kept = words[110..].iter().chain(&words[..79]);
        let kept: Vec<_> = kept.map(|&word| (Spelling, word)).collect();
        assert_eq!(values_of(&table, "ضصث"), Some(kept));
        assert_eq!(table.cut, [("ضصث".to_string(), 31)]);
        assert_eq!(table.collect("ضصث").len(), 89);
    }

    #[test]
    fn a_key_with_too_many_values_loses_the_least_important_ones_first() {
        let others = [
            (Twin, "ا"),
            (Twin, "ب"),
            (Root, "ت،"),
            (Root, "ث،"),
            (RootNotation, "ج 1"),
            (RootNotation, "ح 1"),
            (VerbWithObject, "خ"),
        ];
        // The number of spellings, how many of them stay, and which of the other values stay.
        for (spellings, spellings_kept, others_kept) in [
            (82, 82, &["ا", "ب", "ت،", "ث،", "ج 1", "ح 1", "خ"][..]),
            (83, 83, &["ا", "ت،", "ث،", "ج 1", "ح 1", "خ"]),
            (84, 84, &["ت،", "ث،", "ج 1", "ح 1", "خ"]),
            (85, 85, &["ت،", "ث،", "ج 1", "ح 1"]),
            (86, 86, &["ت،", "ث،", "ج 1"]),
            (87, 87, &["ت،", "ث،"]),
            (88, 88, &["ت،"]),
            (89, 89, &[]),
            (90, 89, &[]),
            (120, 89, &[]),
        ] {
            let words = vocalised(spellings);
            let words = words.iter().map(|word| (Spelling, word.as_str()));
            let values: Vec<_> = words.chain(others).collect();
            let given = values
                .iter()
                .map(|(kind, value)| (*kind, value.to_string()));
            let mut table = Table::default();
            table.add("ضصث".to_string(), given.collect(), false);
            table.keep_below_limit();

            let mut kept = values[..spellings_kept].to_vec();
            kept.extend(
                others
                    .iter()
                    .filter(|(_, value)| others_kept.contains(value)),
            );
            assert_eq!(values_of(&table, "ضصث"), Some(kept), "{spellings}");
            let lost = spellings + others.len() - 89;
            let cut = (lost > 0).then(|| ("ضصث".to_string(), lost));
            assert_eq!(table.cut, Vec::from_iter(cut));
        }
    }

    #[test]
    fn the_values_of_the_values_count_as_well() {
        let words = vocalised(89);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        // With the value of the first key itself these are 90.
        let mut table = hand_made(&[("ا", &["ب"]), ("ب", &words), ("ت", &["ا"])]);
        table.keep_below_limit();
        assert_eq!(table.cut, [("ا".to_string(), 1)]);
        assert_eq!(table.collect("ا"), [""; 0]);
        assert_eq!(table.collect("ت"), ["ا"]);
        assert_eq!(table.collect("ب").len(), 89);
    }

    #[test]
    fn hunspell_drops_the_same_characters_as_the_skeleton() {
        let all = '\0'..='\u{FFFF}';
        let dropped = all.filter(|c| text::skeleton(&c.to_string()).is_empty());
        let dropped: String = dropped.collect();
        assert_eq!(dropped.chars().count(), 171);
        let start = "SET UTF-8\nNOSUGGEST !\nMAXNGRAMSUGS 0\nIGNORE ";
        assert_eq!(aff(), format!("{start}{dropped}\n"));
        // Hunspell does not know this mark, because its number is too high.
        assert!(text::is_mark('\u{10EFD}') && !is_ignored('\u{10EFD}'));
    }
}
