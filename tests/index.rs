// SPDX-License-Identifier: GPL-3.0-or-later

//! `headwords.idx`: how it is built from the files of GoldenDict, and what it says about a word.

mod common;

use std::fs;
use std::ops::Range;
use std::panic::catch_unwind;
use std::path::PathBuf;

use common::{headword_list, GD_CONFIG};
use gd_arabic::gd::dictid::md5_hex;
use gd_arabic::headwords::{build, build_from_lists, Counts, Headwords, Report, Spelling};
use tempfile::TempDir;

const DAMAGED: &str = "headwords.idx is damaged: run gd-arabic index";

const A: [&str; 6] = ["كِتَاب", "مَكْتَبَة", "أكل", "مسؤول", "على", "عَلِيّ"];
const B: [&str; 6] = ["كتاب", "ك ت ب", "كتب", "مسئول", "على", "على كل حال"];

fn c() -> Vec<String> {
    let too_long = "ك".repeat(101);
    [
        "0 ك ت ب",
        "أتو|أتا",
        "اكل",
        "قا\u{200F}موس",
        &too_long,
        "dictionary",
        "أبت3",
        "توىb",
        "0 أ خ ط ب و ط",
    ]
    .map(String::from)
    .to_vec()
}

/// A folder with the settings file and the headword lists of GoldenDict, and with `headwords.idx`.
struct Folder(TempDir);

impl Folder {
    /// The dictionaries are those of `GD_CONFIG` whose id consists of this one digit.
    fn new<T: AsRef<str>>(lists: &[(&str, &[T])]) -> Folder {
        let folder = Folder(TempDir::new().unwrap());
        fs::write(folder.config(), GD_CONFIG).unwrap();
        fs::create_dir(folder.path("index")).unwrap();
        for (digit, headwords) in lists {
            let headwords: Vec<&str> = headwords.iter().map(AsRef::as_ref).collect();
            fs::write(folder.list(digit), headword_list(&headwords)).unwrap();
        }
        folder
    }

    /// The dictionaries A, B and C with their headwords.
    fn with_abc() -> Folder {
        let folder = Folder::new(&[("a", &A), ("b", &B)]);
        let c = c();
        let c: Vec<&str> = c.iter().map(String::as_str).collect();
        fs::write(folder.list("c"), headword_list(&c)).unwrap();
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn config(&self) -> PathBuf {
        self.path("config")
    }

    fn list(&self, digit: &str) -> PathBuf {
        self.path(&format!("index/{}_HW_x", digit.repeat(32)))
    }

    fn index(&self) -> PathBuf {
        self.path("data/headwords.idx")
    }

    fn build(&self) -> Result<Report, String> {
        build(&self.config(), &self.path("index"), "Arabic", &self.index())
    }

    /// The opened index.
    fn built(&self) -> Headwords {
        self.build().unwrap();
        Headwords::open(&self.index()).unwrap()
    }
}

/// An index of dictionaries with these headwords. Their places in the index are 0, 1 and 2.
fn index_of(dictionaries: &[&[&str]]) -> Headwords {
    let lists: Vec<_> = ["a", "b", "c"]
        .into_iter()
        .zip(dictionaries.iter().copied())
        .collect();
    Folder::new(&lists).built()
}

fn plain<'a>(spellings: &'a [Spelling]) -> Vec<(&'a str, &'a [usize])> {
    let spellings = spellings.iter();
    spellings.map(|s| (s.text, &s.dictionaries[..])).collect()
}

/// Checks the texts of a list and the places of the dictionaries that have them.
#[track_caller]
fn assert_list(found: Vec<Spelling>, expected: &[(&str, &[usize])]) {
    assert_eq!(plain(&found), expected);
}

#[test]
fn a_word_is_found_with_all_its_spellings() {
    let headwords = Folder::with_abc().built();
    // One dictionary each, so the order is that of the bytes: `ت` comes before the kasra.
    assert_list(
        headwords.spellings("كتاب"),
        &[("كتاب", &[1]), ("كِتَاب", &[0])],
    );
    assert_list(headwords.spellings("كتب"), &[("كتب", &[1])]);
    assert_list(headwords.spellings("على"), &[("على", &[0, 1])]);
    assert_list(headwords.spellings("قاموس"), &[("قا\u{200F}موس", &[2])]);
    // A key is a skeleton.
    assert_list(headwords.spellings("كِتَاب"), &[]);
    assert_list(headwords.spellings("قلم"), &[]);
}

#[test]
fn a_root_is_found_with_all_its_notations() {
    let headwords = Folder::with_abc().built();
    let notations = |root| headwords.root_notations(root);
    assert_list(notations("كتب"), &[("0 ك ت ب", &[2]), ("ك ت ب", &[1])]);
    assert_list(notations("أتو"), &[("أتو|أتا", &[2])]);
    assert_list(notations("أتا"), &[("أتو|أتا", &[2])]);
    assert_list(notations("أبت"), &[("أبت3", &[2])]);
    assert_list(notations("توى"), &[("توىb", &[2])]);
    assert_list(notations("أخطبوط"), &[]);
    assert_list(notations("كتاب"), &[]);
}

#[test]
fn nothing_else_is_stored() {
    let headwords = Folder::with_abc().built();
    let words = [
        "أكل",
        "اكل",
        "على",
        "علي",
        "قاموس",
        "كتاب",
        "كتب",
        "مسؤول",
        "مسئول",
        "مكتبة",
    ];
    assert_eq!(headwords.word_keys(), words);
    assert_eq!(headwords.root_keys(), ["أبت", "أتا", "أتو", "توى", "كتب"]);
}

#[test]
fn the_spelling_that_most_dictionaries_have_comes_first() {
    let headwords = index_of(&[
        &["كِتَاب", "أبت3", "أبت2", "أبت 1"],
        &["كتاب", "كِتَاب", "أبت3"],
        &["كِتَابٌ", "كِتَاب", "كتاب", "أبت1"],
    ]);
    let spellings: &[(&str, &[usize])] = &[("كِتَاب", &[0, 1, 2]), ("كتاب", &[1, 2]), ("كِتَابٌ", &[2])];
    assert_list(headwords.spellings("كتاب"), spellings);
    let notations: &[(&str, &[usize])] = &[("أبت3", &[0, 1]), ("أبت1", &[2]), ("أبت2", &[0])];
    assert_list(headwords.root_notations("أبت"), notations);
}

#[test]
fn a_twin_is_another_spelling_that_a_dictionary_has_instead_of_this_one() {
    let headwords = Folder::with_abc().built();
    assert_eq!(headwords.twins("مسؤول"), ["مسئول"]);
    assert_eq!(headwords.twins("مسئول"), ["مسؤول"]);
    // The only dictionary with علي has على too, so it takes them for two words.
    assert_eq!(headwords.twins("على"), [""; 0]);
    // B has على and does not have علي.
    assert_eq!(headwords.twins("علي"), ["على"]);
    // No dictionary has it with a Persian letter. Two have the first twin, one the second.
    assert_eq!(headwords.twins("علی"), ["على", "علي"]);
    assert_eq!(headwords.twins("کتاب"), ["كتاب"]);
    assert_eq!(headwords.twins("قلم"), [""; 0]);
    // A root that is only written with spaces is no spelling of the word.
    let headwords = index_of(&[&["ع ل ى", "علي"], &["كتاب"]]);
    assert_eq!(headwords.twins("على"), ["علي"]);
}

#[test]
fn an_alef_without_its_hamza_is_another_word() {
    let abc = Folder::with_abc().built();
    assert!(abc.has_content("أكل") && abc.has_content("اكل"));
    let c = Folder::new(&[("c", &c())]).built();
    assert!(c.has_content("اكل"));
    assert!(!c.has_content("أكل"));
    assert_eq!(c.twins("أكل"), [""; 0]);
    assert_eq!(c.stored_key("أكل"), None);
}

#[test]
fn a_link_leads_to_what_a_dictionary_can_answer() {
    let headwords = Folder::with_abc().built();
    for key in ["كتاب", "كتب", "أتو", "أبت", "على", "علی", "مسئول"] {
        assert!(headwords.has_content(key), "{key}");
    }
    for key in ["أتي", "قلم", "على كل حال", "dictionary", "أخطبوط", ""] {
        assert!(!headwords.has_content(key), "{key}");
        assert_eq!(headwords.stored_key(key), None, "{key}");
        assert_eq!(headwords.dict_count(key), 0, "{key}");
    }
    for (key, stored) in [
        ("كتاب", "كتاب"),
        ("أتو", "أتو"),
        ("علي", "علي"),
        ("علی", "على"),
        ("کتاب", "كتاب"),
    ] {
        assert_eq!(headwords.stored_key(key), Some(stored), "{key}");
    }
    // B has it as a word and as a root, C as a root only.
    assert_eq!(headwords.dict_count("كتب"), 2);
    assert_eq!(headwords.dict_count("كتاب"), 2);
    assert_eq!(headwords.dict_count("مسؤول"), 1);
    assert_eq!(headwords.dict_count("علی"), 0);
}

#[test]
fn a_spelling_is_stored_as_it_is_but_in_nfc() {
    let decomposed = "ا\u{654}كْل\u{650}\u{651}";
    let composed = "\u{623}كْل\u{650}\u{651}";
    // Written with presentation forms. NFC does not change them, unlike NFKC.
    let presentation = "ﺃﻛﻞ";
    let headwords = index_of(&[
        &[decomposed, composed],
        &[" (أكل)\u{200E}", "أكل", presentation],
    ]);
    let expected: &[(&str, &[usize])] = &[
        (" (أكل)\u{200E}", &[1]),
        ("أكل", &[1]),
        (composed, &[0]),
        (presentation, &[1]),
    ];
    assert_list(headwords.spellings("أكل"), expected);
}

#[test]
fn the_limit_of_the_length_counts_characters() {
    // 100 characters with the marks, but only 50 letters.
    let longest = "كَ".repeat(50);
    let longer = format!("{longest}ك");
    // 101 characters in the dictionary, one less in NFC.
    let decomposed = format!("ا\u{654}{}", "ك".repeat(99));
    let folder = Folder::new(&[("a", &[&longest, &longer, &decomposed])]);
    let report = folder.build().unwrap();
    let counts = Counts {
        words: 1,
        left_out: 2,
        ..Counts::default()
    };
    assert_eq!(report.dictionaries[0].counts, counts);
    let headwords = Headwords::open(&folder.index()).unwrap();
    assert_list(headwords.spellings(&"ك".repeat(50)), &[(&longest, &[0])]);
}

#[test]
fn the_index_knows_the_dictionaries_that_it_was_built_from() {
    let folder = Folder::with_abc();
    let report = folder.build().unwrap();
    assert_eq!(report.without_list, ["Voice"]);
    assert_eq!((report.words, report.spellings, report.roots), (10, 11, 5));
    let table = Headwords::open(&folder.index()).unwrap().dictionaries();
    assert_eq!(table, report.dictionaries);

    let names = ["Dictionary A", "B & Sons", "Dictionary C"];
    let counts = [[6, 0, 0, 0, 0], [4, 1, 1, 0, 0], [2, 4, 0, 1, 2]];
    assert_eq!(table.len(), 3);
    for (i, digit) in ["a", "b", "c"].iter().enumerate() {
        let [words, root_notations, phrases, other, left_out] = counts[i];
        let expected = Counts {
            words,
            root_notations,
            phrases,
            other,
            left_out,
        };
        assert_eq!(table[i].id, digit.repeat(32));
        assert_eq!(table[i].name, names[i]);
        assert_eq!(table[i].counts, expected);
        let file = fs::metadata(folder.list(digit)).unwrap();
        assert_eq!(table[i].size, file.len());
        assert_eq!(table[i].modified, file.modified().unwrap());
    }
    assert_eq!(table[2].counts.total(), 9);
}

#[test]
fn a_program_a_web_site_and_what_is_switched_off_are_left_out_without_a_word() {
    // Not even a headword list that lies there by mistake is read for them.
    let words = &["كتاب"][..];
    let folder = Folder::new(&["1", "3", "6", "a", "d"].map(|digit| (digit, words)));
    let report = folder.build().unwrap();
    let names: Vec<_> = report
        .dictionaries
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(names, ["Dictionary A"]);
    assert_eq!(report.without_list, ["B & Sons", "Voice", "Dictionary C"]);
}

#[test]
fn text_files_give_the_same_index_as_the_lists_of_goldendict() {
    let folder = Folder::with_abc();
    let from_goldendict = folder.built();

    let lists = folder.path("lists");
    fs::create_dir(&lists).unwrap();
    let c = c();
    fs::write(lists.join("b.txt"), B.join("\n")).unwrap();
    // Line ends as Windows writes them, and empty lines.
    fs::write(lists.join("a.txt"), A.join("\r\n") + "\r\n\r\n").unwrap();
    fs::write(lists.join("c.txt"), c.join("\n\n") + "\n").unwrap();
    // This is no list.
    fs::write(lists.join("notes.md"), "قلم\n").unwrap();
    let index = folder.path("from-lists.idx");
    let report = build_from_lists(&lists, &index).unwrap();
    let from_lists = Headwords::open(&index).unwrap();

    assert!(report.without_list.is_empty());
    let table = from_lists.dictionaries();
    let expected = from_goldendict.dictionaries();
    assert_eq!(table.len(), 3);
    for (i, name) in ["a.txt", "b.txt", "c.txt"].iter().enumerate() {
        assert_eq!(table[i].name, *name);
        assert_eq!(table[i].id, md5_hex(name.as_bytes()));
        assert_eq!(table[i].counts, expected[i].counts);
        let file = fs::metadata(lists.join(name)).unwrap();
        assert_eq!(table[i].size, file.len());
        assert_eq!(table[i].modified, file.modified().unwrap());
    }

    let keys = from_goldendict.word_keys();
    let roots = from_goldendict.root_keys();
    assert_eq!(from_lists.word_keys(), keys);
    assert_eq!(from_lists.root_keys(), roots);
    for key in keys.iter().chain(&roots).map(String::as_str).chain(["علی"]) {
        assert_eq!(from_lists.spellings(key), from_goldendict.spellings(key));
        let [notations, expected] = [&from_lists, &from_goldendict].map(|h| h.root_notations(key));
        assert_eq!(notations, expected);
        assert_eq!(from_lists.twins(key), from_goldendict.twins(key));
    }
}

#[test]
fn a_folder_without_usable_text_files_is_an_error() {
    let folder = Folder::with_abc();
    folder.build().unwrap();
    let before = fs::read(folder.index()).unwrap();
    let lists = folder.path("lists");
    let error = || build_from_lists(&lists, &folder.index()).unwrap_err();

    let expected = format!("cannot read {}: ", lists.display());
    assert!(error().starts_with(&expected), "{}", error());
    fs::create_dir(&lists).unwrap();
    fs::write(lists.join("list"), "كتاب\n").unwrap();
    assert_eq!(
        error(),
        format!("there is no .txt file in {}", lists.display())
    );
    let file = lists.join("list.txt");
    fs::write(&file, b"\xE3\xCA\xC8\n").unwrap();
    assert_eq!(
        error(),
        format!("{} is not written in UTF-8", file.display())
    );
    assert!(fs::read(folder.index()).unwrap() == before);
}

#[test]
fn a_damaged_list_stops_the_build_and_the_old_index_stays() {
    let folder = Folder::with_abc();
    folder.build().unwrap();
    let before = fs::read(folder.index()).unwrap();
    let list = fs::read(folder.list("b")).unwrap();
    fs::write(folder.list("b"), &list[..list.len() - 1]).unwrap();
    let expected = format!(
        "{} (B & Sons): this headword list is damaged: start GoldenDict once and let it write the \
         list again",
        folder.list("b").display()
    );
    assert_eq!(folder.build().unwrap_err(), expected);
    assert!(fs::read(folder.index()).unwrap() == before);
    let files = fs::read_dir(folder.path("data")).unwrap().count();
    assert_eq!(files, 1);
}

#[test]
fn a_list_that_cannot_be_read_stops_the_build() {
    let folder = Folder::with_abc();
    fs::remove_file(folder.list("c")).unwrap();
    fs::create_dir(folder.list("c")).unwrap();
    let error = folder.build().unwrap_err();
    let expected = format!("cannot read {}: ", folder.list("c").display());
    assert!(error.starts_with(&expected), "{error}");
}

#[test]
fn a_group_that_is_not_there_is_named_with_those_that_are() {
    let folder = Folder::with_abc();
    let [config, index] = [folder.config(), folder.index()];
    let error = build(&config, &folder.path("index"), "Arabisch", &index).unwrap_err();
    let expected = "has no group \"Arabisch\"; its groups are: 日本語, Arabic";
    assert_eq!(error, format!("{} {expected}", config.display()));

    // The list as GoldenDict writes it before there is a group, and no list at all.
    for empty in ["<config><groups/></config>", "<config/>"] {
        fs::write(&config, empty).unwrap();
        let error = build(&config, &folder.path("index"), "Arabic", &index).unwrap_err();
        let expected = "has no group \"Arabic\"; it has no groups yet";
        assert_eq!(error, format!("{} {expected}", config.display()));
    }
    assert!(!index.exists());
}

#[test]
fn an_index_that_cannot_be_used_says_what_to_do() {
    let folder = Folder::with_abc();
    let error = || Headwords::open(&folder.index()).err().expect("an error");
    let start = format!("cannot read {}: ", folder.index().display());
    assert!(error().starts_with(&start), "{}", error());
    assert!(error().ends_with("; run gd-arabic index"), "{}", error());

    folder.build().unwrap();
    let file = fs::read(folder.index()).unwrap();
    let mut other = file.clone();
    other[7] = b'1';
    fs::write(folder.index(), other).unwrap();
    let message = "headwords.idx was built by another version: run gd-arabic index";
    assert_eq!(error(), message);

    fs::write(folder.index(), [&file[..], &[0; 8]].concat()).unwrap();
    assert_eq!(error(), DAMAGED);
    for Range { start, .. } in maps(&file) {
        let mut changed = file.clone();
        changed[start..start + 8].copy_from_slice(&[0xFF; 8]);
        fs::write(folder.index(), changed).unwrap();
        assert_eq!(error(), DAMAGED, "at {start}");
    }
    // A copy that was interrupted, at every possible place.
    for end in 0..file.len() {
        fs::write(folder.index(), &file[..end]).unwrap();
        assert_eq!(error(), DAMAGED, "length {end}");
    }
}

/// Where the table of the dictionaries begins: behind the magic number and the lengths of the five parts.
const TABLE: usize = 48;

/// Where the three maps are. They follow the table.
fn maps(file: &[u8]) -> [Range<usize>; 3] {
    let length = |part: usize| {
        let field = 8 + 8 * part;
        u64::from_le_bytes(file[field..field + 8].try_into().unwrap()) as usize
    };
    let mut end = TABLE + length(0);
    [1, 2, 3].map(|part| {
        let start = end.next_multiple_of(8);
        end = start + length(part);
        start..end
    })
}

/// Calls every function that reads the index, and counts the calls that end in a panic. The text of
/// each has to be the message, because the lookup shows it.
fn panics(headwords: &Headwords) -> usize {
    let functions: [fn(&Headwords, &str); 9] = [
        |headwords, _| _ = headwords.dictionaries(),
        |headwords, _| _ = headwords.word_keys(),
        |headwords, _| _ = headwords.root_keys(),
        |headwords, key| _ = headwords.spellings(key),
        |headwords, key| _ = headwords.root_notations(key),
        |headwords, key| _ = headwords.twins(key),
        |headwords, key| _ = headwords.has_content(key),
        |headwords, key| _ = headwords.stored_key(key),
        |headwords, key| _ = headwords.dict_count(key),
    ];
    let mut panics = 0;
    for function in functions {
        for key in ["كتاب", "كتب", "مسؤول", "علی"] {
            if let Err(cause) = catch_unwind(|| function(headwords, key)) {
                let text = cause.downcast_ref::<String>();
                assert_eq!(text.map(String::as_str), Some(DAMAGED));
                panics += 1;
            }
        }
    }
    panics
}

#[test]
fn a_wrong_byte_in_the_index_ends_in_the_message() {
    let folder = Folder::with_abc();
    folder.build().unwrap();
    let file = fs::read(folder.index()).unwrap();
    let maps = maps(&file);
    let mut all_panics = 0;
    for at in 8..file.len() {
        let mut changed = file.clone();
        changed[at] ^= 0x20;
        fs::write(folder.index(), changed).unwrap();
        let headwords = match Headwords::open(&folder.index()) {
            Ok(headwords) => headwords,
            Err(error) => {
                assert_eq!(error, DAMAGED, "byte {at}");
                continue;
            }
        };
        let panics = panics(&headwords);
        all_panics += panics;
        if let Err(error) = headwords.verify() {
            assert_eq!(error, DAMAGED, "byte {at}");
            continue;
        }
        // What `verify` accepts can still give a wrong answer. But nothing panics, the maps are as they
        // were written, and every place is one of the table.
        assert_eq!(panics, 0, "byte {at}");
        assert!(!maps.iter().any(|map| map.contains(&at)), "byte {at}");
        let number = headwords.dictionaries().len();
        let keys = headwords.word_keys();
        let spellings = keys.iter().flat_map(|key| headwords.spellings(key));
        let mut places = spellings.flat_map(|spelling| spelling.dictionaries);
        assert!(places.all(|place| place < number), "byte {at}");
    }
    assert!(all_panics > 0);
}

/// Where a text begins that the file has only once.
fn position_of(text: &str, file: &[u8]) -> usize {
    let mut positions = (0..file.len()).filter(|&at| file[at..].starts_with(text.as_bytes()));
    let position = positions.next().expect(text);
    assert_eq!(positions.next(), None, "{text}");
    position
}

/// A wrong byte can make an answer wrong without a sign. But what cannot be read at all must not look like
/// a word that no dictionary has: the word would lose its link, and nobody would know why.
#[test]
fn what_cannot_be_read_is_not_taken_for_a_missing_word() {
    let folder = Folder::with_abc();
    folder.build().unwrap();
    let file = fs::read(folder.index()).unwrap();
    let [words, roots, twins] = maps(&file);
    // `مكتبة` has a single spelling, and only one dictionary has it.
    let spelling = "مَكْتَبَة";
    let start = position_of(spelling, &file);
    let end = start + spelling.len();
    // Ten bytes FF are neither a number nor a text, and as an address they lead out of any map.
    let damaged_at = |at: usize| {
        let mut content = file.clone();
        content[at..at + 10].fill(0xFF);
        content
    };
    let zero_at = |at: usize| {
        let mut content = file.clone();
        content[at] = 0;
        content
    };
    // The file ends where the lists begin. Their length stands in front of the table.
    let mut without_lists = file[..twins.end.next_multiple_of(8)].to_vec();
    without_lists[TABLE - 8..TABLE].fill(0);
    for (damage, content, key) in [
        // The last twelve bytes of a map are the address of its first node and the checksum.
        ("word map", damaged_at(words.end - 12), "كتاب"),
        ("root map", damaged_at(roots.end - 12), "أتو"),
        ("twin map", damaged_at(twins.end - 12), "علی"),
        ("number of texts", damaged_at(start - 2), "مكتبة"),
        ("length of a text", damaged_at(start - 1), "مكتبة"),
        ("text", damaged_at(start), "مكتبة"),
        ("number of dictionaries", damaged_at(end), "مكتبة"),
        ("place of a dictionary", damaged_at(end + 1), "مكتبة"),
        ("a list without texts", zero_at(start - 2), "مكتبة"),
        ("a text without dictionaries", zero_at(end), "مكتبة"),
        ("no lists", without_lists, "مكتبة"),
    ] {
        fs::write(folder.index(), content).unwrap();
        let headwords = Headwords::open(&folder.index()).unwrap();
        let answer = catch_unwind(|| headwords.stored_key(key).is_some());
        let cause = answer.expect_err(damage);
        assert_eq!(cause.downcast_ref::<String>().unwrap(), DAMAGED, "{damage}");
        // This may also say yes, because it need not read the list for that. But it must not say no.
        let answer = catch_unwind(|| headwords.has_content(key));
        assert!(!matches!(answer, Ok(false)), "{damage}");
        assert_eq!(headwords.verify().unwrap_err(), DAMAGED, "{damage}");
    }
}

#[test]
fn verify_notices_a_place_that_is_not_in_the_table() {
    let folder = Folder::with_abc();
    folder.build().unwrap();
    let file = fs::read(folder.index()).unwrap();
    // A text from the list of a word, of a root and of a twin key. Only the last of the three dictionaries has
    // it: behind the text stand their number, 1, and its place, 2. No dictionary has the place 3.
    for text in ["قا\u{200F}موس", "أبت3", "قاموس"] {
        let place = position_of(text, &file) + text.len() + 1;
        assert_eq!(file[place], 2, "{text}");
        let mut changed = file.clone();
        changed[place] = 3;
        fs::write(folder.index(), changed).unwrap();
        let headwords = Headwords::open(&folder.index()).unwrap();
        assert_eq!(headwords.verify().unwrap_err(), DAMAGED, "{text}");
    }
}

#[test]
fn a_wrong_number_of_dictionaries_ends_in_the_message() {
    let folder = Folder::with_abc();
    folder.build().unwrap();
    assert_eq!(Headwords::open(&folder.index()).unwrap().verify(), Ok(()));
    let mut file = fs::read(folder.index()).unwrap();
    // There is no memory for a table of so many. A panic can be caught, but not the end of the program.
    file[TABLE..TABLE + 6].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x20]);
    fs::write(folder.index(), file).unwrap();
    let headwords = Headwords::open(&folder.index()).unwrap();
    assert_eq!(headwords.verify().unwrap_err(), DAMAGED);
    assert!(panics(&headwords) > 0);
}

#[test]
fn an_index_without_headwords_is_no_error() {
    let headwords = index_of(&[&["book", "library"]]);
    assert_eq!(headwords.verify(), Ok(()));
    assert_eq!(headwords.word_keys(), [""; 0]);
    assert_eq!(headwords.root_keys(), [""; 0]);
    assert!(!headwords.has_content("كتاب"));
    assert_eq!(headwords.dictionaries()[0].counts.left_out, 2);
}
