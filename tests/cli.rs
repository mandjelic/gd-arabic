// SPDX-License-Identifier: GPL-3.0-or-later

//! The program as GoldenDict and people start it.

mod common;

use std::ffi::OsStr;
use std::fs::{self, File};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;

use assert_cmd::assert::Assert;
use assert_cmd::prelude::*;
use common::{
    files_below, gd_arabic, home_with_data, home_with_goldendict, index_lists, mini_db, write_db,
    GD_CONFIG,
};
use gd_arabic::gd::dictid::md5_hex;
use gd_arabic::headwords::Headwords;
use gd_arabic::morph::build::{build, Report};
use gd_arabic::morph::overrides::{LEMMA_PATCHES, ROOT_OVERRIDES};
use gd_arabic::morph::Morph;
use gd_arabic::order::{check_tables, table_keys};
use gd_arabic::render::MARKER;
use serde_json::{json, Value};
use tempfile::TempDir;

const COMMANDS: [&str; 9] = [
    "analyze",
    "lex",
    "build-data",
    "index",
    "links",
    "dict-id",
    "doctor",
    "anki-rewrite",
    "setup-anki",
];

fn run(args: &[&str]) -> Assert {
    gd_arabic(&TempDir::new().unwrap()).args(args).assert()
}

/// The text of the sentence in the page of a lookup that went well, as it is written there.
fn sentence_of(lookup: Assert) -> String {
    let html = stdout_of(&lookup.code(0).stderr(""));
    let start = format!(
        "<div class=\"gd-arabic\" dir=\"rtl\" lang=\"ar\"><div class=\"gda-sentence\">{MARKER}"
    );
    let sentence = html.strip_prefix(&start);
    let sentence = sentence.and_then(|rest| rest.split_once("</div>\n"));
    let (sentence, rest) = sentence.unwrap_or_else(|| panic!("no page: {html}"));
    assert!(!rest.contains("class=\"gd-arabic\""), "{html}");
    // The text is escaped, so every `<` begins a tag.
    let pieces = sentence.split('<');
    let texts = pieces.map(|piece| piece.split_once('>').map_or(piece, |(_, text)| text));
    texts.collect()
}

fn stdout_of(result: &Assert) -> String {
    String::from_utf8(result.get_output().stdout.clone()).unwrap()
}

fn stderr_of(result: &Assert) -> String {
    String::from_utf8(result.get_output().stderr.clone()).unwrap()
}

/// Checks that a lookup ended with the short message in the page, and that this message has `part`.
fn assert_error_page(result: Assert, part: &str) {
    let result = result.code(0).stderr("");
    let html = stdout_of(&result);
    let message = html
        .strip_prefix("<div class=\"gd-arabic gda-error\">gd-arabic: ")
        .and_then(|rest| rest.strip_suffix("</div>\n"))
        .unwrap_or_else(|| panic!("no error page: {html}"));
    assert!(message.contains(part), "{html}");
}

#[test]
fn a_lookup_without_arabic_prints_nothing() {
    for args in [
        &["--word", "x", "--sentence", "the cat"][..],
        &["--word", "猫", "--sentence", "猫が好き"],
        &["--word", "", "--sentence", ""],
        &["--word", "x"],
        &[],
    ] {
        run(args).code(0).stdout("").stderr("");
    }
}

/// The folders of a person who has compiled both indexes.
fn home_with_dictionaries(dictionaries: &[&[&str]]) -> TempDir {
    let home = home_with_data(&mini_db());
    index_lists(&home, dictionaries);
    home
}

#[test]
fn a_sentence_becomes_one_block() {
    let home = home_with_dictionaries(&[&["ذهب", "كتاب"]]);
    // Vowel marks, spaces and punctuation come back as they were written.
    for sentence in ["ذهب الطلاب إلى المكتبة", " قَرَأَ:  «كِتابًا»، ثُمَّ نامَ. "]
    {
        let args = ["--word", "كتاب", "--sentence", sentence];
        let lookup = gd_arabic(&home).args(args).assert();
        assert_eq!(sentence_of(lookup), sentence);
    }
}

#[test]
fn the_text_is_escaped_for_the_page_and_the_backslashes_of_the_search_bar_are_gone() {
    let home = home_with_dictionaries(&[&["كتاب"]]);
    let sentence = r"قرأ <b> كتابا\? \[1\]";
    let args = ["--word", "x", "--sentence", sentence];
    let lookup = gd_arabic(&home).args(args).assert();
    assert_eq!(sentence_of(lookup), "قرأ &lt;b&gt; كتابا? [1]");
}

#[test]
fn the_word_stands_in_for_a_sentence_without_arabic() {
    let home = home_with_dictionaries(&[&["كتاب"]]);
    for (args, expected) in [
        (&["--word", "كتاب"][..], "كتاب"),
        (&["--word", "كتاب", "--sentence", "book"], "كتاب"),
        // GoldenDict puts backslashes into the sentence only, so one in the word belongs to the word.
        (&["--word", r"كتاب\?"], r"كتاب\?"),
    ] {
        let lookup = gd_arabic(&home).args(args).assert();
        assert_eq!(sentence_of(lookup), expected);
    }
}

#[test]
fn a_word_may_look_like_an_option() {
    let home = home_with_dictionaries(&[&["كتاب"]]);
    let args = ["--word", "--help", "--sentence", "-كتاب"];
    let lookup = gd_arabic(&home).args(args).assert();
    assert_eq!(sentence_of(lookup), "-كتاب");
}

#[test]
fn wrong_arguments_of_a_lookup_become_a_message_in_the_page() {
    assert_error_page(run(&["--wrod", "كتاب"]), "--wrod");
    assert_error_page(run(&["--word", "كتاب", "<extra>"]), "&lt;extra&gt;");
    assert_error_page(run(&["--word"]), "--word");
}

#[test]
fn arguments_that_are_not_utf8() {
    let home = TempDir::new().unwrap();
    let broken = OsStr::from_bytes(b"\xD9\xFF");
    let lookup = gd_arabic(&home).arg("--word").arg(broken).assert();
    assert_error_page(lookup, "unicode");
    gd_arabic(&home).arg(broken).assert().code(2).stdout("");
}

#[test]
fn build_data_compiles_the_database_into_the_data_folder() {
    let home = TempDir::new().unwrap();
    let db = write_db(&home, &mini_db());
    let expected = home.path().join("expected.idx");
    let Report { counts, warnings } = build(&db, &expected, LEMMA_PATCHES, ROOT_OVERRIDES).unwrap();

    let command = gd_arabic(&home)
        .args(["build-data", "--db"])
        .arg(&db)
        .assert();
    let command = command.code(0);
    // The data folder was not there before.
    let index = home.path().join("data/gd-arabic/morph.idx");
    assert!(fs::read(&index).unwrap() == fs::read(expected).unwrap());
    let used = |changes: &[usize]| changes.iter().filter(|&&number| number > 0).count();
    let sum = |changes: &[usize]| changes.iter().sum::<usize>();
    assert_eq!(
        stdout_of(&command).lines().collect::<Vec<_>>(),
        [
            format!(
                "prefixes: {} entries, {} keys",
                counts.prefixes.entries, counts.prefixes.keys
            ),
            format!(
                "suffixes: {} entries, {} keys",
                counts.suffixes.entries, counts.suffixes.keys
            ),
            format!(
                "stems: {} entries, {} keys",
                counts.stems.entries, counts.stems.keys
            ),
            format!(
                "pairs: {} prefix-stem, {} stem-suffix, {} prefix-suffix",
                counts.pairs_ab, counts.pairs_bc, counts.pairs_ac
            ),
            format!(
                "lexemes: {}, {} of them with a masked root",
                counts.lexemes, counts.masked_lexemes
            ),
            format!(
                "corrected names: {} of {}, {} stem lines",
                used(&counts.patched_lines),
                LEMMA_PATCHES.len(),
                sum(&counts.patched_lines)
            ),
            format!(
                "corrected roots: {} of {}, {} lexemes",
                used(&counts.overridden_lexemes),
                ROOT_OVERRIDES.len(),
                sum(&counts.overridden_lexemes)
            ),
            format!("written to {}", index.display()),
        ]
    );
    // The small database has hardly any of the words that the corrections are for, neither those of
    // the database itself nor those of the order of the readings.
    let missing = check_tables(&Morph::open(&index).unwrap(), &table_keys());
    assert!(!warnings.is_empty() && !missing.is_empty());
    let missing = missing.iter().map(|lexeme| {
        format!(
            "the order of the readings names a lexeme that the database does not have: {lexeme}"
        )
    });
    let expected = warnings.into_iter().chain(missing);
    let expected = expected.map(|warning| format!("gd-arabic build-data: warning: {warning}\n"));
    assert_eq!(stderr_of(&command), expected.collect::<String>());
}

#[test]
fn build_data_and_lex_use_the_folder_of_data_dir() {
    let home = TempDir::new().unwrap();
    let db = write_db(&home, &mini_db());
    let folder = home.path().join("other/folder");
    let command = gd_arabic(&home)
        .args(["build-data", "--db"])
        .arg(db)
        .arg("--data-dir")
        .arg(&folder)
        .assert();
    command.code(0);
    assert!(folder.join("morph.idx").exists());
    assert!(!home.path().join("data").exists());

    let command = gd_arabic(&home)
        .arg("--data-dir")
        .arg(folder)
        .args(["lex", "قال"])
        .assert();
    command
        .code(0)
        .stdout("قال\tverb\tق#ل|WYH\tsay\n")
        .stderr("");
}

#[test]
fn build_data_uses_local_root_evidence_and_preserves_the_index_on_bad_input() {
    let home = TempDir::new().unwrap();
    let db = write_db(&home, &mini_db());
    let evidence = home.path().join("roots.tsv");
    let index = home.path().join("data/gd-arabic/morph.idx");
    let build = || {
        gd_arabic(&home)
            .args(["build-data", "--db"])
            .arg(&db)
            .arg("--root-evidence")
            .arg(&evidence)
            .assert()
    };
    fs::write(
        &evidence,
        "buckwalter\tقالَ\tverb\tقول\ncontemporary\tقال\t-\tقول\n",
    )
    .unwrap();
    build().success();
    gd_arabic(&home)
        .args(["lex", "قال"])
        .assert()
        .success()
        .stdout("قال\tverb\tق#ل|W\tsay\n");
    let original = fs::read(&index).unwrap();
    fs::write(&evidence, "buckwalter\tقالَ\tverb\t?\n").unwrap();
    let failed = build().failure();
    assert!(stderr_of(&failed).contains("bad dictionary root on line 1"));
    assert_eq!(fs::read(index).unwrap(), original);
}

#[test]
fn build_data_without_a_database_that_can_be_read() {
    let home = TempDir::new().unwrap();
    let missing = home.path().join("missing.db");
    let command = gd_arabic(&home)
        .args(["build-data", "--db"])
        .arg(&missing)
        .assert();
    let stderr = stderr_of(&command.code(1).stdout(""));
    let expected = format!("gd-arabic build-data: cannot read {}: ", missing.display());
    assert!(stderr.starts_with(&expected), "{stderr}");

    let db = write_db(&home, "###DEFINES###\n");
    let command = gd_arabic(&home)
        .args(["build-data", "--db"])
        .arg(&db)
        .assert();
    command.code(1).stdout("").stderr(format!(
        "gd-arabic build-data: {}: ###DEFAULTS### is missing\n",
        db.display()
    ));
    assert!(!home.path().join("data").exists());
}

#[test]
fn lex_prints_the_lexemes_of_a_dictionary_form() {
    // A third `أَمْر` that differs from the second one only in the number of its sense.
    let order = "\tnoun\tdiac:أَمْر lex:أَمْر_3 root:#.م.ر pattern:أَ2ْ3 gloss:order pos:noun\n";
    let database = mini_db().replace("###TABLE AB###", &format!("امر{order}###TABLE AB###"));
    let home = home_with_data(&database);
    for (words, expected) in [
        (&["قال"][..], "قال\tverb\tق#ل|WYH\tsay\n"),
        // Vowel marks do not count.
        (&["كِتابٌ"], "كِتاب\tnoun\tكتب\tbook\n"),
        // The database writes this word with an alef wasla.
        (&["استطاع"], "اِسْتَطاع\tverb\tط#ع|WYH\tcould\n"),
        (&["ٱستطاع"], "اِسْتَطاع\tverb\tط#ع|WYH\tcould\n"),
        // Equal lines are printed once.
        (
            &["أمر"],
            "أَمْر\tnoun\t#مر|HWY\tmatter\nأَمْر\tnoun\t#مر|HWY\torder\n",
        ),
        (
            &["قال", "باع", "قال"],
            "قال\tverb\tق#ل|WYH\tsay\nباع\tnoun\tب#ع|WYH\tfathom\nباع\tverb\tب#ع|YWH\tsell\n",
        ),
        // No dictionary form: not in the database, a plural, without its hamza.
        (&["سمكة", "طلاب", "امر"], ""),
    ] {
        let command = gd_arabic(&home).arg("lex").args(words).assert();
        command.code(0).stdout(expected).stderr("");
    }
}

/// The output of `analyze --format json`.
fn json_lines(home: &TempDir, args: &[&str]) -> Vec<Value> {
    let command = gd_arabic(home).arg("analyze").args(args).assert();
    let stdout = stdout_of(&command.code(0).stderr(""));
    let lines = stdout.lines();
    lines.map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn analyze_shows_the_readings_of_every_word() {
    let home = home_with_data(&mini_db());
    let expected = "\
token: قال  form: قال
  1. lemma: قال  key: قال  pos: verb  label: verb  rootinfo: ق#ل|WYH  lexemes: قال-u_1
     gloss: say
     seg: قال  parts: 1  respelled: no  rescued: no  marks: 0  closed: no  score: -2.30

token: وَاكْتُبِي  form: وَاكْتُبِي
  1. lemma: كَتَب  key: كتب  pos: verb  label: verb  rootinfo: كتب  lexemes: كَتَب-u_1
     gloss: write
     seg: و + اكتبي  parts: 2  respelled: yes  rescued: yes  marks: 4  closed: no  score: -7.20

token: سمكة  form: سمكة
  no reading

token: ډال  form: none
  no reading

token: امر  form: امر
  1. lemma: أَمْر  key: أمر  pos: noun  label: noun  rootinfo: #مر|HWY  lexemes: أَمْر_1, أَمْر_2
     gloss: matter · order
     seg: أمر  parts: 1  respelled: yes  rescued: no  marks: 0  closed: no  score: -5.30

token: إلى  form: إلى
  1. lemma: إِلَى  key: إلى  pos: prep  label: preposition  rootinfo: #ل#|HW:1001,HY:1001,HH:1001,WW:0,WY:0,WH:0,YW:0,YY:0,YH:0  lexemes: إِلَى_1
     gloss: to
     seg: إلى  parts: 1  respelled: no  rescued: no  marks: 0  closed: yes  score: -2.00

token: تلفاز  form: تلفاز
  1. lemma: تِلْفاز  key: تلفاز  pos: noun  label: noun  rootinfo: none  lexemes: تِلْفاز_1
     gloss: television
     seg: تلفاز  parts: 1  respelled: no  rescued: no  marks: 0  closed: no  score: -5.00

";
    let words = [
        "analyze",
        "قال: «وَاكْتُبِي",
        "سمكة» (x)",
        "ډال",
        "امر",
        "إلى",
        "تلفاز؟",
    ];
    for format in [&[][..], &["--format", "text"]] {
        let command = gd_arabic(&home).args(words).args(format).assert();
        command.code(0).stdout(expected).stderr("");
    }
    let nothing = gd_arabic(&home).args(["analyze", "x", "12"]).assert();
    nothing.code(0).stdout("").stderr("");
}

#[test]
fn analyze_prints_json_for_other_programs() {
    let home = home_with_data(&mini_db());
    let words = json_lines(&home, &["--format", "json", "اكتبي\nأمر", "\"ډال\""]);
    let tokens: Vec<_> = words.iter().map(|word| &word["token"]).collect();
    assert_eq!(tokens, ["اكتبي", "أمر", "ډال"]);
    assert_eq!(
        words[0],
        json!({
            "token": "اكتبي",
            "form": "اكتبي",
            "rescued": true,
            "lexemes": [{
                "lexfull": "كَتَب-u_1", "pos": "verb", "root": "ك.ت.ب", "marks": 0,
                "exact": false, "closed": false, "score": -5.7, "diac": "تَكْتُبِي",
            }],
            "readings": [{
                "lemma": "كَتَب", "key": "كتب", "pos": "verb", "label": "verb", "rootinfo": "كتب",
                "lexemes": ["كَتَب-u_1"], "gloss": "write", "seg": "اكتبي", "parts": 1,
                "respelled": true, "rescued": true, "marks": 0, "closed": false, "score": -5.7,
            }],
        })
    );
    assert_eq!(words[1]["lexemes"].as_array().unwrap().len(), 2);
    assert_eq!(words[1]["readings"].as_array().unwrap().len(), 1);
    let nothing = json!({
        "token": "ډال", "form": null, "rescued": false, "lexemes": [], "readings": [],
    });
    assert_eq!(words[2], nothing);
}

#[test]
fn analyze_reads_the_texts_from_a_file() {
    let home = home_with_data(&mini_db());
    let file = home.path().join("texts");
    fs::write(&file, "قال كتاب\r\n\nx\nكت\nاب\nأمر").unwrap();
    let file = file.to_str().unwrap();
    let words = json_lines(&home, &["--format", "json", "--lines", file]);
    let tokens: Vec<_> = words.iter().map(|word| &word["token"]).collect();
    assert_eq!(tokens, ["قال", "كتاب", "كت", "اب", "أمر"]);
    assert_eq!(words[4], json_lines(&home, &["--format", "json", "أمر"])[0]);

    let command = gd_arabic(&home).args(["analyze", "--lines", file]).assert();
    let stdout = stdout_of(&command.code(0).stderr(""));
    assert_eq!(stdout.matches("token: ").count(), 5);

    let command = gd_arabic(&home)
        .args(["analyze", "--lines", "/no/such/file"])
        .assert();
    let stderr = stderr_of(&command.code(1).stdout(""));
    let expected = "gd-arabic analyze: cannot read /no/such/file: ";
    assert!(stderr.starts_with(expected), "{stderr}");
}

#[test]
fn analyze_shows_where_the_links_lead_and_what_a_lookup_selects() {
    let home = home_with_dictionaries(&[&["علم", "قول", "ق ي ل"], &["كتاب", "كتب"]]);
    let command = gd_arabic(&home)
        .args(["analyze", "--word", "عَلَم", "قال: العلم", "سمكة"])
        .assert();
    let expected = "\
token: قال  form: قال  target: قول  selected: no
  1. lemma: قال  key: قال  pos: verb  label: verb  rootinfo: ق#ل|WYH  lexemes: قال-u_1
     gloss: say
     seg: قال  parts: 1  respelled: no  rescued: no  marks: 0  closed: no  score: -2.30
     content: no  chosen: yes  active: no  roots: قول | قيل

token: العلم  form: العلم  target: علم  selected: yes
  1. lemma: عِلْم  key: علم  pos: noun  label: noun  rootinfo: علم  lexemes: عِلْم_1
     gloss: science
     seg: ال + علم  parts: 2  respelled: no  rescued: no  marks: 0  closed: no  score: -4.00
     content: yes  chosen: yes  active: no  roots: علم
  2. lemma: عَلَم  key: علم  pos: noun  label: noun  rootinfo: علم  lexemes: عَلَم_1
     gloss: flag
     seg: ال + علم  parts: 2  respelled: no  rescued: no  marks: 0  closed: no  score: -5.10
     content: yes  chosen: no  active: yes  roots: علم

token: سمكة  form: سمكة  target: none  selected: no
  no reading

";
    command.code(0).stdout(expected).stderr("");

    let words = json_lines(&home, &["--format", "json", "--word", "عَلَم", "العلم سمكة"]);
    assert_eq!(
        words[0],
        json!({
            "token": "العلم",
            "form": "العلم",
            "rescued": false,
            "target": "علم",
            "selected": true,
            "lexemes": [
                {
                    "lexfull": "عِلْم_1", "pos": "noun", "root": "ع.ل.م", "marks": 0,
                    "exact": true, "closed": false, "score": -4.0, "diac": "العِلْم",
                },
                {
                    "lexfull": "عَلَم_1", "pos": "noun", "root": "ع.ل.م", "marks": 0,
                    "exact": true, "closed": false, "score": -5.1, "diac": "العَلَم",
                },
            ],
            "readings": [
                {
                    "lemma": "عِلْم", "key": "علم", "pos": "noun", "label": "noun",
                    "rootinfo": "علم", "lexemes": ["عِلْم_1"], "gloss": "science",
                    "seg": "ال + علم", "parts": 2, "respelled": false, "rescued": false,
                    "marks": 0, "closed": false, "score": -4.0,
                    "content": true, "chosen": true, "active": false, "roots": [["علم"]],
                },
                {
                    "lemma": "عَلَم", "key": "علم", "pos": "noun", "label": "noun",
                    "rootinfo": "علم", "lexemes": ["عَلَم_1"], "gloss": "flag",
                    "seg": "ال + علم", "parts": 2, "respelled": false, "rescued": false,
                    "marks": 0, "closed": false, "score": -5.1,
                    "content": true, "chosen": false, "active": true, "roots": [["علم"]],
                },
            ],
        })
    );
    // What is not there is said as well.
    let nothing = json!({
        "token": "سمكة", "form": "سمكة", "rescued": false, "target": null, "selected": false,
        "lexemes": [], "readings": [],
    });
    assert_eq!(words[1], nothing);
    // A lookup looks at the first 400 words only.
    let text = "قال ".repeat(401);
    let words = json_lines(&home, &["--format", "json", &text]);
    assert_eq!(words.len(), 401);
    assert_eq!(words[400], words[0]);
    let word = &json_lines(&home, &["--format", "json", "هذا"])[0];
    assert_eq!(word["readings"][0]["roots"], json!([]));
    assert_eq!(word["readings"][0]["content"], json!(false));
}

#[test]
fn analyze_takes_its_texts_for_one_sentence_and_the_lines_of_a_file_for_many() {
    let home = home_with_dictionaries(&[&["كتب", "مكتبة"]]);
    // The first text has a word with the root `كتب`, the second one a word that links to `كتب`.
    let texts = ["المكتبة هذا", "يكتب هذا"];
    let selected = |args: &[&str]| {
        let args = [&["--format", "json"], args].concat();
        let words = json_lines(&home, &args).into_iter();
        let selected = words.filter(|word| word["selected"] == true);
        let tokens = selected.map(|word| word["token"].as_str().unwrap().to_string());
        tokens.collect::<Vec<_>>()
    };
    assert_eq!(selected(&["--word", "كتب", texts[0], texts[1]]), ["يكتب"]);
    assert_eq!(selected(&["--word", "كتب", &texts.join("\n")]), ["يكتب"]);
    assert_eq!(selected(&texts), [""; 0]);
    let file = home.path().join("texts");
    fs::write(&file, texts.join("\n")).unwrap();
    let file = file.to_str().unwrap();
    let both = ["المكتبة", "يكتب"];
    assert_eq!(selected(&["--word", "كتب", "--lines", file]), both);
}

#[test]
fn analyze_needs_no_headword_index() {
    let home = home_with_data(&mini_db());
    let without_word = json_lines(&home, &["--format", "json", "كتاب"]);
    let with_word = json_lines(&home, &["--format", "json", "--word", "كتاب", "كتاب"]);
    assert_eq!(with_word, without_word);
    assert!(without_word[0].get("target").is_none());
}

#[test]
fn a_command_takes_no_broken_headword_index() {
    let home = home_with_dictionaries(&[&["كتاب", "مكتبة"]]);
    let index = home.path().join("data/gd-arabic/headwords.idx");
    let good = fs::read(&index).unwrap();
    // The version is part of the first eight bytes. The other change is in a part of the file that
    // the analysis of this word does not read.
    let outdated = [b"GDAR0000", &good[8..]].concat();
    let mut damaged = good.clone();
    let spelling = "مكتبة".as_bytes();
    let mut places = good.windows(spelling.len());
    let first = places.position(|bytes| bytes == spelling).unwrap();
    damaged[first + spelling.len()] = 0;
    for (content, message) in [
        (outdated, "was built by another version"),
        (damaged, "is damaged"),
    ] {
        fs::write(&index, content).unwrap();
        for args in [&["analyze", "كتاب"][..], &["links"]] {
            let command = gd_arabic(&home).args(args).assert();
            command.code(1).stdout("").stderr(format!(
                "gd-arabic {}: headwords.idx {message}: run gd-arabic index\n",
                args[0]
            ));
        }
    }
}

#[test]
fn analyze_can_show_the_analyzer_itself() {
    let home = home_with_data(&mini_db());
    // Every argument is one word, whatever is in it.
    let args = ["--format", "raw", "كتب", "كتاب كتاب", "كتاب؟", ""];
    let words = json_lines(&home, &args);
    let seen: Vec<_> = words
        .iter()
        .map(|word| (&word["input"], &word["class"], &word["n_analyses"]))
        .collect();
    let expected = [
        json!(["كتب", "ar", 3]),
        json!(["كتاب كتاب", "foreign", 0]),
        json!(["كتاب؟", "has_punc", 0]),
        json!(["", "empty", 0]),
    ];
    assert_eq!(json!(seen), json!(expected));
    assert_eq!(words[0]["analyses"][0]["diac"], "كُتُب");
}

#[test]
fn index_reads_the_headword_lists_of_goldendict() {
    let home = home_with_goldendict();
    let of_goldendict = || ["config", "cache"].map(|folder| files_below(&home.path().join(folder)));
    let before = of_goldendict();
    let command = gd_arabic(&home).arg("index").assert();
    let command = command.code(0).stderr("");
    // The data folder was not there before.
    let index = home.path().join("data/gd-arabic/headwords.idx");
    let expected = format!(
        "\
Dictionary A: 3 headwords, of them 3 words, 0 root notations, 0 phrases, 0 other, 0 not Arabic or too long
B & Sons: 3 headwords, of them 1 words, 1 root notations, 1 phrases, 0 other, 0 not Arabic or too long
Dictionary C: 4 headwords, of them 0 words, 1 root notations, 0 phrases, 1 other, 2 not Arabic or too long
Voice: no headword list (not indexed yet: start GoldenDict once and let it finish; or a kind of dictionary without one)
dictionaries: 3 read, 1 without a headword list
headwords: 10 read, of them 4 words, 2 root notations, 1 phrases, 1 other, 2 not Arabic or too long
index: 4 spellings of 3 words, 1 roots
written to {}
",
        index.display()
    );
    assert_eq!(stdout_of(&command), expected);
    let headwords = Headwords::open(&index).unwrap();
    assert_eq!(headwords.word_keys(), ["قلم", "كتاب", "كتب"]);
    assert_eq!(headwords.root_keys(), ["كتب"]);
    // The files of GoldenDict are only read.
    assert!(of_goldendict() == before);
}

#[test]
fn index_takes_the_group_and_the_files_that_it_is_told_to_take() {
    let home = home_with_goldendict();
    let without_list = "Dictionary D: no headword list (";
    let named = gd_arabic(&home)
        .args(["index", "--group", "日本語"])
        .assert();
    let stdout = stdout_of(&named.code(0).stderr(""));
    assert!(stdout.starts_with(without_list), "{stdout}");
    let settings = home.path().join("settings.toml");
    fs::write(&settings, "group = \"日本語\"\n").unwrap();
    let command = gd_arabic(&home)
        .args(["index", "--config"])
        .arg(&settings)
        .assert();
    command.code(0).stdout(stdout).stderr("");

    // Without the default files, but with their new places.
    let [config, index] = ["config/goldendict/config", "cache/goldendict/index"].map(|path| {
        let new = home.path().join(path.replace('/', "-"));
        fs::rename(home.path().join(path), &new).unwrap();
        new
    });
    let missing = home.path().join("config/goldendict/config");
    let command = gd_arabic(&home).arg("index").assert().code(1).stdout("");
    let stderr = stderr_of(&command);
    let expected = format!("gd-arabic index: cannot read {}: ", missing.display());
    assert!(stderr.starts_with(&expected), "{stderr}");
    let command = gd_arabic(&home)
        .args(["index", "--gd-config"])
        .arg(&config)
        .arg("--gd-index-dir")
        .arg(index)
        .assert();
    let stdout = stdout_of(&command.code(0).stderr(""));
    let expected = "\ndictionaries: 3 read, 1 without a headword list\n";
    assert!(stdout.contains(expected), "{stdout}");

    let command = gd_arabic(&home)
        .args(["index", "--group", "Arabisch", "--gd-config"])
        .arg(&config)
        .assert();
    command.code(1).stdout("").stderr(format!(
        "gd-arabic index: {} has no group \"Arabisch\"; its groups are: 日本語, Arabic\n",
        config.display()
    ));
}

#[test]
fn index_never_shows_the_secrets_in_the_settings_of_goldendict() {
    let home = home_with_goldendict();
    let config = home.path().join("config/goldendict/config");
    let list = home.path().join("cache/goldendict/index");
    let list = list.join(format!("{}_HW_x", "a".repeat(32)));
    let outputs = |args: &[&str], status| {
        let command = gd_arabic(&home).arg("index").args(args).assert();
        let command = command.code(status);
        stdout_of(&command) + &stderr_of(&command)
    };
    let mut seen = outputs(&[], 0);
    seen += &outputs(&["--group", "Arabisch"], 1);
    fs::write(&list, "no headword list").unwrap();
    seen += &outputs(&[], 1);
    // An error in the line of a secret, and a file that was cut off behind one.
    fs::write(&config, GD_CONFIG.replace("SECRET-KEY", "&SECRET-KEY;")).unwrap();
    seen += &outputs(&[], 1);
    let end = GD_CONFIG.find("SECRET-COMMAND").unwrap();
    fs::write(&config, &GD_CONFIG[..end + 9]).unwrap();
    seen += &outputs(&[], 1);
    assert!(
        !seen.contains("SECRET") && !seen.contains("speak"),
        "{seen}"
    );
    assert_eq!(seen.matches("gd-arabic index: ").count(), 4, "{seen}");
}

#[test]
fn index_can_read_the_headwords_from_text_files() {
    let home = TempDir::new().unwrap();
    let lists = home.path().join("lists");
    fs::create_dir(&lists).unwrap();
    fs::write(lists.join("two.txt"), "ك ت ب\nكتاب\nbook\n").unwrap();
    fs::write(lists.join("one.txt"), "كِتَاب\nقلم\n").unwrap();
    let data = home.path().join("other/folder");
    let command = gd_arabic(&home)
        .args(["index", "--from-lists"])
        .arg(&lists)
        .arg("--data-dir")
        .arg(&data)
        .assert();
    command.code(0).stderr("").stdout(format!(
        "\
one.txt: 2 headwords, of them 2 words, 0 root notations, 0 phrases, 0 other, 0 not Arabic or too long
two.txt: 3 headwords, of them 1 words, 1 root notations, 0 phrases, 0 other, 1 not Arabic or too long
dictionaries: 2 read, 0 without a headword list
headwords: 5 read, of them 3 words, 1 root notations, 0 phrases, 0 other, 1 not Arabic or too long
index: 3 spellings of 2 words, 1 roots
written to {}
",
        data.join("headwords.idx").display()
    ));
    assert!(!home.path().join("data").exists());

    let command = gd_arabic(&home)
        .args(["index", "--from-lists"])
        .arg(home.path())
        .assert();
    command.code(1).stdout("").stderr(format!(
        "gd-arabic index: there is no .txt file in {}\n",
        home.path().display()
    ));
}

/// The id of a dictionary that is made of these files, whose names have to be in byte order.
fn id_of(files: &[String]) -> String {
    assert!(files.is_sorted(), "{files:?}");
    let names = files.iter().map(|file| format!("{file}\0"));
    md5_hex(names.collect::<String>().as_bytes())
}

#[test]
fn dict_id_prints_the_id_and_the_file_as_it_was_given() {
    let home = TempDir::new().unwrap();
    // A relative path is one from the working folder, which the system names without symbolic links.
    let folder = fs::canonicalize(home.path()).unwrap();
    let dicts = folder.join("dicts");
    fs::create_dir(&dicts).unwrap();
    for file in ["a b.mdx", "a b.mdd", "c.dsl.dz", "c_abrv.dsl"] {
        fs::write(dicts.join(file), "").unwrap();
    }
    symlink(&dicts, folder.join("link")).unwrap();
    let id = |files: [&str; 2]| {
        id_of(&files.map(|file| folder.join(file).to_str().unwrap().to_string()))
    };
    let expected = [
        ("dicts/a b.mdx", id(["dicts/a b.mdd", "dicts/a b.mdx"])),
        (
            "./dicts/../dicts//c.dsl.dz",
            id(["dicts/c.dsl.dz", "dicts/c_abrv.dsl"]),
        ),
        // GoldenDict takes a folder under the name that it was given.
        ("link/a b.mdx", id(["link/a b.mdd", "link/a b.mdx"])),
        // The link table needs its place in the group before it is written.
        ("new/ar_XY.aff", id(["new/ar_XY.aff", "new/ar_XY.dic"])),
    ];
    let command = gd_arabic(&home)
        .current_dir(&folder)
        .arg("dict-id")
        .args(expected.iter().map(|(file, _)| file))
        .assert();
    let lines = expected.map(|(file, id)| format!("{id}\t{file}\n"));
    command.code(0).stdout(lines.concat()).stderr("");

    // The same as one dictionary, which has the first file as its name here.
    let command = gd_arabic(&home)
        .current_dir(&dicts)
        .args(["dict-id", "--files", "c.dsl.dz", "a b.mdx"])
        .assert();
    let id = id(["dicts/a b.mdx", "dicts/c.dsl.dz"]);
    let line = format!("{id}\tc.dsl.dz\n");
    command.code(0).stdout(line).stderr("");
}

#[test]
fn dict_id_of_a_file_that_is_not_there() {
    let home = TempDir::new().unwrap();
    let there = home.path().join("there.mdx");
    fs::write(&there, "").unwrap();
    for (args, missing) in [
        (&[][..], "x.mdx"),
        (&[], "x.ifo"),
        (&[], "x.dsl"),
        (&["--files"], "x.aff"),
    ] {
        // No id is printed, not even that of the other file.
        let missing = home.path().join(missing);
        let command = gd_arabic(&home)
            .arg("dict-id")
            .args(args)
            .args([&there, &missing])
            .assert();
        let stderr = stderr_of(&command.code(1).stdout(""));
        let expected = format!("gd-arabic dict-id: cannot read {}: ", missing.display());
        assert!(stderr.starts_with(&expected), "{stderr}");
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
    }
}

/// GoldenDict's request for a note about this word. The names of the fields are those in `GD_CONFIG`.
fn note_about(word: &str) -> String {
    let fields = json!({"Expression": word, "Definition": "test", "Context": "ذهب الطلاب"});
    json!({"action": "addNote", "params": {"note": {"fields": fields}}}).to_string()
}

fn anki_rewrite(home: &TempDir, args: &[&str], request: String) -> Assert {
    let mut command = assert_cmd::Command::from_std(gd_arabic(home));
    let command = command.arg("anki-rewrite").args(args);
    command.write_stdin(request).assert()
}

#[test]
fn anki_rewrite_turns_a_request_into_another_one() {
    let home = home_with_dictionaries(&[&["طالب"]]);
    let [data, goldendict, settings] = ["data/gd-arabic", "goldendict", "settings"]
        .map(|name| home.path().join(name).to_str().unwrap().to_string());
    fs::write(&goldendict, GD_CONFIG).unwrap();
    fs::write(&settings, "[anki]\ndeck = \"My deck\"\n").unwrap();
    let args = [
        "--data-dir",
        &data,
        "--gd-config",
        &goldendict,
        "--config",
        &settings,
    ];
    // Without the options the files of this person would be used, and they have none.
    let nobody = TempDir::new().unwrap();
    let command = anki_rewrite(&nobody, &args, note_about("طالب"));
    let output = stdout_of(&command.code(0).stderr(""));
    assert!(
        output.ends_with("}\n") && output.lines().count() == 1,
        "{output}"
    );
    let note = serde_json::from_str::<Value>(&output).unwrap()["params"]["note"].take();
    assert_eq!(note["deckName"], "My deck");
    assert_eq!(note["fields"]["Sentence"], "ذهب <b>الطلاب</b>");
    assert_eq!(note["fields"]["Word"], "طالِب");

    let command = anki_rewrite(&nobody, &args, note_about("猫"));
    command.code(3).stdout("").stderr("");
    // A folder cannot be read, so there is no request.
    let mut command = gd_arabic(&nobody);
    let folder = File::open(home.path()).unwrap();
    let command = command.arg("anki-rewrite").stdin(folder).assert();
    command.code(3).stdout("").stderr("");
    let command = anki_rewrite(&nobody, &["--gd-config", &goldendict], note_about("طالب"));
    let stderr = stderr_of(&command.code(1).stdout(""));
    assert!(stderr.contains("run gd-arabic build-data"), "{stderr}");
}

/// The message becomes a part of the answer to GoldenDict. So it is one line, and whoever makes that answer
/// puts the name of the program in front of it.
#[test]
fn the_message_of_anki_rewrite_is_one_bare_line() {
    let home = home_with_goldendict();
    let run = |args: &[&str]| anki_rewrite(&home, args, note_about("كتاب")).stdout("");
    let stderr = stderr_of(&run(&["--data-dir", "/no\nfolder"]).code(1));
    assert!(
        stderr.starts_with("cannot read /no folder/morph.idx: "),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    let wrong = run(&["كتاب"]).code(2);
    wrong.stderr("unexpected argument \"كتاب\"\n");
    let wrong = run(&["--group", "Arabic"]).code(2);
    wrong.stderr("invalid option '--group'\n");
}

#[test]
fn without_the_compiled_file_a_command_says_what_to_do() {
    for args in [
        &["lex", "قال"][..],
        &["analyze", "قال"],
        &["analyze", "--format", "raw", "قال"],
        &["links"],
    ] {
        let home = TempDir::new().unwrap();
        let command = gd_arabic(&home).args(args).assert();
        let stderr = stderr_of(&command.code(1).stdout(""));
        let index = home.path().join("data/gd-arabic/morph.idx");
        let expected = format!("gd-arabic {}: cannot read {}: ", args[0], index.display());
        assert!(stderr.starts_with(&expected), "{stderr}");
        assert!(
            stderr.ends_with("; run gd-arabic build-data --db FILE\n"),
            "{stderr}"
        );
    }
}

#[test]
fn wrong_arguments_of_a_command() {
    for (args, message) in [
        (
            &["build-data"][..],
            "gd-arabic build-data: --db FILE is missing\n",
        ),
        (&["build-data", "--db"], "--db"),
        (&["build-data", "--db", "FILE", "extra"], "\"extra\""),
        (&["build-data", "--dd", "FILE"], "--dd"),
        (&["lex"], "gd-arabic lex: WORD is missing\n"),
        (&["lex", "--db", "FILE", "قال"], "--db"),
        (&["analyze"], "gd-arabic analyze: TEXT is missing\n"),
        (&["analyze", "--format", "json"], "TEXT is missing"),
        (
            &["analyze", "--lines", "FILE", "قال"],
            "give TEXT or --lines FILE, not both",
        ),
        (
            &["analyze", "--format", "raw", "--lines", "FILE"],
            "--format raw takes words, not --lines FILE",
        ),
        (
            &["analyze", "--format", "xml", "قال"],
            "\"xml\": the formats are text, json and raw",
        ),
        (
            &["analyze", "--format", "raw", "--word", "قال", "قال"],
            "--format raw shows no selection, so it takes no --word W",
        ),
        (&["analyze", "--db", "FILE", "قال"], "--db"),
        (&["index", "extra"], "\"extra\""),
        (&["index", "--db", "FILE"], "--db"),
        (&["index", "--from-lists"], "--from-lists"),
        (
            &["index", "--from-lists", "DIR", "--group", "Arabic"],
            "give --from-lists DIR or the options for GoldenDict's files, not both",
        ),
        (
            &["index", "--gd-config", "FILE", "--from-lists", "DIR"],
            "not both",
        ),
        (
            &["index", "--from-lists", "DIR", "--gd-index-dir", "DIR"],
            "not both",
        ),
        (&["links", "extra"], "\"extra\""),
        (&["links", "--out"], "--out"),
        (&["links", "--report=long"], "--report"),
        (&["links", "--group", "Arabic"], "--group"),
        (&["dict-id"], "gd-arabic dict-id: FILE is missing\n"),
        (&["dict-id", "--files"], "FILE is missing"),
        (&["dict-id", "--file", "x.mdx"], "--file"),
        (&["doctor", "extra"], "\"extra\""),
        (&["doctor", "--fix"], "--fix"),
    ] {
        let home = TempDir::new().unwrap();
        let command = gd_arabic(&home).args(args).assert().code(2).stdout("");
        let stderr = stderr_of(&command);
        assert!(
            stderr.starts_with(&format!("gd-arabic {}: ", args[0])),
            "{stderr}"
        );
        assert!(stderr.contains(message), "{stderr}");
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
    }
}

#[test]
fn an_unknown_command_prints_the_usage() {
    let result = run(&["analyse", "كتاب"]).code(2).stdout("");
    let stderr = stderr_of(&result);
    assert!(stderr.contains("\"analyse\""), "{stderr}");
    assert!(stderr.contains("usage: gd-arabic"), "{stderr}");
}

#[test]
fn help_and_version() {
    let help = stdout_of(&run(&["--help"]).code(0).stderr(""));
    for name in COMMANDS {
        assert!(help.contains(&format!("\n  {name} ")), "{name}\n{help}");
    }
    run(&["lex", "--help"]).code(0).stdout(help);
    run(&["--version"])
        .code(0)
        .stdout(concat!("gd-arabic ", env!("CARGO_PKG_VERSION"), "\n"))
        .stderr("");
}

#[test]
fn a_reader_that_has_gone_is_no_error() {
    for args in [&["--help"][..], &["--word", "كتاب"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        gd_arabic(&TempDir::new().unwrap())
            .args(args)
            .stdout(writer)
            .assert()
            .code(0)
            .stderr("");
    }
}

#[test]
fn a_mistake_in_the_settings_file() {
    let home = TempDir::new().unwrap();
    let folder = home.path().join("config/gd-arabic");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("config.toml"), "data_dri = \"/data\"\n").unwrap();

    let lookup = gd_arabic(&home).args(["--word", "كتاب"]).assert();
    assert_error_page(lookup, "`data_dri`");
    // Lookups in other languages are not disturbed.
    gd_arabic(&home)
        .args(["--word", "book"])
        .assert()
        .code(0)
        .stdout("");

    let command = gd_arabic(&home).arg("index").assert().code(1).stdout("");
    let stderr = stderr_of(&command);
    assert!(stderr.starts_with("gd-arabic index: "), "{stderr}");
    assert!(stderr.contains("`data_dri`"), "{stderr}");

    // With `--config` the file that it names is read instead.
    let named = home.path().join("named.toml");
    fs::write(&named, "gruop = \"Arabic\"\n").unwrap();
    let lookup = gd_arabic(&home)
        .args(["--word", "كتاب", "--config"])
        .arg(&named)
        .assert();
    assert_error_page(lookup, "`gruop`");
    let command = gd_arabic(&home)
        .args(["index", "--config"])
        .arg(&named)
        .assert();
    let stderr = stderr_of(&command.code(1).stdout(""));
    assert!(stderr.contains("`gruop`"), "{stderr}");
}

#[test]
fn guided_preview_does_not_write_settings_or_disclose_secrets() {
    let home = home_with_data(&mini_db());
    let config = home.path().join("config/goldendict/config");
    let index = home.path().join("cache/goldendict/index");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::create_dir_all(&index).unwrap();
    let xml = GD_CONFIG
        .replace(
            "/usr/share/hunspell",
            home.path()
                .join("data/gd-arabic/hunspell")
                .to_str()
                .unwrap(),
        )
        .replace("/dictionaries", home.path().join("dicts").to_str().unwrap());
    fs::write(&config, xml).unwrap();
    for (digit, word) in [("a", "الطلاب"), ("d", "日本語"), ("6", "قلم")] {
        fs::write(
            index.join(format!("{}_HW_x", digit.repeat(32))),
            common::headword_list(&[word]),
        )
        .unwrap();
    }
    let before = files_below(home.path());
    let output = gd_arabic(&home)
        .args(["setup", "--dry-run", "--dictionary", "Dictionary A"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(stdout.contains("Include Dictionary A"));
    assert!(!stdout.contains("Dictionary D") && !stdout.contains("Switched off"));
    assert!(
        !stdout.contains("SECRET") && !String::from_utf8_lossy(&output.stderr).contains("SECRET")
    );
    gd_arabic(&home)
        .args(["setup", "--dry-run", "--dictionary", "Switched off"])
        .assert()
        .failure();
    gd_arabic(&home)
        .args(["uninstall", "--dry-run"])
        .assert()
        .success();
    assert_eq!(before, files_below(home.path()));
}
