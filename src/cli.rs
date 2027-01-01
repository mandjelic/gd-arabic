// SPDX-License-Identifier: GPL-3.0-or-later

//! The command line: the lookup that GoldenDict starts, and the commands.

use std::any::Any;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::panic::{self, UnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lexopt::prelude::*;
use serde_json::json;

use crate::anki;
use crate::doctor::{self, Level};
use crate::gd::dictid::{id_of_dictionary, id_of_files};
use crate::headwords::{self, Counts, Headwords};
use crate::links::{self, Kind};
use crate::morph::analyze::write_json;
use crate::morph::build::{build_with_evidence, Report};
use crate::morph::overrides::{LEMMA_PATCHES, ROOT_OVERRIDES};
use crate::morph::{self, Morph};
use crate::order;
use crate::readings::{analyze_in_text, AnalyzedToken};
use crate::render;
use crate::resolve::Word;
use crate::select::{describe, text_to_show, Selected, Sentence, MAX_WORDS};
use crate::settings::{Options, Settings};
use crate::text::{self, TokenKind};

const COMMANDS: [&str; 13] = [
    "setup",
    "setup-video",
    "uninstall-video",
    "uninstall",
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

const USAGE: &str =
    "usage: gd-arabic --word W --sentence S, or gd-arabic COMMAND (gd-arabic --help lists them)";

const HELP: &str = "\
gd-arabic prints an Arabic sentence for GoldenDict, every word as a link to its dictionary form.

usage: gd-arabic --word W --sentence S   the lookup: GoldenDict runs this and shows what it prints
       gd-arabic COMMAND

Commands:
  setup [--dry-run] [--yes] [--dictionary NAME]... [--anki] [--search-preferences] [--video]
                         connect GoldenDict, build the indexes and run doctor
                         --yes accepts the selection without prompting. Anki is opt-in.
  setup-video [--dry-run] [--yes] [--install-mpv] [--activate]
              [--mpv FILE] [--goldendict FILE] [--mpv-config-dir DIR]
                         set up mpvacious and an Arabic profile. Quit mpv first.
                         --yes accepts the plugin download and Windows user PATH changes
                         --install-mpv allows a system package install if mpv is missing
                         --activate makes Arabic the startup profile
  uninstall-video [--dry-run]  undo video setup, leaving the mpv player installed
  uninstall [--dry-run]  undo setup in GoldenDict, keeping your dictionaries, data and cards
  build-data --db FILE [--root-evidence FILE]
                         compile the morphology database, optionally checking roots against local dictionaries
  lex WORD...            show what morph.idx holds for a dictionary form
  analyze [--format text|json|raw] [--lines FILE] [--word W] TEXT...
                         show the analysis of a text, and which words a lookup of W selects
  index [--from-lists DIR]
                         build headwords.idx from the headword lists that GoldenDict wrote, or
                         from the text files of a folder (*.txt, one headword on each line)
  links [--out DIR] [--report]
                         write the link table for GoldenDict from the two indexes, into the folder
                         hunspell of the data folder or into DIR; --report also shows the words
                         with the most lines and what was left out
  dict-id [--files] FILE...
                         print the id that GoldenDict gives the dictionary with this main file: .mdx,
                         .ifo, .dsl, .dsl.dz or .aff; with --files print one id, made from the names
                         of exactly these files, for a dictionary in another format (but not .zim)
  doctor [--video]       check the whole set-up and say what is missing or out of date; it only reads
  setup-anki [--dry-run] [--collection-only | --listen-port PORT]
                         set up the Anki deck, note type and built-in receiver (default port 8767)
                         --dry-run checks without writing, --collection-only leaves GoldenDict alone
  anki-rewrite           read an AnkiConnect addNote request on stdin, write the request for the
                         Arabic card to stdout; status 3 and no output: it is not about an Arabic word

Options of the lookup and of every command:
  --data-dir DIR         folder of the two indexes and the link table
                         (default: $XDG_DATA_HOME/gd-arabic, else ~/.local/share/gd-arabic)
  --config FILE          settings file
                         (default: $XDG_CONFIG_HOME/gd-arabic/config.toml, else
                         ~/.config/gd-arabic/config.toml)

Options of index, setup and doctor:
  --group NAME           GoldenDict group with the Arabic dictionaries (default: Arabic)
  --gd-config FILE       settings file of GoldenDict, also for setup-anki and anki-rewrite
                         (default: $XDG_CONFIG_HOME/goldendict/config, else
                         ~/.config/goldendict/config)
  --gd-index-dir DIR     folder of GoldenDict's index files
                         (default: $XDG_CACHE_HOME/goldendict/index, else
                         ~/.cache/goldendict/index)

  --help                 show this text
  --version              show the version
";

const VERSION: &str = concat!("gd-arabic ", env!("CARGO_PKG_VERSION"), "\n");

/// What the program is asked to do.
#[derive(Debug, Default, PartialEq)]
enum Action {
    /// No command name: this is how GoldenDict starts the program.
    #[default]
    Lookup,
    Command(&'static str),
    /// The argument in the place of the command name, when there is no such command.
    UnknownCommand(String),
    /// Print this text.
    Show(&'static str),
}

/// How `analyze` prints what it has found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Format {
    /// For people.
    #[default]
    Text,
    /// The same as one JSON object for each word.
    Json,
    /// What the analyzer itself gives for a word, as one JSON object.
    Raw,
}

impl Format {
    fn named(name: &str) -> Result<Format, &'static str> {
        match name {
            "text" => Ok(Format::Text),
            "json" => Ok(Format::Json),
            "raw" => Ok(Format::Raw),
            _ => Err("the formats are text, json and raw"),
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a flag of the command line"
)]
#[derive(Debug, Default)]
struct Arguments {
    action: Action,
    options: Options,
    // Of the lookup and of `analyze`.
    word: Option<String>,
    // Of the lookup.
    sentence: Option<String>,
    preferences: bool,
    yes: bool,
    video: bool,
    player: crate::video::Options,
    dictionaries: Vec<String>,
    anki: bool,
    // Of `setup-anki`.
    dry_run: bool,
    collection_only: bool,
    listen_port: Option<u16>,
    // Of `build-data`.
    db: Option<PathBuf>,
    root_evidence: Option<PathBuf>,
    // Of `index`.
    from_lists: Option<PathBuf>,
    // Of `links`.
    out: Option<PathBuf>,
    report: bool,
    // Of `dict-id`.
    files: Vec<PathBuf>,
    are_one_dictionary: bool,
    // Of `analyze`.
    format: Format,
    lines: Option<PathBuf>,
    // Of `analyze` and `lex`.
    words: Vec<String>,
}

impl Arguments {
    fn mode(&self) -> Mode {
        if self.dry_run {
            Mode::DryRun
        } else if self.yes {
            Mode::Yes
        } else {
            Mode::Ask
        }
    }

    /// Reads the arguments one after the other. After an error `action` still says what the program
    /// was asked to do up to that point, because that decides where the message has to go.
    fn read(&mut self, mut parser: lexopt::Parser) -> Result<(), lexopt::Error> {
        while let Some(arg) = parser.next()? {
            match (&self.action, arg) {
                (_, Long("help")) => {
                    self.action = Action::Show(HELP);
                    return Ok(());
                }
                (_, Long("version")) => {
                    self.action = Action::Show(VERSION);
                    return Ok(());
                }
                (_, Long("config")) => self.options.config_file = Some(parser.value()?.into()),
                (_, Long("data-dir")) => self.options.data_dir = Some(parser.value()?.into()),
                (Action::Command("index" | "doctor" | "setup"), Long("group")) => {
                    self.options.group = Some(parser.value()?.string()?);
                }
                (
                    Action::Command(
                        "setup-anki" | "setup" | "uninstall" | "setup-video" | "uninstall-video",
                    ),
                    Long("dry-run"),
                ) => self.dry_run = true,
                (Action::Command("setup"), Long("search-preferences")) => self.preferences = true,
                (Action::Command("setup" | "doctor"), Long("video")) => self.video = true,
                (Action::Command("setup-video"), Long("install-mpv")) => self.player.install = true,
                (Action::Command("setup-video"), Long("activate")) => self.player.activate = true,
                (Action::Command("setup-video"), Long("mpv")) => {
                    self.player.mpv = Some(parser.value()?.into());
                }
                (Action::Command("setup-video"), Long("goldendict")) => {
                    self.player.gd = Some(parser.value()?.into());
                }
                (Action::Command("setup-video"), Long("mpv-config-dir")) => {
                    self.player.dir = Some(parser.value()?.into());
                }
                (Action::Command("setup" | "setup-video"), Long("yes")) => self.yes = true,
                (Action::Command("setup"), Long("anki")) => self.anki = true,
                (Action::Command("setup"), Long("dictionary")) => {
                    self.dictionaries.push(parser.value()?.string()?);
                }
                (Action::Command("setup-anki"), Long("collection-only")) => {
                    self.collection_only = true;
                }
                (Action::Command("setup-anki"), Long("listen-port")) => {
                    self.listen_port = Some(parser.value()?.parse()?);
                }
                (
                    Action::Command(
                        "index" | "doctor" | "anki-rewrite" | "setup-anki" | "setup" | "uninstall",
                    ),
                    Long("gd-config"),
                ) => {
                    self.options.gd_config = Some(parser.value()?.into());
                }
                (Action::Command("index" | "doctor" | "setup"), Long("gd-index-dir")) => {
                    self.options.gd_index_dir = Some(parser.value()?.into());
                }
                (Action::Lookup | Action::Command("analyze"), Long("word")) => {
                    self.word = Some(parser.value()?.string()?);
                }
                (Action::Lookup, Long("sentence")) => {
                    self.sentence = Some(parser.value()?.string()?);
                }
                (Action::Lookup, Value(name)) if self.word.is_none() && self.sentence.is_none() => {
                    let known = COMMANDS.into_iter().find(|&command| name == command);
                    let Some(command) = known else {
                        self.action = Action::UnknownCommand(name.to_string_lossy().into_owned());
                        return Ok(());
                    };
                    self.action = Action::Command(command);
                }
                (Action::Command("build-data"), Long("db")) => {
                    self.db = Some(parser.value()?.into());
                }
                (Action::Command("build-data"), Long("root-evidence")) => {
                    self.root_evidence = Some(parser.value()?.into());
                }
                (Action::Command("index"), Long("from-lists")) => {
                    self.from_lists = Some(parser.value()?.into());
                }
                (Action::Command("links"), Long("out")) => {
                    self.out = Some(parser.value()?.into());
                }
                (Action::Command("links"), Long("report")) => self.report = true,
                (Action::Command("dict-id"), Long("files")) => self.are_one_dictionary = true,
                (Action::Command("dict-id"), Value(file)) => self.files.push(file.into()),
                (Action::Command("analyze"), Long("format")) => {
                    self.format = parser.value()?.parse_with(Format::named)?;
                }
                (Action::Command("analyze"), Long("lines")) => {
                    self.lines = Some(parser.value()?.into());
                }
                (Action::Command("analyze" | "lex"), Value(word)) => {
                    self.words.push(word.string()?);
                }
                (_, arg) => return Err(arg.unexpected()),
            }
        }
        Ok(())
    }
}

/// Check the effective lookup arguments without running the command or loading its settings.
pub(crate) fn is_goldendict_lookup(args: Vec<String>) -> bool {
    let mut parsed = Arguments::default();
    parsed.read(lexopt::Parser::from_args(args)).is_ok()
        && parsed.action == Action::Lookup
        && parsed.word.as_deref() == Some("%GDWORD%")
        && parsed.sentence.as_deref() == Some("%GDSEARCH%")
}

/// Runs the program with the arguments that it was started with.
pub fn run() -> ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--anki-receiver")) {
        if let Err(error) = anki::serve() {
            complain(&error);
            // The Start menu shortcut opens a window that closes with this program. Let the user
            // read it. An automatic start has further arguments.
            #[cfg(windows)]
            if std::env::args_os().len() == 2 && io::IsTerminal::is_terminal(&io::stdin()) {
                complain("\nPress Enter to close this window.");
                let _ = io::stdin().read_line(&mut String::new());
            }
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    let mut arguments = Arguments::default();
    let read = arguments
        .read(lexopt::Parser::from_env())
        .map_err(|error| error.to_string());
    match arguments.action {
        Action::Lookup => {
            // The message goes into the page; the default hook would write it to stderr as well.
            panic::set_hook(Box::new(|_| {}));
            let page = page_or_message(|| {
                read?;
                lookup(arguments)
            });
            // When the page cannot be written, there is nobody to tell.
            let _ = print(&page);
            ExitCode::SUCCESS
        }
        Action::Command("anki-rewrite") => {
            // Only the message below may come to stderr.
            panic::set_hook(Box::new(|_| {}));
            let result = read
                .map_err(|message| (2, message))
                .and_then(|()| anki_rewrite(arguments.options).map_err(|message| (1, message)));
            match result {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::from(3),
                Err((status, message)) => {
                    // One line, and without the name of the program: whoever stands between GoldenDict
                    // and AnkiConnect makes the answer to GoldenDict out of it.
                    complain(&message.replace('\n', " "));
                    ExitCode::from(status)
                }
            }
        }
        Action::Command(name) => {
            let result = read
                .map_err(|message| (2, message))
                .and_then(|()| run_command(name, arguments));
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err((status, message)) => {
                    complain(&format!("gd-arabic {name}: {message}"));
                    ExitCode::from(status)
                }
            }
        }
        Action::UnknownCommand(name) => {
            complain(&format!(
                "gd-arabic: there is no command \"{name}\"\n{USAGE}"
            ));
            ExitCode::from(2)
        }
        Action::Show(text) => match print(text) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                complain(&format!("gd-arabic: {message}"));
                ExitCode::from(1)
            }
        },
    }
}

/// Runs a command. An error is the exit status and the message for stderr: 1 when the command
/// failed, 2 when it was called in a wrong way.
fn run_command(name: &str, arguments: Arguments) -> Result<(), (u8, String)> {
    let failed = |message: String| (1, message);
    let misused = |message: &str| (2, message.to_string());
    // Every command works with the settings, so a mistake in their file is reported first.
    let settings = Settings::load(arguments.options.clone()).map_err(failed)?;
    match name {
        "setup" => {
            let mode = arguments.mode();
            let choices = crate::gd::setup::Choices {
                mode,
                names: &arguments.dictionaries,
                anki: arguments.anki,
                preferences: arguments.preferences,
            };
            crate::gd::setup::run(&settings, choices).map_err(failed)?;
            if mode != Mode::DryRun {
                doctor(&settings).map_err(failed)?;
                print(&format!(
                    "Ready. Open GoldenDict and select {}.\n",
                    settings.group
                ))
                .map_err(failed)?;
            }
            if arguments.video || (mode == Mode::Ask && crate::video::offer().map_err(failed)?) {
                crate::video::setup(&settings, arguments.player, mode).map_err(failed)?;
            }
            Ok(())
        }
        "setup-video" => {
            let mode = arguments.mode();
            crate::video::setup(&settings, arguments.player, mode).map_err(failed)
        }
        "uninstall-video" => crate::video::undo(&settings, arguments.dry_run).map_err(failed),
        "uninstall" => crate::gd::setup::uninstall(&settings, arguments.dry_run).map_err(failed),
        "build-data" => {
            let db = arguments.db.ok_or(misused("--db FILE is missing"))?;
            build_data(&settings, &db, arguments.root_evidence.as_deref()).map_err(failed)
        }
        "index" => {
            let Options {
                group,
                gd_config,
                gd_index_dir,
                ..
            } = arguments.options;
            let from_goldendict = group.is_some() || gd_config.is_some() || gd_index_dir.is_some();
            let lists = arguments.from_lists.as_deref();
            if lists.is_some() && from_goldendict {
                return Err(misused(
                    "give --from-lists DIR or the options for GoldenDict's files, not both",
                ));
            }
            index(&settings, lists).map_err(failed)
        }
        "links" => links(&settings, arguments.out.as_deref(), arguments.report).map_err(failed),
        "dict-id" if arguments.files.is_empty() => Err(misused("FILE is missing")),
        "dict-id" => dict_id(&arguments.files, arguments.are_one_dictionary).map_err(failed),
        "doctor" => {
            // The second part runs, and its error is told, even when the first one has failed.
            let parts = [
                doctor(&settings),
                crate::video::doctor(&settings, arguments.video),
            ];
            let errors: Vec<String> = parts.into_iter().filter_map(Result::err).collect();
            if errors.is_empty() {
                Ok(())
            } else {
                Err(failed(errors.join(". ")))
            }
        }
        "setup-anki" => {
            if arguments.collection_only && arguments.listen_port.is_some() {
                return Err(misused(
                    "--collection-only and --listen-port cannot be used together",
                ));
            }
            let report = anki::setup(
                &settings,
                arguments.dry_run,
                arguments.collection_only,
                arguments.listen_port,
            )
            .map_err(failed)?;
            print(&report).map_err(failed)
        }
        "analyze" => {
            let Arguments {
                format,
                words,
                lines,
                word,
                ..
            } = arguments;
            match &lines {
                None if words.is_empty() => Err(misused("TEXT is missing")),
                Some(_) if !words.is_empty() => Err(misused("give TEXT or --lines FILE, not both")),
                Some(_) if format == Format::Raw => {
                    Err(misused("--format raw takes words, not --lines FILE"))
                }
                _ if format == Format::Raw && word.is_some() => Err(misused(
                    "--format raw shows no selection, so it takes no --word W",
                )),
                _ => {
                    let word = word.as_deref().unwrap_or_default();
                    analyze(&settings, format, &words, lines.as_deref(), word).map_err(failed)
                }
            }
        }
        "lex" if arguments.words.is_empty() => Err(misused("WORD is missing")),
        "lex" => lex(&settings, &arguments.words).map_err(failed),
        _ => unreachable!("{name} is in COMMANDS but not here"),
    }
}

/// Compiles the morphology database into the data folder and prints what was in it.
fn build_data(settings: &Settings, db: &Path, evidence: Option<&Path>) -> Result<(), String> {
    let index = settings.data_dir.join(morph::FILE_NAME);
    let (Report { counts, warnings }, matches) =
        build_with_evidence(db, &index, LEMMA_PATCHES, ROOT_OVERRIDES, evidence)?;
    if evidence.is_some() {
        print(&format!(
            "dictionary roots: {} lexemes supported by both, {} by Buckwalter alone, {} conflicts left unresolved\n",
            matches.both, matches.buckwalter_only, matches.conflicts
        ))?;
    }
    for warning in warnings {
        complain(&format!("gd-arabic build-data: warning: {warning}"));
    }
    for lexeme in order::check_tables(&Morph::open(&index)?, &order::table_keys()) {
        complain(&format!(
            "gd-arabic build-data: warning: the order of the readings names a lexeme that the \
             database does not have: {lexeme}"
        ));
    }
    let used = |changes: &[usize]| changes.iter().filter(|&&number| number > 0).count();
    print(&format!(
        "prefixes: {} entries, {} keys\n\
         suffixes: {} entries, {} keys\n\
         stems: {} entries, {} keys\n\
         pairs: {} prefix-stem, {} stem-suffix, {} prefix-suffix\n\
         lexemes: {}, {} of them with a masked root\n\
         corrected names: {} of {}, {} stem lines\n\
         corrected roots: {} of {}, {} lexemes\n\
         written to {}\n",
        counts.prefixes.entries,
        counts.prefixes.keys,
        counts.suffixes.entries,
        counts.suffixes.keys,
        counts.stems.entries,
        counts.stems.keys,
        counts.pairs_ab,
        counts.pairs_bc,
        counts.pairs_ac,
        counts.lexemes,
        counts.masked_lexemes,
        used(&counts.patched_lines),
        counts.patched_lines.len(),
        counts.patched_lines.iter().sum::<usize>(),
        used(&counts.overridden_lexemes),
        counts.overridden_lexemes.len(),
        counts.overridden_lexemes.iter().sum::<usize>(),
        index.display(),
    ))
}

/// Builds `headwords.idx` in the data folder and prints what was read: the headword lists that
/// GoldenDict has written, or the text files of the folder `lists`.
fn index(settings: &Settings, lists: Option<&Path>) -> Result<(), String> {
    let index = settings.data_dir.join(headwords::FILE_NAME);
    let report = match lists {
        Some(folder) => headwords::build_from_lists(folder, &index)?,
        None => headwords::build(
            &settings.gd_config,
            &settings.gd_index_dir,
            &settings.group,
            &index,
        )?,
    };
    let kinds = |counts: &Counts| {
        format!(
            "{} words, {} root notations, {} phrases, {} other, {} not Arabic or too long",
            counts.words, counts.root_notations, counts.phrases, counts.other, counts.left_out
        )
    };
    let mut out = String::new();
    for dictionary in &report.dictionaries {
        let (name, counts) = (&dictionary.name, &dictionary.counts);
        let (number, kinds) = (counts.total(), kinds(counts));
        out.push_str(&format!("{name}: {number} headwords, of them {kinds}\n"));
    }
    for name in &report.without_list {
        out.push_str(&format!(
            "{name}: no headword list (not indexed yet: start GoldenDict once and let it finish; or \
             a kind of dictionary without one)\n"
        ));
    }
    let all: Counts = report.dictionaries.iter().map(|d| d.counts).sum();
    out.push_str(&format!(
        "dictionaries: {} read, {} without a headword list\n\
         headwords: {} read, of them {}\n\
         index: {} spellings of {} words, {} roots\n\
         written to {}\n",
        report.dictionaries.len(),
        report.without_list.len(),
        all.total(),
        kinds(&all),
        report.spellings,
        report.words,
        report.roots,
        index.display(),
    ));
    print(&out)
}

/// Writes the link table into the data folder or into the folder `out`, and prints how much is in it.
/// With `report` it also prints the keys with the most lines and everything that was left out.
fn links(settings: &Settings, out: Option<&Path>, report: bool) -> Result<(), String> {
    let morph = Morph::open(&settings.data_dir.join(morph::FILE_NAME))?;
    let headwords = Headwords::open(&settings.data_dir.join(headwords::FILE_NAME))?;
    headwords.verify()?;
    let (include_root, lane) = (settings.include_root, &settings.lane_dictionary);
    let table = links::build(&morph, &headwords, include_root, lane);
    let folder = match out {
        Some(folder) => folder.to_path_buf(),
        None => settings.data_dir.join(links::FOLDER),
    };
    let [aff, dic] = table.write(&folder)?;
    let mut text = format!(
        "keys: {} written, {} left out\n\
         lines: {}, of them {} keys, {} spellings, {} twins, {} roots, {} root notations, \
         {} verbs with ه\n\
         values left out: {}\n\
         keys cut by the limit: {}\n\
         written to {}: {} with {aff} bytes, {} with {dic} bytes\n",
        table.number_of_keys(),
        table.keys_left_out,
        table.number_of_lines(),
        table.number_of_keys(),
        table.number_of(Kind::Spelling),
        table.number_of(Kind::Twin),
        table.number_of(Kind::Root),
        table.number_of(Kind::RootNotation),
        table.number_of(Kind::VerbWithObject),
        table.values_left_out.len(),
        table.cut.len(),
        folder.display(),
        links::AFF_FILE,
        links::DIC_FILE,
    );
    if report {
        let longest = table.longest(20).into_iter();
        let longest = longest.map(|(key, lines, collected)| {
            format!("  lines: {lines}  collected: {collected}  key: {key}\n")
        });
        let cut = table.cut.iter();
        let cut = cut.map(|(key, lost)| format!("  lines lost: {lost}  key: {key}\n"));
        let left_out = table.values_left_out.iter();
        let left_out = left_out.map(|(key, value)| format!("  key: {key}  value: {value}\n"));
        for (title, rows) in [
            ("keys with the most lines", longest.collect::<String>()),
            ("keys cut by the limit", cut.collect()),
            ("values left out", left_out.collect()),
        ] {
            if !rows.is_empty() {
                text.push_str(&format!("{title}:\n{rows}"));
            }
        }
    }
    text.push_str(
        "A running GoldenDict uses the old link table until you restart it or press F5 in it \
         (\"Rescan files\").\n",
    );
    print(&text)
}

/// Prints the id of each dictionary and its main file. When the files are one dictionary, there is one line,
/// with the first of them.
fn dict_id(files: &[PathBuf], are_one_dictionary: bool) -> Result<(), String> {
    let line = |id: String, file: &Path| format!("{id}\t{}\n", file.display());
    let text = if are_one_dictionary {
        line(id_of_files(files)?, &files[0])
    } else {
        let lines = files
            .iter()
            .map(|file| Ok(line(id_of_dictionary(file)?, file)));
        lines.collect::<Result<String, String>>()?
    };
    print(&text)
}

/// Checks the whole set-up and prints a line for each check. The command fails when a check does.
fn doctor(settings: &Settings) -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|error| format!("cannot find the path of the program itself: {error}"))?;
    let running_since = doctor::goldendict_start(Path::new("/proc"));
    let lines = doctor::examine(settings, &program, &order::table_keys(), running_since);
    let text = lines.iter().map(|line| format!("{line}\n"));
    print(&text.collect::<String>())?;
    let failed = lines.iter().filter(|line| line.level == Level::Fail);
    match failed.count() {
        0 => Ok(()),
        1 => Err("1 check has failed".to_string()),
        number => Err(format!("{number} checks have failed")),
    }
}

/// Prints what the program thinks of each word of a text: the words joined with a space, or each line
/// of the file `lines`. With `Format::Raw` every word is given to the analyzer as it is.
///
/// With `headwords.idx` it also shows where the links go, and what a lookup of `word` would select.
fn analyze(
    settings: &Settings,
    format: Format,
    words: &[String],
    lines: Option<&Path>,
    word: &str,
) -> Result<(), String> {
    let morph = Morph::open(&settings.data_dir.join(morph::FILE_NAME))?;
    if format == Format::Raw {
        for word in words {
            let mut line = String::new();
            write_json(&mut line, word, &morph.analyze_raw(word));
            print(&line)?;
        }
        return Ok(());
    }
    let index = settings.data_dir.join(headwords::FILE_NAME);
    let headwords = index.exists().then(|| Headwords::open(&index));
    let headwords = headwords.transpose()?;
    if let Some(headwords) = &headwords {
        headwords.verify()?;
    }
    let text = match lines {
        Some(file) => fs::read_to_string(file)
            .map_err(|error| format!("cannot read {}: {error}", file.display()))?,
        None => words.join(" "),
    };
    // A sentence in the search bar can have several lines, but in a file each line is a text of its own.
    let texts = match lines {
        Some(_) => text.lines().collect(),
        None => vec![&*text],
    };
    let show = |analyzed: &AnalyzedToken, link: Option<Link>| match format {
        Format::Json => json_line(analyzed, link).map_err(|error| error.to_string()),
        _ => Ok(for_people(analyzed, link)),
    };
    for text in texts {
        let mut out = String::new();
        if let Some(headwords) = &headwords {
            let sentence = Sentence::new(&morph, headwords, text, usize::MAX);
            let selected = describe(&sentence, word).selected;
            for (place, piece) in sentence.pieces.iter().enumerate() {
                let Some(word) = &piece.word else { continue };
                let selected = selected.iter().find(|selected| selected.place == place);
                out.push_str(&show(&word.analyzed, Some((word, selected)))?);
            }
        } else {
            let tokens = text::tokenize(text);
            for (i, token) in tokens.iter().enumerate() {
                if token.kind == TokenKind::Word {
                    let analyzed = analyze_in_text(&morph, token.text, &tokens[i + 1..]);
                    out.push_str(&show(&analyzed, None)?);
                }
            }
        }
        print(&out)?;
    }
    Ok(())
}

/// What `analyze` can say about the link of a word: the word itself, and how it is selected if it is.
type Link<'a> = (&'a Word<'a>, Option<&'a Selected<'a>>);

/// The analysis of a word for other programs, as one JSON object.
fn json_line(word: &AnalyzedToken, link: Option<Link>) -> serde_json::Result<String> {
    let Some((
        Word {
            content,
            roots,
            chosen,
            target,
            ..
        },
        selected,
    )) = link
    else {
        return Ok(serde_json::to_string(word)? + "\n");
    };
    let mut object = serde_json::to_value(word)?;
    object["target"] = json!(target);
    object["selected"] = json!(selected.is_some());
    let active = selected.and_then(|selected| selected.active);
    for at in 0..word.readings.len() {
        let reading = &mut object["readings"][at];
        reading["content"] = json!(content[at]);
        reading["chosen"] = json!(*chosen == Some(at));
        reading["active"] = json!(active == Some(at));
        reading["roots"] = json!(roots[at]);
    }
    Ok(object.to_string() + "\n")
}

/// So that nobody has to guess whether a field is missing or empty.
fn or_none(field: &str) -> &str {
    if field.is_empty() {
        "none"
    } else {
        field
    }
}

/// The analysis of a word for people. The first letter of every line is a Latin one, so that a
/// terminal that knows both directions of writing prints the line from left to right.
fn for_people(word: &AnalyzedToken, link: Option<Link>) -> String {
    let yes_or_no = |value| if value { "yes" } else { "no" };
    let form = or_none(word.form.as_deref().unwrap_or_default());
    let mut out = format!("token: {}  form: {form}", word.token);
    if let Some((Word { target, .. }, selected)) = link {
        out.push_str(&format!(
            "  target: {}  selected: {}",
            or_none(target.as_deref().unwrap_or_default()),
            yes_or_no(selected.is_some())
        ));
    }
    out.push('\n');
    if word.readings.is_empty() {
        out.push_str("  no reading\n");
    }
    for (reading, number) in word.readings.iter().zip(1..) {
        out.push_str(&format!(
            "{number:>3}. lemma: {}  key: {}  pos: {}  label: {}  rootinfo: {}  lexemes: {}\n     \
             gloss: {}\n     \
             seg: {}  parts: {}  respelled: {}  rescued: {}  marks: {}  closed: {}  score: {:.2}\n",
            reading.lemma,
            reading.key,
            reading.pos,
            reading.label,
            or_none(&reading.rootinfo),
            reading.lexemes.join(", "),
            reading.gloss,
            reading.seg,
            reading.parts,
            yes_or_no(reading.respelled),
            yes_or_no(reading.rescued),
            reading.marks,
            yes_or_no(reading.closed),
            reading.score,
        ));
        if let Some((link, selected)) = link {
            let at = number - 1;
            let active = selected.and_then(|selected| selected.active);
            let roots: Vec<String> = link.roots[at].iter().map(|root| root.join(" ")).collect();
            out.push_str(&format!(
                "     content: {}  chosen: {}  active: {}  roots: {}\n",
                yes_or_no(link.content[at]),
                yes_or_no(link.chosen == Some(at)),
                yes_or_no(active == Some(at)),
                or_none(&roots.join(" | ")),
            ));
        }
    }
    out.push('\n');
    out
}

/// Prints the lexemes that have one of the words as their dictionary form, each on a line of its
/// own: dictionary form, word class, root information and gloss. Vowel marks do not count.
fn lex(settings: &Settings, words: &[String]) -> Result<(), String> {
    let morph = Morph::open(&settings.data_dir.join(morph::FILE_NAME))?;
    let lexemes = morph.lexemes().into_iter().map(|lexeme| {
        let lemma = morph::plain_alef(lexeme.lemma);
        let line = format!(
            "{lemma}\t{}\t{}\t{}\n",
            lexeme.pos, lexeme.rootinfo, lexeme.gloss
        );
        (morph::lemma_key(lexeme.lemma), line)
    });
    let lexemes: Vec<(String, String)> = lexemes.collect();
    let mut lines: Vec<&str> = Vec::new();
    for word in words {
        let word = morph::lemma_key(word);
        for (_, line) in lexemes.iter().filter(|(lemma, _)| *lemma == word) {
            // Two lexemes can differ only in the number of their sense, which is not shown.
            if !lines.contains(&line.as_str()) {
                lines.push(line);
            }
        }
    }
    print(&lines.concat())
}

/// The page that GoldenDict shows for a looked-up word and the sentence in its search bar. Empty when
/// there is nothing Arabic, because then GoldenDict does not show the block at all.
fn lookup(arguments: Arguments) -> Result<String, String> {
    // GoldenDict puts its backslashes into the sentence only, so the word is used as it is.
    let word = arguments.word.unwrap_or_default();
    let search_bar = text::unescape_search_bar(&arguments.sentence.unwrap_or_default());
    let sentence = text_to_show(&search_bar, &word);
    if !text::has_arabic(sentence) {
        return Ok(String::new());
    }
    let settings = Settings::load(arguments.options)?;
    let data_dir = &settings.data_dir;
    let morph = Morph::open(&data_dir.join(morph::FILE_NAME))?;
    let headwords = Headwords::open(&data_dir.join(headwords::FILE_NAME))?;
    let sentence = Sentence::new(&morph, &headwords, sentence, MAX_WORDS);
    let mut page = render::page(&sentence, &word);
    if let Err(message) = anki::start(&settings) {
        page.push_str(&format!(
            "<div class=\"gda-error\">gd-arabic Anki: {}</div>\n",
            text::html_escape(&message)
        ));
    }
    Ok(page)
}

/// Runs the lookup and makes a short message for the page out of an error or a panic. The exit
/// status stays 0: with another one GoldenDict puts a warning of its own above what was printed
/// (GoldenDict-ng 26.11.3, src/dict/programs.cc).
fn page_or_message(lookup: impl FnOnce() -> Result<String, String> + UnwindSafe) -> String {
    catch_panic(lookup).unwrap_or_else(|message| {
        let message = text::html_escape(&message);
        format!("<div class=\"gd-arabic gda-error\">gd-arabic: {message}</div>\n")
    })
}

/// Reads an AnkiConnect request on stdin and prints the one for the Arabic card. `false` means that it is
/// not about an Arabic word.
fn anki_rewrite(options: Options) -> Result<bool, String> {
    let mut request = Vec::new();
    if io::stdin().read_to_end(&mut request).is_err() {
        // What cannot be read is no request.
        return Ok(false);
    }
    match catch_panic(|| anki::rewrite(&request, options))? {
        Some(request) => print(&(request + "\n")).map(|()| true),
        None => Ok(false),
    }
}

/// Makes an error out of a panic. This is for what reads the indexes without a test of the whole file,
/// because it has no time for one.
pub(crate) fn catch_panic<T>(
    run: impl FnOnce() -> Result<T, String> + UnwindSafe,
) -> Result<T, String> {
    panic::catch_unwind(run).unwrap_or_else(|cause| {
        Err(match panic_text(&*cause) {
            // A `headwords.idx` that turns out to be damaged while it is read is no mistake of the
            // program.
            headwords::DAMAGED => headwords::DAMAGED.to_string(),
            text => format!("internal error: {text}"),
        })
    })
}

fn panic_text(cause: &(dyn Any + Send)) -> &str {
    if let Some(text) = cause.downcast_ref::<String>() {
        text
    } else if let Some(text) = cause.downcast_ref::<&str>() {
        text
    } else {
        "no details"
    }
}

/// Whether a setup command changes anything, and whether it asks first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mode {
    /// Only show what would be done.
    DryRun,
    /// Ask before each choice.
    Ask,
    /// Apply everything without a question.
    Yes,
}

/// Writes a line to stdout. `println!` would panic when the reader has gone.
pub(crate) fn say(line: fmt::Arguments<'_>) -> Result<(), String> {
    print(&format!("{line}\n"))
}

/// Writes to stdout. That the reader has gone, as in `gd-arabic --help | head -1`, is no error.
fn print(text: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    let written = stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush());
    match written {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            Err(format!("cannot write the text: {error}"))
        }
        _ => Ok(()),
    }
}

/// Asks something on stderr. The answer is to be typed on the same line.
pub(crate) fn prompt(question: &str) {
    let _ = write!(io::stderr(), "{question} ");
}

/// Writes a message to stderr. `eprintln!` would panic when stderr cannot be written.
pub(crate) fn complain(message: &str) {
    let _ = writeln!(io::stderr(), "{message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Arguments {
        let mut arguments = Arguments::default();
        arguments.read(lexopt::Parser::from_args(args)).unwrap();
        arguments
    }

    #[test]
    fn config_and_data_dir_are_read_before_and_after_the_command_name() {
        for args in [
            ["--config", "/config", "--data-dir", "/data", "lex"],
            ["lex", "--config", "/config", "--data-dir", "/data"],
        ] {
            let arguments = read(&args);
            assert_eq!(arguments.action, Action::Command("lex"));
            assert_eq!(arguments.options.config_file, Some("/config".into()));
            assert_eq!(arguments.options.data_dir, Some("/data".into()));
        }
    }

    #[test]
    fn the_options_for_the_files_of_goldendict() {
        for command in ["index", "doctor"] {
            let args = format!("{command} --group Group --gd-config /config --gd-index-dir /index");
            let options = read(&args.split(' ').collect::<Vec<_>>()).options;
            assert_eq!(options.group.as_deref(), Some("Group"));
            assert_eq!(options.gd_config, Some("/config".into()));
            assert_eq!(options.gd_index_dir, Some("/index".into()));
        }
        let options = read(&["anki-rewrite", "--gd-config", "/config"]).options;
        assert_eq!(options.gd_config, Some("/config".into()));
    }

    #[test]
    fn an_error_and_a_panic_become_a_message_in_the_page() {
        let page = page_or_message(|| Err("no <word>".to_string()));
        let expected = "<div class=\"gd-arabic gda-error\">gd-arabic: no &lt;word&gt;</div>\n";
        assert_eq!(page, expected);

        let word = "كتاب".to_string();
        let page = page_or_message(move || panic!("no entry for {word}"));
        let expected = "<div class=\"gd-arabic gda-error\">\
                        gd-arabic: internal error: no entry for كتاب</div>\n";
        assert_eq!(page, expected);

        let page = page_or_message(|| panic!("{}", headwords::DAMAGED));
        let message = format!("gd-arabic: {}</div>\n", headwords::DAMAGED);
        assert!(page.ends_with(&message), "{page}");
    }
}
