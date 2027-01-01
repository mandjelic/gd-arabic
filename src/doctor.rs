// SPDX-License-Identifier: GPL-3.0-or-later

//! The checks of `gd-arabic doctor`: whether every piece of the set-up is in its place and up to date.
//!
//! They only read files. No program is started, stopped or asked for anything, neither GoldenDict nor
//! Anki. The settings of GoldenDict hold secrets, so a line shows nothing of them but what it is about, and
//! the only command line that is ever shown is the one that starts gd-arabic itself.

use std::fmt::{self, Display};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::gd::config::{AnkiConnect, Config, Dictionary, Group, Program};
use crate::gd::{hwcache, is_goldendict};
use crate::headwords::{self, Headwords};
use crate::links;
use crate::morph::{self, Morph};
use crate::order;
use crate::settings::{Anki, Settings};

/// What a line says about the set-up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Ok,
    /// Something could be better, or the check cannot tell whether it is right.
    Warn,
    /// Something is missing, wrong or out of date.
    Fail,
    /// No check, only a fact that is good to know.
    Info,
}

impl Level {
    fn line(self, text: impl Into<String>) -> Line {
        let (level, text) = (self, text.into());
        Line { level, text }
    }
}

/// A line of the report.
#[derive(Debug, PartialEq)]
pub struct Line {
    pub level: Level,
    /// What was checked, a colon, and what was found. A mistake is followed by what to do.
    pub text: String,
}

impl Line {
    /// The line of a check whose result is either good or a mistake.
    fn of<T>(check: &str, good: &str, result: &Result<T, String>) -> Line {
        match result {
            Ok(_) => Level::Ok.line(format!("{check}: {good}")),
            Err(mistake) => Level::Fail.line(format!("{check}: {mistake}")),
        }
    }
}

impl Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let level = match self.level {
            Level::Ok => "ok",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
            Level::Info => "info",
        };
        write!(f, "{level:<4}  {}", self.text)
    }
}

// Where things are in the windows of GoldenDict.
const INACTIVE: &str = "Edit → Dictionaries → Dictionaries";
const GROUPS: &str = "Edit → Dictionaries → Groups";
const MORPHOLOGY: &str = "Edit → Dictionaries → Sources → Morphology";
const PROGRAMS: &str = "Edit → Dictionaries → Sources → Programs";
const PREFERENCES: &str = "Edit → Preferences → Advanced";

/// What GoldenDict puts behind the program on its command line.
pub(crate) const LOOKUP_ARGS: &str = "--word %GDWORD% --sentence %GDSEARCH%";

/// Makes all checks, and gives the facts after them. A check is left out as long as another mistake makes
/// it impossible.
///
/// `program` is the path of the running program, and `table_keys` are the lexemes that the order of the
/// readings names (`order::table_keys`). `running_since` says when the running GoldenDict was started
/// (`goldendict_start`).
pub fn examine(
    settings: &Settings,
    program: &Path,
    table_keys: &[(&str, &str)],
    running_since: Option<SystemTime>,
) -> Vec<Line> {
    let headwords_file = settings.data_dir.join(headwords::FILE_NAME);
    let morph = open_morph(&settings.data_dir.join(morph::FILE_NAME));
    let headwords = open_headwords(&headwords_file, &settings.group);
    let config = Config::read(&settings.gd_config);

    let mut lines = vec![Line::of("database", "morph.idx can be used", &morph)];
    if let Ok(morph) = &morph {
        let result = order_of_readings(morph, table_keys);
        let good = "morph.idx has every word that it names";
        lines.push(Line::of("order of the readings", good, &result));
    }
    let good = "headwords.idx can be used";
    lines.push(Line::of("headwords", good, &headwords));
    let result = link_table(&settings.data_dir, morph.is_ok() && headwords.is_ok());
    let good = "it is not older than the two indexes";
    lines.push(Line::of("link table", good, &result));
    match &config {
        Ok(config) => {
            let group = config.group(&settings.group).ok_or_else(|| {
                let mistake = config.no_group(&settings.gd_config, &settings.group);
                format!("{mistake} (make it in {GROUPS}, or name another one in config.toml)")
            });
            let good = format!("GoldenDict has \"{}\"", settings.group);
            lines.push(Line::of("group", &good, &group));
            lines.push(program_entry(config, &settings.group, program));
            let result = morphology(config, settings);
            let good = "GoldenDict uses the link table";
            lines.push(Line::of("morphology", good, &result));
            if let Ok(group) = group {
                lines.push(other_morphology(config, group));
                let (with_list, without_list) = headword_lists(config, settings);
                if let (Ok(headwords), Some(written)) = (&headwords, changed(&headwords_file)) {
                    lines.push(dictionaries(headwords, written, &with_list));
                }
                lines.extend(without_headword_list(&without_list));
            }
            lines.push(diacritics(config));
            lines.push(punctuation(config, settings.include_root));
        }
        Err(mistake) => lines.push(Level::Fail.line(format!(
            "GoldenDict: {mistake}; start GoldenDict once, or name its settings file with gd_config in \
             config.toml"
        ))),
    }
    lines.extend(running_goldendict(&settings.data_dir, running_since));
    let receiver = config
        .as_ref()
        .ok()
        .map(|cfg| crate::anki::receiver_port(&settings.anki, &cfg.anki));
    lines.push(match receiver {
        Some(Ok(Some(port))) => Level::Ok.line(format!(
            "built-in Anki receiver starts on the first Arabic lookup (127.0.0.1:{port}). Keep Anki open with AnkiConnect on 127.0.0.1:{}.",
            settings.anki.connect_port
        )),
        Some(Err(error)) => Level::Warn.line(error),
        _ => router(&settings.anki.router_file),
    });
    if let Ok(error) = fs::read_to_string(crate::anki::failure_file(&settings.data_dir)) {
        lines.push(Level::Warn.line(format!("last Anki export: failed: {error}")));
    }
    let facts = facts(settings, morph.ok(), headwords.ok(), config.ok());
    lines.extend(facts.into_iter().map(|fact| Level::Info.line(fact)));
    lines
}

fn open_morph(file: &Path) -> Result<Morph, String> {
    let morph = Morph::open(file)?;
    if morph.lexemes().is_empty() {
        return Err("morph.idx has no words: run gd-arabic build-data --db FILE".to_string());
    }
    Ok(morph)
}

fn open_headwords(file: &Path, group: &str) -> Result<Headwords, String> {
    let headwords = Headwords::open(file)?;
    headwords.verify()?;
    if headwords.word_keys().is_empty() {
        return Err(format!(
            "headwords.idx has no words: put your Arabic dictionaries into the group \"{group}\" and run \
             gd-arabic index"
        ));
    }
    Ok(headwords)
}

fn order_of_readings(morph: &Morph, table_keys: &[(&str, &str)]) -> Result<(), String> {
    let missing = order::check_tables(morph, table_keys);
    let Some(first) = missing.first() else {
        return Ok(());
    };
    Err(format!(
        "morph.idx does not have {} of the {} words that it names (the first one is {first}), because it \
         was built from another version of the database: download the one that the README names and run \
         gd-arabic build-data --db FILE",
        missing.len(),
        table_keys.len()
    ))
}

/// Whether both files of the link table are there and not older than the indexes. An index that cannot be
/// used has to be built again, and then the table is older than it.
fn link_table(data_dir: &Path, indexes_can_be_used: bool) -> Result<(), String> {
    for name in links::FILES {
        let file = data_dir.join(links::FOLDER).join(name);
        let Some(written) = changed(&file) else {
            let file = file.display();
            return Err(format!("{file} is missing: run gd-arabic links"));
        };
        for index in [morph::FILE_NAME, headwords::FILE_NAME] {
            if changed(&data_dir.join(index)).is_some_and(|time| time > written) {
                return Err(format!("it is older than {index}: run gd-arabic links"));
            }
        }
    }
    if !indexes_can_be_used {
        let hint = "run gd-arabic links when both can be used";
        return Err(format!("it is made from the two indexes: {hint}"));
    }
    Ok(())
}

/// Whether the group has an entry that starts this program.
fn program_entry(config: &Config, group: &str, program: &Path) -> Line {
    let mistakes = |entry: &Program, args| {
        let mut mistakes = Vec::new();
        if !entry.enabled {
            mistakes.push(format!("it is not enabled ({PROGRAMS})"));
        }
        if entry.kind != Program::HTML {
            mistakes.push(format!("its type is not Html ({PROGRAMS})"));
        }
        if !crate::cli::is_goldendict_lookup(args) {
            mistakes.push(format!("check the lookup arguments, expected --word %GDWORD% --sentence %GDSEARCH% ({PROGRAMS})"));
        }
        mistakes.extend(not_in_group(config, group, &entry.id, "it"));
        mistakes
    };
    let members = config.group(group).into_iter();
    let mut members = members.flat_map(|group| &group.dictionaries);
    let first = members.find(|member| !config.inactive.contains(&member.id));
    let is_first = |entry: &Program| first.is_some_and(|first| first.id == entry.id);

    let entries = config.programs.iter();
    let entries = entries.filter_map(|entry| {
        let args = arguments_for(&entry.command_line, program)?;
        Some((entry, mistakes(entry, args)))
    });
    // If there are several, the best one counts.
    let best = entries.min_by_key(|(entry, mistakes)| (mistakes.len(), !is_first(entry)));
    let Some((entry, mistakes)) = best else {
        return Level::Fail.line(format!(
            "program: no entry starts this program: add one of the type Html ({PROGRAMS}) with the command \
             line {}, and put it at the top of the group \"{group}\" ({GROUPS})",
            command_line(program)
        ));
    };
    let name = &entry.name;
    if !mistakes.is_empty() {
        let mistakes = mistakes.join("; ");
        Level::Fail.line(format!("program: \"{name}\" is not used: {mistakes}"))
    } else if !is_first(entry) {
        Level::Warn.line(format!(
            "program: \"{name}\" is not at the top of the group \"{group}\", so the sentence does not stand \
             above the articles: move it there ({GROUPS})"
        ))
    } else {
        Level::Ok.line(format!(
            "program: \"{name}\" is at the top of the group and runs {}",
            entry.command_line
        ))
    }
}

/// The command line with which GoldenDict starts this program for a lookup.
pub(crate) fn command_line(program: &Path) -> String {
    let mut path = program.display().to_string();
    if path.contains(char::is_whitespace) {
        path = format!("\"{path}\"");
    }
    format!("{path} {LOOKUP_ARGS}")
}

/// Whether GoldenDict starts this program with a command line. It splits the line at white space, and
/// double quotes keep a path with spaces together (src/dict/programs.cc, `QProcess::splitCommand`).
fn arguments_for(command_line: &str, program: &Path) -> Option<Vec<String>> {
    let mut is_quoted = false;
    let mut parts = command_line
        .split(|c: char| {
            if c == '"' {
                is_quoted = !is_quoted;
            }
            c.is_whitespace() && !is_quoted
        })
        .filter(|part| !part.is_empty())
        .map(|part| part.replace('"', ""));
    let path = parts.next()?;
    // The system names a running program without symbolic links, but the entry can lead through some.
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = Path::new(&path);
    (path.is_absolute() && real(path) == real(program)).then(|| parts.collect())
}

/// Why GoldenDict does not use this dictionary in the group, if it does not. `name` is what the answer
/// calls it.
fn not_in_group(config: &Config, group: &str, id: &str, name: &str) -> Option<String> {
    let members = config.group(group).into_iter();
    let mut members = members.flat_map(|group| &group.dictionaries);
    if !members.any(|member| member.id == id) {
        Some(format!("{name} is not in the group \"{group}\" ({GROUPS})"))
    } else if config.inactive.iter().any(|inactive| inactive == id) {
        Some(format!(
            "{name} is among the inactive dictionaries ({INACTIVE})"
        ))
    } else {
        None
    }
}

/// Whether GoldenDict finds the present link table in its folder, and whether it uses it in the group.
fn morphology(config: &Config, settings: &Settings) -> Result<(), String> {
    let hunspell = &config.hunspell;
    let mut mistakes = Vec::new();
    if hunspell.dictionaries_path.is_empty() {
        let mistake = "GoldenDict has no folder for morphology dictionaries";
        mistakes.push(format!("{mistake}: choose one ({MORPHOLOGY})"));
    } else {
        let folder = Path::new(&hunspell.dictionaries_path);
        let origin = settings.data_dir.join(links::FOLDER);
        let (mut missing, mut outdated) = (Vec::new(), Vec::new());
        for name in links::FILES {
            let [link, file] = [folder, &origin].map(|folder| folder.join(name));
            // A link is in its place even while the file that it leads to is missing.
            if link.symlink_metadata().is_err() {
                missing.push(name);
            } else if fs::read(link).ok() != fs::read(file).ok() {
                outdated.push(name);
            }
        }
        for (what, names) in [("missing", missing), ("out of date", outdated)] {
            if !names.is_empty() {
                mistakes.push(format!(
                    "{what} in {}: {} (make links there to the files in {})",
                    folder.display(),
                    names.join(", "),
                    origin.display()
                ));
            }
        }
    }
    // What GoldenDict calls it.
    let its_name = &format!("\"{}\"", links::TITLE);
    if !hunspell.enabled.iter().any(|name| name == links::NAME) {
        mistakes.push(format!("{its_name} is not ticked ({MORPHOLOGY})"));
    }
    let id = hunspell.id(links::NAME);
    mistakes.extend(not_in_group(config, &settings.group, &id, its_name));
    if mistakes.is_empty() {
        Ok(())
    } else {
        Err(mistakes.join("; "))
    }
}

/// Whether the group has another morphology dictionary for Arabic.
fn other_morphology(config: &Config, group: &Group) -> Line {
    let hunspell = &config.hunspell;
    let others = hunspell.enabled.iter();
    let others = others.filter(|name| name.starts_with("ar") && *name != links::NAME);
    let others: Vec<String> = others.map(|name| hunspell.id(name)).collect();
    let used = group.dictionaries.iter();
    let used = used.filter(|member| others.contains(&member.id));
    let used = used.filter(|member| !config.inactive.contains(&member.id));
    let names = quoted(used.map(|member| &member.name));
    if names.is_empty() {
        Level::Ok.line("other morphology: the group has no other Arabic one")
    } else {
        Level::Warn.line(format!(
            "other morphology: the group has {names} as well: take it out ({GROUPS}), because it adds \
             stems that are not dictionary forms and a block \"Spelling suggestions\""
        ))
    }
}

/// The dictionaries of the group with the headword lists that GoldenDict has written for them, and those
/// for which there is none.
fn headword_lists<'a>(
    config: &'a Config,
    settings: &Settings,
) -> (Vec<(&'a Dictionary, fs::Metadata)>, Vec<&'a Dictionary>) {
    // The link table is no dictionary with headwords, also as long as it is not ticked.
    let link_table = config.hunspell.id(links::NAME);
    let members = config.members(&settings.group).unwrap_or_default();
    let (mut with_list, mut without_list) = (Vec::new(), Vec::new());
    for member in members.into_iter().filter(|member| member.id != link_table) {
        match fs::metadata(hwcache::path(&settings.gd_index_dir, &member.id)) {
            Ok(list) => with_list.push((member, list)),
            Err(_) => without_list.push(member),
        }
    }
    (with_list, without_list)
}

/// Whether `headwords.idx`, which was written at this time, was built from the present headword lists.
fn dictionaries(
    headwords: &Headwords,
    written: SystemTime,
    lists: &[(&Dictionary, fs::Metadata)],
) -> Line {
    let read = headwords.dictionaries();
    let new = lists.iter();
    let new = new.filter(|(member, _)| !read.iter().any(|read| read.id == member.id));
    let gone = read.iter();
    let gone = gone.filter(|read| !lists.iter().any(|(member, _)| member.id == read.id));
    let changed = lists.iter().filter(|(member, list)| {
        let is_newer = list.modified().is_ok_and(|changed| changed > written);
        let read = read.iter().find(|read| read.id == member.id);
        read.is_some_and(|read| is_newer || read.size != list.len())
    });
    let differences = [
        ("new", quoted(new.map(|(member, _)| &member.name))),
        ("changed", quoted(changed.map(|(member, _)| &member.name))),
        ("gone", quoted(gone.map(|read| &read.name))),
    ];
    let differences = differences
        .into_iter()
        .filter(|(_, names)| !names.is_empty());
    let differences = differences.map(|(what, names)| format!("{what}: {names}"));
    let differences: Vec<String> = differences.collect();
    if differences.is_empty() {
        Level::Ok.line("dictionaries: headwords.idx has those of the group as they are now")
    } else {
        Level::Fail.line(format!(
            "dictionaries: headwords.idx is out of date ({}): run gd-arabic index && gd-arabic links, then \
             restart GoldenDict",
            differences.join("; ")
        ))
    }
}

fn without_headword_list(members: &[&Dictionary]) -> Vec<Line> {
    if members.is_empty() {
        return vec![Level::Ok.line("headword lists: every dictionary of the group has one")];
    }
    let lines = members.iter().map(|member| {
        Level::Warn.line(format!(
            "headword lists: \"{}\" has none. If it is made of files, start GoldenDict once, let it finish, \
             and run gd-arabic index && gd-arabic links. If it is a voice, Forvo, Lingua Libre or a \
             transliteration, there is nothing to do",
            member.name
        ))
    });
    lines.collect()
}

fn diacritics(config: &Config) -> Line {
    if config.ignore_diacritics {
        Level::Warn.line(format!(
            "diacritics: GoldenDict ignores them, so it takes words for the same that differ in their \
             vowel marks, and か for が: untick \"Ignore diacritics while searching\" ({PREFERENCES})"
        ))
    } else {
        Level::Ok.line("diacritics: GoldenDict does not ignore them")
    }
}

/// The link table writes a root with a comma. GoldenDict finds such a word only when it ignores
/// punctuation.
fn punctuation(config: &Config, include_root: bool) -> Line {
    if config.ignore_punctuation {
        return Level::Ok.line("punctuation: GoldenDict ignores it");
    }
    let (level, what_is_lost) = if include_root {
        (Level::Fail, "a click does not show the entries of the root")
    } else {
        (
            Level::Warn,
            "it finds no word with a comma or a full stop at its end",
        )
    };
    level.line(format!(
        "punctuation: GoldenDict does not ignore it, so {what_is_lost}: tick \"Ignore punctuation while \
         searching\" ({PREFERENCES})"
    ))
}

/// Whether the running GoldenDict can have read the present link table. It reads the table when it starts
/// and when it rescans the files, not when the table changes. There is no line without a table.
fn running_goldendict(data_dir: &Path, running_since: Option<SystemTime>) -> Option<Line> {
    let [aff, dic] = links::FILES.map(|name| changed(&data_dir.join(links::FOLDER).join(name)));
    let written = aff?.max(dic?);
    Some(if running_since.is_some_and(|start| start < written) {
        Level::Warn.line(
            "running GoldenDict: it was started before the link table was written: restart it, or press F5 \
             in it (\"Rescan files\"). This check cannot see an F5, so the line can stay after one",
        )
    } else {
        Level::Ok.line("running GoldenDict: none has an old link table")
    })
}

/// When the running GoldenDict was started; if there are several, the first of them. `None` when there is
/// none, or when the system has no folder `/proc`, which is given as `processes`.
///
/// The time of the folder of a process does not tell it: Linux makes the folder, with the time of that
/// moment, when somebody looks at it. The start is the 22nd value in the file `stat` of the process, in
/// hundredths of a second since the system was started, and `/proc/stat` says when that was (proc_pid_stat(5),
/// proc_stat(5)). It says it in whole seconds and leaves out the rest. So the result has one second more: it can
/// be too late by up to a second, but not too early. A GoldenDict that is started right after `links` has the
/// new table, and nobody should be told to restart it.
pub fn goldendict_start(processes: &Path) -> Option<SystemTime> {
    let system = fs::read_to_string(processes.join("stat")).ok()?;
    let boot = system
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?;
    let boot = Duration::from_secs(boot.trim().parse().ok()?) + Duration::from_secs(1);
    let starts = fs::read_dir(processes)
        .ok()?
        .flatten()
        .filter_map(|process| {
            let stat = fs::read_to_string(process.path().join("stat")).ok()?;
            // `4711 (goldendict) S 1 …`: the third value stands behind the last bracket.
            let (name, values) = stat.rsplit_once(") ")?;
            if !is_goldendict(name.split_once(" (")?.1) {
                return None;
            }
            values.split(' ').nth(22 - 3)?.parse().ok()
        });
    let hundredths: u64 = starts.min()?;
    Some(SystemTime::UNIX_EPOCH + boot + Duration::from_millis(hundredths * 10))
}

/// Whether the program between GoldenDict and AnkiConnect knows `gd-arabic anki-rewrite`.
fn router(file: &str) -> Line {
    if file.is_empty() {
        return Level::Info.line("router: not checked ([anki] router_file is not set)");
    }
    match fs::read(file) {
        Ok(text) if String::from_utf8_lossy(&text).contains("anki-rewrite") => {
            Level::Ok.line(format!("router: {file} uses gd-arabic anki-rewrite"))
        }
        Ok(_) => Level::Warn.line(format!(
            "router: {file} does not use gd-arabic anki-rewrite, so Arabic cards are not rewritten"
        )),
        Err(error) => Level::Warn.line(format!("router: cannot read {file}: {error}")),
    }
}

/// What is good to know, as far as it can be found out.
fn facts(
    settings: &Settings,
    morph: Option<Morph>,
    headwords: Option<Headwords>,
    config: Option<Config>,
) -> Vec<String> {
    let mut facts = vec![format!("data folder: {}", settings.data_dir.display())];
    if let Some(morph) = morph {
        facts.push(format!("morph.idx: {} lexemes", morph.lexemes().len()));
    }
    if let Some(headwords) = &headwords {
        facts.push(format!(
            "headwords.idx: {} dictionaries, {} words, {} roots",
            headwords.dictionaries().len(),
            headwords.word_keys().len(),
            headwords.root_keys().len()
        ));
    }
    let dic = settings.data_dir.join(links::FOLDER).join(links::DIC_FILE);
    if let Some(number) = number_of_lines(&dic) {
        facts.push(format!("link table: {number} lines"));
    }
    if let Some(config) = config {
        facts.extend(anki_of_goldendict(&config.anki));
    }
    facts.push(anki_of_gd_arabic(&settings.anki));
    if let Some(headwords) = &headwords {
        facts.push(lane(headwords, &settings.lane_dictionary));
    }
    facts
}

/// The number of lines in the link table, which is what its file begins with.
fn number_of_lines(dic: &Path) -> Option<usize> {
    let text = fs::read_to_string(dic).ok()?;
    text.lines().next()?.parse().ok()
}

/// Where GoldenDict sends a card, and the names of the fields in its request.
fn anki_of_goldendict(anki: &AnkiConnect) -> [String; 2] {
    let off = if anki.enabled {
        ""
    } else {
        ", but this is switched off"
    };
    [
        format!(
            "Anki address of GoldenDict: {}:{}{off}",
            anki.host, anki.port
        ),
        format!(
            "Anki fields of GoldenDict: word = \"{}\", text = \"{}\", sentence = \"{}\"",
            anki.word, anki.text, anki.sentence
        ),
    ]
}

/// The settings for the Arabic cards. `router_file` has a line of its own.
fn anki_of_gd_arabic(anki: &Anki) -> String {
    let texts = [
        ("deck", &anki.deck),
        ("model", &anki.model),
        ("word", &anki.word),
        ("sentence", &anki.sentence),
        ("gloss", &anki.gloss),
        ("definition", &anki.definition),
        ("root", &anki.root),
        ("info", &anki.info),
        ("audio", &anki.audio),
    ];
    let texts = texts.map(|(key, value)| format!("{key} = \"{value}\""));
    format!(
        "Arabic cards: {}, allow_duplicate = {}, tags = [{}]",
        texts.join(", "),
        anki.allow_duplicate,
        quoted(&anki.tags)
    )
}

fn lane(headwords: &Headwords, setting: &str) -> String {
    let dictionaries = headwords.dictionaries();
    let lanes = dictionaries
        .iter()
        .filter(|dictionary| links::is_lane(dictionary, setting));
    let names = quoted(lanes.map(|dictionary| &dictionary.name));
    let found = if names.is_empty() {
        "no dictionary, so the link table has no verbs with ه"
    } else {
        &names
    };
    format!("lane_dictionary = \"{setting}\": {found}")
}

/// `"Dictionary A", "Dictionary B"`
fn quoted<'a>(names: impl IntoIterator<Item = &'a String>) -> String {
    let names = names.into_iter().map(|name| format!("\"{name}\""));
    names.collect::<Vec<_>>().join(", ")
}

/// When a file was changed the last time, `None` when it is not there.
fn changed(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).ok()?.modified().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container;
    use crate::morph::format::MAGIC_ALL;

    #[test]
    fn a_morphology_index_without_words_is_a_mistake() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(morph::FILE_NAME);
        let db = folder.path().join("mini.db");
        fs::write(&db, crate::common::mini_db()).unwrap();
        morph::build::build(&db, &file, &[], &[]).unwrap();
        assert!(open_morph(&file).is_ok());
        // No database can be compiled that has no stems, so the map of the stems is taken out of the file.
        let content = fs::read(&file).unwrap();
        let parts: [&[u8]; 4] = container::parts(&content, MAGIC_ALL, "", "").unwrap();
        let mut parts = parts.map(<[u8]>::to_vec);
        parts[2] = fst::MapBuilder::memory().into_inner().unwrap();
        fs::write(&file, container::join(MAGIC_ALL, &parts)).unwrap();
        let error = open_morph(&file).err().unwrap();
        let expected = "morph.idx has no words: run gd-arabic build-data --db FILE";
        assert_eq!(error, expected);
    }

    #[test]
    fn the_program_at_the_start_of_a_command_line() {
        let program = Path::new("/home/a b/gd-arabic");
        let shown = command_line(program);
        let expected = r#""/home/a b/gd-arabic" --word %GDWORD% --sentence %GDSEARCH%"#;
        assert_eq!(shown, expected);
        for command_line in [
            &shown,
            r#""/home/a b/gd-arabic""#,
            "  /home/a\" \"b/gd-arabic\t--word %GDWORD%",
        ] {
            assert!(
                arguments_for(command_line, program).is_some(),
                "{command_line}"
            );
        }
        for command_line in [
            "/home/a b/gd-arabic --word %GDWORD%",
            r#""/home/a b/gd-arabic --word %GDWORD%""#,
            r#""gd-arabic" --word %GDWORD%"#,
            r#""""#,
            "",
        ] {
            assert!(
                arguments_for(command_line, program).is_none(),
                "{command_line}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_program_can_be_started_through_a_symbolic_link() {
        let folder = tempfile::tempdir().unwrap();
        let [program, other] = ["program", "other"].map(|name| folder.path().join(name));
        fs::write(&program, "").unwrap();
        fs::write(&other, "").unwrap();
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(&program, &link).unwrap();
        // It has quotes when there is a space in the path of the folder.
        let command_line = command_line(&link);
        assert!(arguments_for(&command_line, &program).is_some());
        assert!(arguments_for(&command_line, &link).is_some());
        assert!(arguments_for(&command_line, &other).is_none());
        // GoldenDict has another working folder than this program, so a relative path says nothing.
        let file = std::path::absolute("Cargo.toml").unwrap();
        assert!(file.exists() && arguments_for("Cargo.toml", &file).is_none());
    }
}
