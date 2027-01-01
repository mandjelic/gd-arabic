// SPDX-License-Identifier: GPL-3.0-or-later

//! `gd-arabic doctor`: a set-up in which everything is in its place, and what the command says when one
//! thing is not.

mod common;

use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use assert_cmd::assert::Assert;
use assert_cmd::prelude::*;
use common::{files_below, gd_arabic, headword_list, home_with_goldendict, mini_db, write_db};
use gd_arabic::doctor::{examine, goldendict_start};
use gd_arabic::gd::dictid::md5_hex;
use gd_arabic::order::table_keys;
use gd_arabic::settings::{Options, Settings};
use gd_arabic::text::html_escape;
use tempfile::TempDir;

/// The lines for the folders of `SetUp`, with `~` for the folder of the person. The group has four
/// online dictionaries and one that is switched off. None of them has a headword list, and none has a line
/// here.
const GOOD: [&str; 22] = [
    "ok    database: morph.idx can be used",
    "ok    order of the readings: morph.idx has every word that it names",
    "ok    headwords: headwords.idx can be used",
    "ok    link table: it is not older than the two indexes",
    "ok    group: GoldenDict has \"Arabic\"",
    "ok    program: \"gd-arabic\" is at the top of the group and runs /bin/gd-arabic --word %GDWORD% \
     --sentence %GDSEARCH%",
    "ok    morphology: GoldenDict uses the link table",
    "ok    other morphology: the group has no other Arabic one",
    "ok    dictionaries: headwords.idx has those of the group as they are now",
    "ok    headword lists: every dictionary of the group has one",
    "ok    diacritics: GoldenDict does not ignore them",
    "ok    punctuation: GoldenDict ignores it",
    "ok    running GoldenDict: none has an old link table",
    "ok    router: ~/router.py uses gd-arabic anki-rewrite",
    "info  data folder: ~/data/gd-arabic",
    "info  morph.idx: 22 lexemes",
    "info  headwords.idx: 4 dictionaries, 3 words, 1 roots",
    "info  link table: 12 lines",
    "info  Anki address of GoldenDict: 127.0.0.1:8766",
    "info  Anki fields of GoldenDict: word = \"Expression\", text = \"Definition\", sentence = \"Context\"",
    "info  Arabic cards: deck = \"Arabic Mining\", model = \"Arabic Sentence\", word = \"Word\", \
     sentence = \"Sentence\", gloss = \"Gloss\", definition = \"Definition\", root = \"Root\", \
     info = \"Info\", audio = \"Audio\", allow_duplicate = true, tags = [\"gd-arabic\"]",
    "info  lane_dictionary = \"Sons\": \"B & Sons\"",
];

/// The program as the settings of GoldenDict name it. It need not be there.
const PROGRAM: &str = "/bin/gd-arabic";

/// The program that is tested, for the same place. The quotes keep its path together if there is a space
/// in it.
const TESTED_PROGRAM: &str = concat!('"', env!("CARGO_BIN_EXE_gd-arabic"), '"');

const LINK_TABLE: [&str; 2] = ["ar_GDARABIC.aff", "ar_GDARABIC.dic"];

/// What GoldenDict calls the link table, with the quotes that a line puts around it.
const LINK_TABLE_NAME: &str = "\"Arabic (GDARABIC) Morphology\"";

const MISSING: &str = "No such file or directory (os error 2)";

/// The folders of a person who has everything in its place.
struct SetUp {
    home: TempDir,
    table_keys: Vec<(&'static str, &'static str)>,
    running_since: Option<SystemTime>,
}

impl SetUp {
    fn new() -> SetUp {
        SetUp::with(PROGRAM, &mini_db())
    }

    /// The same with this program at the start of the command line, and with this morphology database.
    fn with(program: &str, database: &str) -> SetUp {
        let set_up = SetUp {
            home: home_with_goldendict(),
            // The real tables name words that the small database does not have.
            table_keys: vec![("كِتاب_1", "noun"), ("قال-u_1", "verb")],
            running_since: None,
        };
        fs::write(set_up.list("7"), headword_list(&["كتاب"])).unwrap();
        let folder = set_up.text_of("hunspell");
        set_up.change_config("/usr/share/hunspell", &folder);
        let id = morphology_id(&folder, "ar_GDARABIC");
        set_up.change_config("63feb382f48700beaec6c7f44029d627", &id);
        set_up.change_config(PROGRAM, &html_escape(program));
        fs::write(
            set_up.path("router.py"),
            "run([\"gd-arabic\", \"anki-rewrite\"])\n",
        )
        .unwrap();
        fs::create_dir(set_up.path("config/gd-arabic")).unwrap();
        set_up.write_settings(&format!(
            "lane_dictionary = \"Sons\"\n[anki]\nrouter_file = \"{}\"\n",
            set_up.text_of("router.py")
        ));
        fs::create_dir(set_up.path("hunspell")).unwrap();
        for name in LINK_TABLE {
            let link = set_up.path("hunspell").join(name);
            symlink(set_up.data("hunspell").join(name), link).unwrap();
        }
        let db = write_db(&set_up.home, database);
        set_up.run(&["build-data", "--db", db.to_str().unwrap()]);
        set_up.run(&["index"]);
        set_up.run(&["links"]);
        set_up
    }

    fn run(&self, args: &[&str]) {
        gd_arabic(&self.home).args(args).assert().code(0);
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    fn text_of(&self, name: &str) -> String {
        self.path(name).to_str().unwrap().to_string()
    }

    fn data(&self, name: &str) -> PathBuf {
        self.path("data/gd-arabic").join(name)
    }

    /// The headword list of the dictionary whose id consists of this one digit.
    fn list(&self, digit: &str) -> PathBuf {
        common::list_file(&self.path("cache/goldendict/index"), digit)
    }

    /// The entry of the link table in the group.
    fn link_table_in_group(&self) -> String {
        let id = morphology_id(&self.text_of("hunspell"), "ar_GDARABIC");
        format!("   <dictionary name=\"Arabic (GDARABIC) Morphology\">{id}</dictionary>\n")
    }

    fn write_settings(&self, text: &str) {
        fs::write(self.path("config/gd-arabic/config.toml"), text).unwrap();
    }

    fn change_config(&self, old: &str, new: &str) {
        let file = self.path("config/goldendict/config");
        let config = fs::read_to_string(&file).unwrap();
        assert_eq!(config.matches(old).count(), 1, "{old}");
        fs::write(file, config.replace(old, new)).unwrap();
    }

    fn lines(&self) -> Vec<String> {
        let settings = Settings::load(Options {
            config_file: Some(self.path("config/gd-arabic/config.toml")),
            data_dir: Some(self.path("data/gd-arabic")),
            gd_config: Some(self.path("config/goldendict/config")),
            gd_index_dir: Some(self.path("cache/goldendict/index")),
            group: None,
        });
        let program = Path::new(PROGRAM);
        let lines = examine(
            &settings.unwrap(),
            program,
            &self.table_keys,
            self.running_since,
        );
        let home = self.text_of("");
        let home = home.trim_end_matches('/');
        let lines = lines.iter().map(|line| line.to_string().replace(home, "~"));
        let lines: Vec<String> = lines.collect();
        for line in &lines {
            assert!(
                !line.contains("SECRET") && !line.contains("speak"),
                "{line}"
            );
        }
        lines
    }

    /// The lines that are not among the good ones, and behind them the names of the good ones that have
    /// no line any more.
    fn changes(&self) -> Vec<String> {
        // A check and a fact can have the same name.
        fn name(line: &str) -> (bool, &str) {
            let (level, text) = line.split_at(6);
            (level == "info  ", text.split(": ").next().unwrap())
        }
        let lines = self.lines();
        let gone = GOOD
            .iter()
            .filter(|good| !lines.iter().any(|line| name(line) == name(good)));
        let gone = gone.map(|good| format!("gone  {}", name(good).1));
        let new = lines.iter().filter(|line| !GOOD.contains(&line.as_str()));
        new.cloned().chain(gone).collect()
    }

    /// What changes with this change in the settings of GoldenDict, which is undone afterwards.
    fn changes_with(&self, old: &str, new: &str) -> Vec<String> {
        let file = self.path("config/goldendict/config");
        let before = fs::read(&file).unwrap();
        self.change_config(old, new);
        let changes = self.changes();
        fs::write(file, before).unwrap();
        changes
    }
}

/// The id of a morphology dictionary in this folder.
fn morphology_id(folder: &str, name: &str) -> String {
    let names = ["aff", "dic"].map(|ending| format!("{folder}/{name}.{ending}\0"));
    md5_hex(names.concat().as_bytes())
}

const SECOND: Duration = Duration::from_secs(1);

fn changed(file: &Path) -> SystemTime {
    fs::metadata(file).unwrap().modified().unwrap()
}

fn set_time(file: &Path, time: SystemTime) {
    File::open(file).unwrap().set_modified(time).unwrap();
}

/// Changes what is in a file, but not its time.
fn rewrite(file: &Path, content: impl AsRef<[u8]>) {
    let time = changed(file);
    fs::write(file, content).unwrap();
    set_time(file, time);
}

#[test]
fn everything_is_in_its_place() {
    assert_eq!(SetUp::new().lines(), GOOD);
}

#[test]
fn the_compiled_database_cannot_be_used() {
    let set_up = SetUp::new();
    let file = set_up.data("morph.idx");
    let good = fs::read(&file).unwrap();
    let changes = |mistake: &str| {
        [
            format!("FAIL  database: {mistake}").as_str(),
            // It has to be made again from the new file.
            "FAIL  link table: it is made from the two indexes: run gd-arabic links when both can be used",
            "gone  order of the readings",
            "gone  morph.idx",
        ]
        .map(String::from)
    };
    let hint = "run gd-arabic build-data --db FILE";
    // The version is part of the first eight bytes.
    rewrite(&file, [b"GDAR0000", &good[8..]].concat());
    let expected = changes(&format!("morph.idx was built by another version: {hint}"));
    assert_eq!(set_up.changes(), expected);
    rewrite(&file, &good[..good.len() / 2]);
    let expected = changes(&format!("morph.idx is damaged: {hint}"));
    assert_eq!(set_up.changes(), expected);
    fs::remove_file(&file).unwrap();
    let expected = format!("cannot read ~/data/gd-arabic/morph.idx: {MISSING}; {hint}");
    assert_eq!(set_up.changes(), changes(&expected));
}

#[test]
fn the_order_of_the_readings_names_a_word_that_is_not_in_the_database() {
    let mut set_up = SetUp::new();
    set_up.table_keys.push(("سَمَكَة_1", "noun"));
    let expected = "\
FAIL  order of the readings: morph.idx does not have 1 of the 3 words that it names (the first one is \
سَمَكَة_1 noun), because it was built from another version of the database: download the one that the \
README names and run gd-arabic build-data --db FILE";
    assert_eq!(set_up.changes(), [expected]);
}

#[test]
fn the_headword_index_cannot_be_used() {
    let set_up = SetUp::new();
    let file = set_up.data("headwords.idx");
    let good = fs::read(&file).unwrap();
    let changes = |mistake: &str| {
        [
            format!("FAIL  headwords: {mistake}").as_str(),
            "FAIL  link table: it is made from the two indexes: run gd-arabic links when both can be used",
            "gone  dictionaries",
            "gone  headwords.idx",
            "gone  lane_dictionary = \"Sons\"",
        ]
        .map(String::from)
    };
    let hint = "run gd-arabic index";
    rewrite(&file, [b"GDAR0000", &good[8..]].concat());
    let expected = changes(&format!(
        "headwords.idx was built by another version: {hint}"
    ));
    assert_eq!(set_up.changes(), expected);
    // The number behind a word says how many dictionaries have it. The file can be opened with a wrong
    // one, so only a look at everything in it finds this.
    let word = "قلم".as_bytes();
    let mut places = good.windows(word.len());
    let place = places.rposition(|bytes| bytes == word).unwrap() + word.len();
    let mut damaged = good.clone();
    damaged[place] = 0;
    rewrite(&file, damaged);
    let expected = changes(&format!("headwords.idx is damaged: {hint}"));
    assert_eq!(set_up.changes(), expected);
    fs::remove_file(&file).unwrap();
    let expected = format!("cannot read ~/data/gd-arabic/headwords.idx: {MISSING}; {hint}");
    assert_eq!(set_up.changes(), changes(&expected));
}

#[test]
fn the_headword_index_has_no_words() {
    let set_up = SetUp::new();
    for digit in ["a", "b", "c", "7"] {
        fs::write(set_up.list(digit), headword_list(&["book", "ك ت ب"])).unwrap();
    }
    set_up.run(&["index"]);
    set_up.run(&["links"]);
    let expected = [
        "FAIL  headwords: headwords.idx has no words: put your Arabic dictionaries into the group \
         \"Arabic\" and run gd-arabic index",
        "FAIL  link table: it is made from the two indexes: run gd-arabic links when both can be used",
        // For the words of the database that have this root.
        "info  link table: 8 lines",
        "gone  dictionaries",
        "gone  headwords.idx",
        "gone  lane_dictionary = \"Sons\"",
    ];
    assert_eq!(set_up.changes(), expected);
}

#[test]
fn a_file_of_the_link_table_is_missing() {
    for (name, lines) in [
        ("ar_GDARABIC.aff", &[][..]),
        ("ar_GDARABIC.dic", &["gone  link table"]),
    ] {
        let set_up = SetUp::new();
        fs::remove_file(set_up.data("hunspell").join(name)).unwrap();
        // The running GoldenDict cannot have an old table when there is none.
        let mistake = format!(
            "FAIL  link table: ~/data/gd-arabic/hunspell/{name} is missing: run gd-arabic links"
        );
        let expected = [&[mistake.as_str(), "gone  running GoldenDict"], lines].concat();
        assert_eq!(set_up.changes(), expected);
    }
}

#[test]
fn the_link_table_is_older_than_an_index() {
    for name in ["morph.idx", "headwords.idx"] {
        for old in LINK_TABLE {
            let set_up = SetUp::new();
            let index = set_up.data(name);
            let time = changed(&index) + 10 * SECOND;
            set_time(&index, time);
            for file in LINK_TABLE {
                set_time(&set_up.data("hunspell").join(file), time);
            }
            assert_eq!(set_up.changes(), [""; 0]);
            set_time(&set_up.data("hunspell").join(old), time - SECOND);
            let expected =
                format!("FAIL  link table: it is older than {name}: run gd-arabic links");
            assert_eq!(set_up.changes(), [expected]);
        }
    }
}

#[test]
fn the_settings_of_goldendict_cannot_be_read() {
    let set_up = SetUp::new();
    let file = set_up.path("config/goldendict/config");
    let changes = |mistake: &str| {
        [
            format!(
                "FAIL  GoldenDict: cannot read ~/config/goldendict/config: {mistake}; start GoldenDict \
                 once, or name its settings file with gd_config in config.toml"
            )
            .as_str(),
            "gone  group",
            "gone  program",
            "gone  morphology",
            "gone  other morphology",
            "gone  dictionaries",
            "gone  headword lists",
            "gone  diacritics",
            "gone  punctuation",
            "gone  Anki address of GoldenDict",
            "gone  Anki fields of GoldenDict",
        ]
        .map(String::from)
    };
    // It is cut off in the middle of what must not be shown.
    let good = fs::read_to_string(&file).unwrap();
    let end = good.find("SECRET-COMMAND").unwrap();
    fs::write(&file, &good[..end + 9]).unwrap();
    assert_eq!(set_up.changes(), changes("it is not valid XML"));
    fs::remove_file(&file).unwrap();
    assert_eq!(set_up.changes(), changes(MISSING));
}

#[test]
fn goldendict_does_not_have_the_group() {
    let set_up = SetUp::new();
    let changes = set_up.changes_with("name=\"Arabic\"", "name=\"Arabisch\"");
    let expected = [
        "FAIL  group: ~/config/goldendict/config has no group \"Arabic\"; its groups are: 日本語, Arabisch \
         (make it in Edit → Dictionaries → Groups, or name another one in config.toml)",
        "FAIL  program: \"gd-arabic\" is not used: it is not in the group \"Arabic\" (Edit → Dictionaries \
         → Groups)",
        "FAIL  morphology: \"Arabic (GDARABIC) Morphology\" is not in the group \"Arabic\" (Edit → \
         Dictionaries → Groups)",
        "gone  other morphology",
        "gone  dictionaries",
        "gone  headword lists",
    ];
    assert_eq!(changes, expected);
}

const IN_GROUP: &str =
    "   <dictionary name=\"gd-arabic\">11111111111111111111111111111111</dictionary>\n";

#[test]
fn no_entry_starts_the_program() {
    let set_up = SetUp::new();
    let expected = "\
FAIL  program: no entry starts this program: add one of the type Html (Edit → Dictionaries → Sources → \
Programs) with the command line /bin/gd-arabic --word %GDWORD% --sentence %GDSEARCH%, and put it at the \
top of the group \"Arabic\" (Edit → Dictionaries → Groups)";
    for command in [
        "/opt/gd-arabic",
        // GoldenDict finds this one only when the program is in its search path.
        "gd-arabic",
        "/bin/gd-arabic-old",
        "/bin/sh /bin/gd-arabic",
        "",
    ] {
        let changes = set_up.changes_with("/bin/gd-arabic ", &format!("{command} "));
        assert_eq!(changes, [expected], "{command}");
    }
}

#[test]
fn the_program_must_receive_both_lookup_placeholders() {
    let set_up = SetUp::new();
    let args = "--word %GDWORD% --sentence %GDSEARCH%";
    for bad in [
        "",
        "--word %GDWORD%",
        "--sentence %GDSEARCH%",
        "--word %GDSEARCH% --sentence %GDWORD%",
        "--word %GDWORD% --sentence %GDSEARCH% --sentence wrong",
        "--help --word %GDWORD% --sentence %GDSEARCH%",
        "--config &quot;--word %GDWORD%&quot; --sentence %GDSEARCH%",
    ] {
        let changes = set_up.changes_with(args, bad);
        assert_eq!(changes.len(), 1, "{bad}: {changes:?}");
        assert!(
            changes[0].starts_with("FAIL  program:") && changes[0].contains(args),
            "{bad}: {changes:?}"
        );
    }
    let valid = r#"--sentence "%GDSEARCH%" --config "/my files/config.toml" --word=%GDWORD%"#;
    let changes = set_up.changes_with(args, &html_escape(valid));
    assert_eq!(changes, [GOOD[5].replace(args, valid)]);
}

#[test]
fn the_entry_of_the_program_is_not_used() {
    let set_up = SetUp::new();
    let html = "enabled=\"1\" type=\"2\"";
    let programs = "Edit → Dictionaries → Sources → Programs";
    let groups = "Edit → Dictionaries → Groups";
    let changes = |mistakes: &str| {
        [format!(
            "FAIL  program: \"gd-arabic\" is not used: {mistakes}"
        )]
    };
    let disabled = format!("it is not enabled ({programs})");
    let found = set_up.changes_with(html, "enabled=\"0\" type=\"2\"");
    assert_eq!(found, changes(&disabled));
    let plain_text = format!("its type is not Html ({programs})");
    let found = set_up.changes_with(html, "enabled=\"1\" type=\"1\"");
    assert_eq!(found, changes(&plain_text));
    let outside = format!("it is not in the group \"Arabic\" ({groups})");
    assert_eq!(set_up.changes_with(IN_GROUP, ""), changes(&outside));
    // One line names every mistake.
    set_up.change_config(IN_GROUP, "");
    let found = set_up.changes_with(html, "enabled=\"0\" type=\"1\"");
    let all = [disabled, plain_text, outside].join("; ");
    assert_eq!(found, changes(&all));
}

/// Makes the change that puts this entry among the inactive dictionaries.
fn switched_off(entry: &str) -> [String; 2] {
    let list = "<inactiveDictionaries id=\"0\" name=\"\">\n".to_string();
    let longer = format!("{list}{entry}");
    [list, longer]
}

#[test]
fn the_program_or_the_link_table_is_among_the_inactive_dictionaries() {
    let set_up = SetUp::new();
    let [old, new] = switched_off(IN_GROUP);
    let place = "is among the inactive dictionaries (Edit → Dictionaries → Dictionaries)";
    let expected = format!("FAIL  program: \"gd-arabic\" is not used: it {place}");
    assert_eq!(set_up.changes_with(&old, &new), [expected]);
    let [old, new] = switched_off(&set_up.link_table_in_group());
    let expected = format!("FAIL  morphology: {LINK_TABLE_NAME} {place}");
    assert_eq!(set_up.changes_with(&old, &new), [expected]);
}

#[test]
fn the_program_is_not_the_first_of_the_group() {
    let set_up = SetUp::new();
    // GoldenDict does not show what is switched off, so this makes no difference.
    let off = "<dictionary name=\"Off\">66666666666666666666666666666666</dictionary>\n";
    let behind = |other: &str| format!("{other}{IN_GROUP}");
    assert_eq!(set_up.changes_with(IN_GROUP, &behind(off)), [""; 0]);
    set_up.change_config(IN_GROUP, "");
    let a = "<dictionary name=\"Dictionary A\">aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</dictionary>\n";
    let expected = "\
warn  program: \"gd-arabic\" is not at the top of the group \"Arabic\", so the sentence does not stand \
above the articles: move it there (Edit → Dictionaries → Groups)";
    assert_eq!(set_up.changes_with(a, &behind(a)), [expected]);
}

#[test]
fn of_several_entries_for_the_program_the_best_one_counts() {
    let set_up = SetUp::new();
    let programs = "<programs>\n";
    // Neither of the two others is used, and they stand before the one that is.
    let entry = |id: &str, name: &str, kind: &str| {
        format!(
            "<program id=\"{id}\" name=\"{name}\" commandLine=\"/bin/gd-arabic --word %GDWORD% --sentence %GDSEARCH%\" \
             enabled=\"1\" type=\"{kind}\" icon=\"\"/>\n"
        )
    };
    let more = entry("90", "Plain text", "1") + &entry("91", "Outside of the group", "2");
    let more = format!("{programs}{more}");
    assert_eq!(set_up.changes_with(programs, &more), [""; 0]);
    // Without the good one it is the one with the fewest mistakes.
    set_up.change_config(
        "enabled=\"1\" type=\"2\" icon=\"gd.svg\"",
        "enabled=\"0\" type=\"0\"",
    );
    let expected = "\
FAIL  program: \"Outside of the group\" is not used: it is not in the group \"Arabic\" (Edit → \
Dictionaries → Groups)";
    assert_eq!(set_up.changes_with(programs, &more), [expected]);
}

const TO_THE_FILES: &str = "(make links there to the files in ~/data/gd-arabic/hunspell)";

#[test]
fn the_link_table_is_not_in_the_folder_of_goldendict() {
    let set_up = SetUp::new();
    let [aff, dic] = LINK_TABLE.map(|name| set_up.path("hunspell").join(name));
    let content = fs::read(&dic).unwrap();
    let changes = |mistake: &str| [format!("FAIL  morphology: {mistake} {TO_THE_FILES}")];
    // Equal copies would do, but nothing keeps them up to date.
    fs::remove_file(&dic).unwrap();
    fs::write(&dic, &content).unwrap();
    assert_eq!(set_up.changes(), [""; 0]);
    let mut other = content.clone();
    *other.last_mut().unwrap() = b' ';
    for other in [&other[..], &content[1..], b""] {
        fs::write(&dic, other).unwrap();
        let expected = changes("out of date in ~/hunspell: ar_GDARABIC.dic");
        assert_eq!(set_up.changes(), expected);
    }
    fs::remove_file(&aff).unwrap();
    let mistakes = [
        format!("missing in ~/hunspell: ar_GDARABIC.aff {TO_THE_FILES}"),
        "out of date in ~/hunspell: ar_GDARABIC.dic".to_string(),
    ];
    assert_eq!(set_up.changes(), changes(&mistakes.join("; ")));
    fs::remove_file(&dic).unwrap();
    let expected = changes("missing in ~/hunspell: ar_GDARABIC.aff, ar_GDARABIC.dic");
    assert_eq!(set_up.changes(), expected);
    // A link to another place.
    symlink(set_up.path("elsewhere"), &aff).unwrap();
    symlink(set_up.data("hunspell/ar_GDARABIC.dic"), &dic).unwrap();
    let expected = changes("out of date in ~/hunspell: ar_GDARABIC.aff");
    assert_eq!(set_up.changes(), expected);
}

#[test]
fn goldendict_does_not_use_the_link_table() {
    let set_up = SetUp::new();
    let changes = |mistakes: &[&str]| [format!("FAIL  morphology: {}", mistakes.join("; "))];
    let sources = "Edit → Dictionaries → Sources → Morphology";
    let not_ticked = format!("{LINK_TABLE_NAME} is not ticked ({sources})");
    let ticked = "  <enabled>ar_GDARABIC</enabled>\n";
    assert_eq!(set_up.changes_with(ticked, ""), changes(&[&not_ticked]));

    let outside =
        format!("{LINK_TABLE_NAME} is not in the group \"Arabic\" (Edit → Dictionaries → Groups)");
    let in_group = set_up.link_table_in_group();
    assert_eq!(set_up.changes_with(&in_group, ""), changes(&[&outside]));
    // The id has to be made from the path in the settings, not from the one that the links lead to.
    let [id, other] = ["hunspell", "data/gd-arabic/hunspell"]
        .map(|folder| morphology_id(&set_up.text_of(folder), "ar_GDARABIC"));
    let found = set_up.changes_with(&id, &other);
    assert_eq!(found[..1], changes(&[&outside]));

    // A new GoldenDict has no such folder, no tick and no entry in the group.
    set_up.change_config(ticked, "");
    set_up.change_config(&in_group, "");
    let folder = format!("dictionariesPath=\"{}\"", set_up.text_of("hunspell"));
    let found = set_up.changes_with(&folder, "dictionariesPath=\"\"");
    let no_folder =
        format!("GoldenDict has no folder for morphology dictionaries: choose one ({sources})");
    assert_eq!(found, changes(&[&no_folder, &not_ticked, &outside]));
}

#[test]
fn the_group_has_another_morphology_dictionary_for_arabic() {
    let set_up = SetUp::new();
    let ticked = "  <enabled>ar_GDARABIC</enabled>\n";
    let folder = set_up.text_of("hunspell");
    let in_group = set_up.link_table_in_group();
    let entry = |name: &str| {
        let id = morphology_id(&folder, name);
        format!("<dictionary name=\"Morphology of {name}\">{id}</dictionary>\n")
    };
    // One for another language, and an Arabic one that is not in the group.
    set_up.change_config(
        ticked,
        &format!("{ticked}<enabled>ar</enabled><enabled>ar_SA</enabled>"),
    );
    let add = |entries: &str| set_up.changes_with(&in_group, &format!("{in_group}{entries}"));
    assert_eq!(add(&entry("ja_JP")), [""; 0]);
    let expected = |names: &str| {
        format!(
            "warn  other morphology: the group has {names} as well: take it out (Edit → Dictionaries → \
             Groups), because it adds stems that are not dictionary forms and a block \"Spelling \
             suggestions\""
        )
    };
    let one = "\"Morphology of ar\"";
    assert_eq!(add(&entry("ar")), [expected(one)]);
    let two = "\"Morphology of ar\", \"Morphology of ar_SA\"";
    assert_eq!(add(&(entry("ar") + &entry("ar_SA"))), [expected(two)]);
    // It does nothing when it is switched off.
    let [old, new] = switched_off(&entry("ar"));
    set_up.change_config(&old, &new);
    assert_eq!(add(&entry("ar")), [""; 0]);
}

#[test]
fn the_dictionaries_of_the_group_are_not_those_of_the_headword_index() {
    let set_up = SetUp::new();
    let changes = |differences: &str| {
        [format!(
            "FAIL  dictionaries: headwords.idx is out of date ({differences}): run gd-arabic index && \
             gd-arabic links, then restart GoldenDict"
        )]
    };
    let index = changed(&set_up.data("headwords.idx"));
    // GoldenDict has written a list again, or for the first time.
    set_time(&set_up.list("a"), index);
    assert_eq!(set_up.changes(), [""; 0]);
    set_time(&set_up.list("a"), index + SECOND);
    assert_eq!(set_up.changes(), changes("changed: \"Dictionary A\""));
    set_time(&set_up.list("a"), index);
    let good = fs::read(set_up.list("b")).unwrap();
    rewrite(&set_up.list("b"), headword_list(&["كتاب"]));
    assert_eq!(set_up.changes(), changes("changed: \"B & Sons\""));
    rewrite(&set_up.list("b"), good);

    let a = "   <dictionary name=\"Dictionary A\">aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</dictionary>\n";
    let d = "   <dictionary name=\"New one\">dddddddddddddddddddddddddddddddd</dictionary>\n";
    assert_eq!(
        set_up.changes_with(a, ""),
        changes("gone: \"Dictionary A\"")
    );
    let [old, new] = switched_off(a);
    assert_eq!(
        set_up.changes_with(&old, &new),
        changes("gone: \"Dictionary A\"")
    );
    // The new one is as old as the others, for example because it was in another group before.
    fs::write(set_up.list("d"), headword_list(&["قلم"])).unwrap();
    set_time(&set_up.list("d"), index);
    assert_eq!(
        set_up.changes_with(a, &format!("{a}{d}")),
        changes("new: \"New one\"")
    );
    // Everything at once. The names are in the order of the group.
    for digit in ["b", "c"] {
        set_time(&set_up.list(digit), index + SECOND);
    }
    let all = "new: \"New one\"; changed: \"B & Sons\", \"Dictionary C\"; gone: \"Dictionary A\"";
    assert_eq!(set_up.changes_with(a, d), changes(all));
}

fn without_list(name: &str) -> String {
    format!(
        "warn  headword lists: \"{name}\" has none. If it is made of files, start GoldenDict once, let it \
         finish, and run gd-arabic index && gd-arabic links. If it is a voice, Forvo, Lingua Libre or a \
         transliteration, there is nothing to do"
    )
}

#[test]
fn a_dictionary_without_a_headword_list() {
    let set_up = SetUp::new();
    // The id of the voice stands nowhere else in the settings of GoldenDict.
    fs::remove_file(set_up.list("7")).unwrap();
    fs::remove_file(set_up.list("c")).unwrap();
    let gone = "\
FAIL  dictionaries: headwords.idx is out of date (gone: \"Voice\", \"Dictionary C\"): run gd-arabic index \
&& gd-arabic links, then restart GoldenDict";
    let [voice, c] = ["Voice", "Dictionary C"].map(without_list);
    let found = set_up.changes();
    assert_eq!(found, [gone, &voice, &c]);
    // It stays so after the commands, and that is no mistake.
    set_up.run(&["index"]);
    set_up.run(&["links"]);
    let found = set_up.changes();
    assert_eq!(found[..2], [voice, c]);
    let facts = [
        "info  headwords.idx: 2 dictionaries, 3 words, 1 roots",
        "info  link table: 9 lines",
    ];
    assert_eq!(found[2..], facts);
}

#[test]
fn the_preferences_of_goldendict() {
    let set_up = SetUp::new();
    let expected = "\
warn  diacritics: GoldenDict ignores them, so it takes words for the same that differ in their vowel marks, \
and か for が: untick \"Ignore diacritics while searching\" (Edit → Preferences → Advanced)";
    let [old, new] = ["0", "1"].map(|on| format!("<ignoreDiacritics>{on}<"));
    assert_eq!(set_up.changes_with(&old, &new), [expected]);

    let [old, new] = ["1", "0"].map(|on| format!("<ignorePunctuation>{on}<"));
    set_up.change_config(&old, &new);
    let hint = "tick \"Ignore punctuation while searching\" (Edit → Preferences → Advanced)";
    let expected = format!(
        "FAIL  punctuation: GoldenDict does not ignore it, so a click does not show the entries of the \
         root: {hint}"
    );
    assert_eq!(set_up.changes(), [expected]);
    let settings = fs::read_to_string(set_up.path("config/gd-arabic/config.toml")).unwrap();
    set_up.write_settings(&format!("include_root = false\n{settings}"));
    let expected = format!(
        "warn  punctuation: GoldenDict does not ignore it, so it finds no word with a comma or a full stop \
         at its end: {hint}"
    );
    assert_eq!(set_up.changes(), [expected]);
}

#[test]
fn the_running_goldendict_has_an_old_link_table() {
    let mut set_up = SetUp::new();
    let [aff, dic] = LINK_TABLE.map(|name| set_up.data("hunspell").join(name));
    let written = changed(&dic);
    set_time(&aff, written);
    set_up.running_since = Some(written);
    assert_eq!(set_up.changes(), [""; 0]);
    let expected = "\
warn  running GoldenDict: it was started before the link table was written: restart it, or press F5 in it \
(\"Rescan files\"). This check cannot see an F5, so the line can stay after one";
    // One file that it has not read is enough.
    for file in [&aff, &dic] {
        set_time(file, written + SECOND);
        assert_eq!(set_up.changes(), [expected]);
        set_time(file, written);
    }
}

#[test]
fn the_start_of_the_running_goldendict() {
    let folder = TempDir::new().unwrap();
    let processes = folder.path();
    let stat = |number: &str, name: &str, hundredths: u64| {
        let start = "S 1 0 0 0 -1 4194304 9 8 7 6 5 4 3 2 20 0 71";
        let text = format!("{number} ({name}) {start} 0 {hundredths} 123 45\n");
        fs::write(processes.join(number).join("stat"), text).unwrap();
    };
    assert_eq!(goldendict_start(&processes.join("missing")), None);
    for (number, name, hundredths) in [
        ("1", "init", 1),
        ("20", "goldendict-old", 2),
        ("21", "my (goldendict) 1 2", 3),
        ("300", "goldendict", 1_000_050),
        ("4", "goldendict", 1_000_049),
    ] {
        fs::create_dir(processes.join(number)).unwrap();
        stat(number, name, hundredths);
    }
    // It ended while the folder was read.
    fs::create_dir(processes.join("5")).unwrap();
    // Without the start of the system there is no answer.
    assert_eq!(goldendict_start(processes), None);
    fs::write(
        processes.join("stat"),
        "cpu  1 2 3\nbtime 1798503786\nprocesses 4\n",
    )
    .unwrap();
    // The system was started somewhere in the second 1798503786, so 1798503787 is the latest time.
    let start = SystemTime::UNIX_EPOCH + Duration::from_millis(1_798_503_787_000 + 10_000_490);
    assert_eq!(goldendict_start(processes), Some(start));
    for number in ["4", "300"] {
        stat(number, "sh", 7);
    }
    assert_eq!(goldendict_start(processes), None);
}

#[test]
fn the_program_between_goldendict_and_anki() {
    let set_up = SetUp::new();
    let router = set_up.path("router.py");
    fs::write(&router, "run([\"gd-arabic\", \"--word\"])\n").unwrap();
    let expected = "\
warn  router: ~/router.py does not use gd-arabic anki-rewrite, so Arabic cards are not rewritten";
    assert_eq!(set_up.changes(), [expected]);
    // The text is there, but the file is not UTF-8.
    fs::write(&router, b"# \xE9\ngd-arabic anki-rewrite").unwrap();
    assert_eq!(set_up.changes(), [""; 0]);
    fs::remove_file(&router).unwrap();
    let expected = format!("warn  router: cannot read ~/router.py: {MISSING}");
    assert_eq!(set_up.changes(), [expected]);
    // Without the setting there is a fact in the place of the check.
    set_up.write_settings("lane_dictionary = \"Sons\"\n");
    let expected = [
        "info  router: not checked ([anki] router_file is not set)",
        "gone  router",
    ];
    assert_eq!(set_up.changes(), expected);
}

#[test]
fn the_facts_are_those_of_the_settings() {
    let set_up = SetUp::new();
    let [old, new] = ["1", "0"].map(|on| format!("<ankiConnectServer enabled=\"{on}\">"));
    let expected = "info  Anki address of GoldenDict: 127.0.0.1:8766, but this is switched off";
    assert_eq!(set_up.changes_with(&old, &new), [expected]);

    let router = format!("router_file = \"{}\"\n", set_up.text_of("router.py"));
    set_up.write_settings(&format!(
        "lane_dictionary = \"Sons\"\n[anki]\ndeck = \"Deck\"\ngloss = \"\"\nallow_duplicate = false\n\
         tags = [\"one\", \"two\"]\n{router}"
    ));
    let expected = "\
info  Arabic cards: deck = \"Deck\", model = \"Arabic Sentence\", word = \"Word\", sentence = \"Sentence\", \
gloss = \"\", definition = \"Definition\", root = \"Root\", info = \"Info\", audio = \"Audio\", \
allow_duplicate = false, tags = [\"one\", \"two\"]";
    assert_eq!(set_up.changes(), [expected]);

    let b = "b".repeat(32);
    for (setting, found) in [
        ("Dictionary", "\"Dictionary A\", \"Dictionary C\""),
        (&b, "\"B & Sons\""),
        (
            "Lane",
            "no dictionary, so the link table has no verbs with ه",
        ),
        ("", "no dictionary, so the link table has no verbs with ه"),
    ] {
        set_up.write_settings(&format!(
            "lane_dictionary = \"{setting}\"\n[anki]\n{router}"
        ));
        let expected = [
            &format!("info  lane_dictionary = \"{setting}\": {found}"),
            "gone  lane_dictionary = \"Sons\"",
        ];
        assert_eq!(set_up.changes(), expected);
    }
}

/// A set-up for the program itself. Its database has the words that the order of the readings really names.
fn complete() -> SetUp {
    let stems = table_keys().into_iter().map(|(lexfull, pos)| {
        format!("ا\tnoun\tdiac:ا lex:{lexfull} root:NTWS pattern:ا gloss:x pos:{pos}\n")
    });
    let stems = stems.collect::<String>() + "###TABLE AB###";
    let database = mini_db().replace("###TABLE AB###", &stems);
    SetUp::with(TESTED_PROGRAM, &database)
}

/// The lines of the checks that the command has printed. One line depends on the person who runs the test,
/// who may have a GoldenDict running, so it is left out.
fn checks(command: &Assert) -> Vec<String> {
    let stdout = String::from_utf8(command.get_output().stdout.clone()).unwrap();
    let lines = stdout.lines().filter(|line| !line.starts_with("info  "));
    let lines = lines.filter(|line| !line.contains("  running GoldenDict: "));
    lines.map(String::from).collect()
}

#[test]
fn the_command_prints_the_lines_and_changes_nothing() {
    let set_up = complete();
    let doctor = || gd_arabic(&set_up.home).arg("doctor").assert();
    let before = files_below(set_up.home.path());
    let command = doctor().code(0).stderr("");
    assert!(files_below(set_up.home.path()) == before);
    let good = GOOD.iter().filter(|line| line.starts_with("ok    "));
    let good = good.filter(|line| !line.contains("  running GoldenDict: "));
    let good = good.map(|line| line.replace(PROGRAM, TESTED_PROGRAM));
    let good = good.map(|line| line.replace("~/", &set_up.text_of("")));
    assert_eq!(checks(&command), good.collect::<Vec<_>>());
    let stdout = String::from_utf8(command.get_output().stdout.clone()).unwrap();
    assert_eq!(stdout.lines().count(), GOOD.len());

    // A voice never has a headword list, so its warning stays for ever. It is no failure.
    fs::remove_file(set_up.list("7")).unwrap();
    set_up.run(&["index"]);
    set_up.run(&["links"]);
    let command = doctor().code(0).stderr("");
    assert!(checks(&command).contains(&without_list("Voice")));

    set_up.change_config("<enabled>ar_GDARABIC</enabled>", "");
    let command = doctor().code(1);
    command.stderr("gd-arabic doctor: 1 check has failed\n");
    set_up.change_config("enabled=\"1\" type=\"2\"", "enabled=\"0\" type=\"2\"");
    let command = doctor().code(1);
    command.stderr("gd-arabic doctor: 2 checks have failed\n");
}

#[test]
fn the_command_looks_for_every_word_that_the_order_of_the_readings_names() {
    // The small database has only a few of them.
    let set_up = SetUp::with(TESTED_PROGRAM, &mini_db());
    let command = gd_arabic(&set_up.home).arg("doctor").assert().code(1);
    let command = command.stderr("gd-arabic doctor: 1 check has failed\n");
    let mut mistakes = checks(&command);
    mistakes.retain(|line| !line.starts_with("ok    "));
    let [mistake] = &mistakes[..] else {
        panic!("{mistakes:?}")
    };
    let begin = "FAIL  order of the readings: morph.idx does not have ";
    let number = format!(" of the {} words that it names ", table_keys().len());
    assert!(
        mistake.starts_with(begin) && mistake.contains(&number),
        "{mistake}"
    );
}

#[test]
fn the_command_takes_the_places_and_the_group_that_it_is_given() {
    let set_up = complete();
    let elsewhere = TempDir::new().unwrap();
    let doctor = |more: &[&str]| {
        let mut command = gd_arabic(&elsewhere);
        command.arg("doctor");
        for (option, place) in [
            ("--config", "config/gd-arabic/config.toml"),
            ("--data-dir", "data/gd-arabic"),
            ("--gd-config", "config/goldendict/config"),
            ("--gd-index-dir", "cache/goldendict/index"),
        ] {
            command.arg(option).arg(set_up.path(place));
        }
        command.args(more).assert()
    };
    doctor(&[]).code(0).stderr("");
    let lines = checks(&doctor(&["--group", "日本語"]).code(1));
    let expected = "ok    group: GoldenDict has \"日本語\"".to_string();
    assert!(lines.contains(&expected), "{lines:?}");
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}
