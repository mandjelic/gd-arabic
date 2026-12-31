// SPDX-License-Identifier: GPL-3.0-or-later

//! The link table as `gd-arabic links` writes it, and as the Hunspell library reads it.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use assert_cmd::assert::Assert;
use assert_cmd::prelude::*;
use common::{
    gd_arabic, home_with_data, index_lists, index_named_lists, mini_db, mini_db_with, vocalised,
};
use gd_arabic::text;
use tempfile::TempDir;

/// Dictionaries with one case for every kind of value.
const DICTIONARIES: [(&str, &[&str]); 5] = [
    ("first words", &["كِتَاب", "مسؤول", "على", "علي"]),
    ("second words", &["كتاب", "مسئول", "على"]),
    ("roots", &["كتب"]),
    ("roots in letters", &["0 ك ت ب"]),
    // It has the bare verb as well, which is another of its articles.
    ("Lane test", &["كتب", "كتبه"]),
];

/// The table for them and the small database. The first dictionary has على and علي and takes them for
/// two words, so على has no other spelling. The second one has only على, so علي has one. The verb كتب is
/// spelled like its root, which is therefore not given with a comma.
const DIC: &str = "\
16
علي/!
علي/!\tst:على
كتاب/!
كتاب/!\tst:كِتَاب
كتاب/!\tst:كتب،
كتاب/!\tst:0 ك ت ب
كتب/!
كتب/!\tst:0 ك ت ب
كتب/!\tst:كتبه
مسؤول/!
مسؤول/!\tst:مسئول
مسئول/!
مسئول/!\tst:مسؤول
مكتبة/!
مكتبة/!\tst:كتب،
مكتبة/!\tst:0 ك ت ب
";

const REMINDER: &str = "A running GoldenDict uses the old link table until you restart it or \
                        press F5 in it (\"Rescan files\").\n";

fn home_with_dictionaries() -> TempDir {
    let home = home_with_data(&mini_db());
    index_named_lists(&home, &DICTIONARIES);
    home
}

fn links(home: &TempDir, args: &[&str]) -> Assert {
    gd_arabic(home).arg("links").args(args).assert()
}

fn stdout_of(result: &Assert) -> String {
    String::from_utf8(result.get_output().stdout.clone()).unwrap()
}

fn stderr_of(result: &Assert) -> String {
    String::from_utf8(result.get_output().stderr.clone()).unwrap()
}

/// The two files in a folder. Nothing else is in it.
fn files(folder: &Path) -> [String; 2] {
    let names = fs::read_dir(folder).unwrap();
    let names: BTreeSet<_> = names.map(|entry| entry.unwrap().file_name()).collect();
    let expected = ["ar_GDARABIC.aff", "ar_GDARABIC.dic"];
    assert_eq!(names, expected.map(Into::into).into());
    expected.map(|name| fs::read_to_string(folder.join(name)).unwrap())
}

#[test]
fn the_table_has_every_kind_of_value() {
    let home = home_with_dictionaries();
    let folder = home.path().join("data/gd-arabic/hunspell");
    let command = links(&home, &[]).code(0).stderr("");
    let [aff, dic] = files(&folder);
    assert_eq!(dic, DIC);
    let is_ignored = |c: &char| text::is_mark(*c) || text::is_tatweel(*c) || text::is_invisible(*c);
    let ignored: String = ('\0'..='\u{FFFF}').filter(is_ignored).collect();
    assert_eq!(
        aff,
        format!("SET UTF-8\nNOSUGGEST !\nMAXNGRAMSUGS 0\nIGNORE {ignored}\n")
    );
    let expected = format!(
        "\
keys: 6 written, 0 left out
lines: 16, of them 6 keys, 1 spellings, 3 twins, 2 roots, 3 root notations, 1 verbs with ه
values left out: 0
keys cut by the limit: 0
written to {}: ar_GDARABIC.aff with {} bytes, ar_GDARABIC.dic with {} bytes
{REMINDER}",
        folder.display(),
        aff.len(),
        dic.len()
    );
    assert_eq!(stdout_of(&command), expected);
}

#[test]
fn believer_and_insurer_share_a_key_but_do_not_link_to_yemen() {
    let stems = "\
مؤمن	noun	diac:مُؤْمِن lex:مُؤْمِن_1 root:#.م.ن pattern:مُ1ْ2ِ3 gloss:believer pos_lex_logprob:-4.0
مؤمن	noun	diac:مُؤَمَّن lex:مُؤَمَّن_1 root:#.م.ن pattern:مُ1َ2َّ3 gloss:insured pos_lex_logprob:-5.0
مؤمن	noun	diac:مُؤَمِّن lex:مُؤَمِّن_1 root:#.م.ن pattern:مُ1َ2ِّ3 gloss:insurer pos_lex_logprob:-5.0";
    let home = home_with_data(&mini_db_with(stems));
    index_lists(&home, &[&["مؤمن", "أمن", "يمن", "0 أ م ن", "0 ي م ن"]]);
    links(&home, &[]).code(0).stderr("");
    let [_, dic] = files(&home.path().join("data/gd-arabic/hunspell"));
    let entries: Vec<_> = dic.lines().filter(|s| s.starts_with("مؤمن/!")).collect();
    assert!(entries.contains(&"مؤمن/!\tst:أمن،"), "{entries:?}");
    assert!(!entries
        .iter()
        .any(|s| s.contains("يمن") || s.contains("ي م ن")));
}

#[test]
fn a_dictionary_form_without_another_value_is_a_key() {
    let preposition = "\
علي\tpreposition\tdiac:عَلَى lex:عَلَى_1 root:ع.ل.# pattern:1َ2َى gloss:on pos_lex_logprob:-2.0";
    let home = home_with_data(&mini_db_with(preposition));
    index_named_lists(&home, &DICTIONARIES);
    links(&home, &[]).code(0).stderr("");
    let [_, dic] = files(&home.path().join("data/gd-arabic/hunspell"));
    // Without this line a lookup of عَلَى would not find على.
    assert_eq!(dic, DIC.replace("16\n", "17\nعلى/!\n"));
}

#[test]
fn the_table_can_be_written_into_another_folder() {
    let home = home_with_dictionaries();
    let folder = home.path().join("new/folder");
    let command = links(&home, &["--out", folder.to_str().unwrap()]);
    let stdout = stdout_of(&command.code(0).stderr(""));
    let expected = format!("\nwritten to {}: ", folder.display());
    assert!(stdout.contains(&expected), "{stdout}");
    assert_eq!(files(&folder)[1], DIC);
    assert!(!home.path().join("data/gd-arabic/hunspell").exists());

    // The indexes come from the folder of `--data-dir`, and an older table is replaced.
    let data = home.path().join("other");
    fs::rename(home.path().join("data/gd-arabic"), &data).unwrap();
    for name in ["ar_GDARABIC.aff", "ar_GDARABIC.dic"] {
        fs::write(folder.join(name), "old").unwrap();
    }
    let command = gd_arabic(&home)
        .arg("--data-dir")
        .arg(&data)
        .args(["links", "--out"])
        .arg(&folder)
        .assert();
    command.code(0).stderr("");
    assert_eq!(files(&folder)[1], DIC);
    let command = gd_arabic(&home)
        .args(["links", "--data-dir"])
        .arg(&data)
        .assert();
    command.code(0).stderr("");
    assert_eq!(files(&data.join("hunspell"))[1], DIC);
}

#[test]
fn the_settings_decide_about_roots_and_pronouns() {
    let home = home_with_dictionaries();
    let settings = home.path().join("settings.toml");
    let dic = |text: &str| {
        fs::write(&settings, text).unwrap();
        links(&home, &["--config", settings.to_str().unwrap()]).code(0);
        let [_, dic] = files(&home.path().join("data/gd-arabic/hunspell"));
        dic
    };
    assert_eq!(dic(""), DIC);
    // The root still has its own notation.
    let without_roots = "\
11
علي/!
علي/!\tst:على
كتاب/!
كتاب/!\tst:كِتَاب
كتب/!
كتب/!\tst:0 ك ت ب
كتب/!\tst:كتبه
مسؤول/!
مسؤول/!\tst:مسئول
مسئول/!
مسئول/!\tst:مسؤول
";
    assert_eq!(dic("include_root = false"), without_roots);
    let without_pronoun = DIC.replace("كتب/!\tst:كتبه\n", "").replace("16", "15");
    assert_eq!(dic("lane_dictionary = \"\""), without_pronoun);
    assert_eq!(dic("lane_dictionary = \"Salmone\""), without_pronoun);
    // The setting can be any part of the name, not only its beginning.
    assert_eq!(dic("lane_dictionary = \"test\""), DIC);
}

#[test]
fn the_report_names_the_longest_keys_and_what_is_missing() {
    let home = home_with_data(&mini_db());
    // Words of two letters. The first five have three spellings with vowel marks, the others one.
    let words = "ابتثجحخدذرزسشصضطظعغفق".chars().enumerate();
    let mut headwords: Vec<String> = Vec::new();
    for (place, letter) in words {
        let marks = if place < 5 { "َُِ" } else { "َ" };
        headwords.extend(marks.chars().map(|mark| format!("ك{mark}{letter}")));
    }
    // Two words with too many spellings, two headwords that cannot be written as a value, and one whose
    // key cannot be written.
    headwords.extend(vocalised(120));
    headwords.extend(vocalised(100).iter().map(|word| word.replace('ض', "ظ")));
    headwords.extend(["قلم #", "كِتَاب #", "كِتَاب/كُتُب"].map(String::from));
    let headwords: Vec<&str> = headwords.iter().map(String::as_str).collect();
    index_lists(&home, &[&headwords]);
    let command = links(&home, &["--report"]).code(0).stderr("");
    let stdout = stdout_of(&command);
    let (start, report) = stdout.split_once("keys with the most lines:\n").unwrap();
    let start: Vec<&str> = start.lines().collect();
    assert_eq!(start.len(), 5);
    assert_eq!(start[0], "keys: 24 written, 1 left out");
    assert_eq!(
        start[1],
        "lines: 233, of them 24 keys, 209 spellings, 0 twins, 0 roots, 0 root notations, \
         0 verbs with ه"
    );
    assert_eq!(start[2], "values left out: 2");
    assert_eq!(start[3], "keys cut by the limit: 2");
    let mut expected = String::new();
    for key in ["ضصث", "ظصث"] {
        expected.push_str(&format!("  lines: 90  collected: 89  key: {key}\n"));
    }
    for letter in "ابتثج".chars() {
        expected.push_str(&format!("  lines: 4  collected: 3  key: ك{letter}\n"));
    }
    // Twenty keys are shown.
    for letter in "حخدذرزسشصضطظع".chars() {
        expected.push_str(&format!("  lines: 2  collected: 1  key: ك{letter}\n"));
    }
    expected.push_str(
        "\
keys cut by the limit:
  lines lost: 31  key: ضصث
  lines lost: 11  key: ظصث
values left out:
  key: قلم  value: قلم #
  key: كتاب  value: كِتَاب #
",
    );
    assert_eq!(report, expected + REMINDER);

    // What there is nothing of is not in the report.
    let home = home_with_dictionaries();
    let command = links(&home, &["--report"]).code(0);
    let expected = "\
keys with the most lines:
  lines: 4  collected: 3  key: كتاب
  lines: 3  collected: 2  key: كتب
  lines: 3  collected: 2  key: مكتبة
  lines: 2  collected: 1  key: علي
  lines: 2  collected: 1  key: مسؤول
  lines: 2  collected: 1  key: مسئول
";
    assert!(stdout_of(&command).ends_with(&(expected.to_string() + REMINDER)));
}

#[test]
fn when_something_is_missing_the_old_table_stays() {
    let home = home_with_dictionaries();
    let folder = home.path().join("data/gd-arabic");
    links(&home, &[]).code(0);
    let old = files(&folder.join("hunspell"));

    // The place of the folder is taken by a file.
    let taken = home.path().join("file");
    fs::write(&taken, "").unwrap();
    let command = links(&home, &["--out", taken.to_str().unwrap()]);
    let stderr = stderr_of(&command.code(1).stdout(""));
    let expected = format!("gd-arabic links: cannot write {}/", taken.display());
    assert!(stderr.starts_with(&expected), "{stderr}");

    let index = folder.join("headwords.idx");
    fs::remove_file(&index).unwrap();
    let stderr = stderr_of(&links(&home, &[]).code(1).stdout(""));
    let expected = format!("gd-arabic links: cannot read {}: ", index.display());
    assert!(stderr.starts_with(&expected), "{stderr}");
    assert!(stderr.ends_with("; run gd-arabic index\n"), "{stderr}");
    assert_eq!(files(&folder.join("hunspell")), old);
}

/// The values of every key in the file. A line without a value stands for the key itself.
fn values_in(dic: &str) -> BTreeMap<String, BTreeSet<String>> {
    let (number, lines) = dic.split_once('\n').unwrap();
    assert_eq!(number.parse(), Ok(lines.lines().count()));
    let mut values: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in lines.lines() {
        let (key, value) = line.split_once("/!").unwrap();
        let value = match value {
            "" => key,
            _ => value.strip_prefix("\tst:").unwrap(),
        };
        let values = values.entry(key.to_string()).or_default();
        assert!(values.insert(value.to_string()), "{line}");
    }
    values
}

/// A tool of the package `hunspell`. It prints what the library gives GoldenDict for a word.
const ANALYZE: &str = "/usr/bin/analyze";

/// The values that it prints for each of these words with the table in this folder.
fn analyzed(folder: &Path, words: &[String]) -> BTreeMap<String, BTreeSet<String>> {
    let home = TempDir::new().unwrap();
    let list = home.path().join("words");
    fs::write(&list, words.join("\n") + "\n").unwrap();
    let command = Command::new(ANALYZE)
        .arg(folder.join("ar_GDARABIC.aff"))
        .arg(folder.join("ar_GDARABIC.dic"))
        .arg(&list)
        .assert();
    let stdout = stdout_of(&command.code(0).stderr(""));
    let mut values: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in stdout.lines() {
        if let Some(line) = line.strip_prefix("analyze(") {
            let (word, value) = line.split_once(") =  st:").unwrap();
            let values = values.entry(word.to_string()).or_default();
            values.insert(value.to_string());
        }
    }
    values
}

#[test]
fn the_hunspell_library_finds_every_value_that_was_written() {
    if !Path::new(ANALYZE).exists() {
        println!("skipped: there is no {ANALYZE}");
        return;
    }
    // Keys and values with characters that could have a meaning in the file.
    let odd = [
        "أتو|أتا",
        "0 ب ل و/ ب ل ي",
        "كتا\u{200D}ب",
        "كتاب.",
        " كِتَاب",
        "کتاب",
        "کِتاب",
        "ا-ب",
        "اَ-ب",
        "ا:ب",
        "اِ:ب",
        "ا'ب",
        "اُ'ب",
    ];
    let many = vocalised(120);
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    for (dictionaries, number) in [
        (&DICTIONARIES[..], 6),
        // Two words, three with a sign inside, two roots on both sides of a bar, two behind a zero,
        // and the word with many values.
        (&[("odd", &odd), ("many values", &many)], 10),
    ] {
        let home = home_with_data(&mini_db());
        index_named_lists(&home, dictionaries);
        links(&home, &[]).code(0);
        let folder = home.path().join("data/gd-arabic/hunspell");
        let written = values_in(&files(&folder)[1]);
        assert_eq!(written.len(), number, "{written:?}");
        // The keys as they are, and with a vowel mark on each letter.
        let with_marks = |key: &String| key.chars().flat_map(|c| [c, '\u{064E}']).collect();
        let marked: Vec<String> = written.keys().map(with_marks).collect();
        let mut words: Vec<String> = written.keys().chain(&marked).cloned().collect();
        words.push("قلب".to_string());
        let found = analyzed(&folder, &words);
        assert_eq!(found.len(), 2 * number);
        for ((key, values), marked) in written.iter().zip(&marked) {
            assert_eq!(&found[key], values);
            assert_eq!(&found[marked], values);
        }
    }
}
