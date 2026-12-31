// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings that every command works with. A value is taken from the command line, else from
//! the settings file `config.toml`, else from the defaults.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// What the command line says about the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub config_file: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub group: Option<String>,
    pub gd_config: Option<PathBuf>,
    pub gd_index_dir: Option<PathBuf>,
}

/// The settings in use, with all three sources taken into account.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The settings file. It need not exist.
    pub config_file: PathBuf,
    /// The folder of `morph.idx`, `headwords.idx` and `hunspell/`.
    pub data_dir: PathBuf,
    /// The GoldenDict group with the Arabic dictionaries.
    pub group: String,
    /// The settings file of GoldenDict.
    pub gd_config: PathBuf,
    /// The folder where GoldenDict keeps the indexes of its dictionaries.
    pub gd_index_dir: PathBuf,
    /// Whether a click on a word shows the entries of its root as well.
    pub include_root: bool,
    /// The dictionary that files a verb under "verb + ه": a part of its name as GoldenDict's group
    /// shows it, or its id (32 hex digits). Empty when there is no such dictionary.
    pub lane_dictionary: String,
    pub anki: Anki,
}

/// How the Arabic cards are made.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Anki {
    pub deck: String,
    /// The note type.
    pub model: String,
    // The names of its fields. An empty name means that the note type has no such field.
    pub word: String,
    pub sentence: String,
    pub gloss: String,
    pub definition: String,
    pub root: String,
    pub info: String,
    pub audio: String,
    pub allow_duplicate: bool,
    pub tags: Vec<String>,
    /// The built-in receiver talks only to AnkiConnect on this computer.
    pub connect_port: u16,
    /// If set, leave exports to this external router. Only `doctor` reads the file.
    pub router_file: String,
}

impl Default for Anki {
    fn default() -> Anki {
        Anki {
            deck: "Arabic Mining".to_string(),
            model: "Arabic Sentence".to_string(),
            word: "Word".to_string(),
            sentence: "Sentence".to_string(),
            gloss: "Gloss".to_string(),
            definition: "Definition".to_string(),
            root: "Root".to_string(),
            info: "Info".to_string(),
            audio: "Audio".to_string(),
            allow_duplicate: true,
            tags: vec!["gd-arabic".to_string()],
            connect_port: 8765,
            router_file: String::new(),
        }
    }
}

/// `config.toml`. A key that is not in this list is an error, so that a misspelled key does not go
/// unnoticed.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ConfigFile {
    data_dir: Option<PathBuf>,
    group: String,
    gd_config: Option<PathBuf>,
    gd_index_dir: Option<PathBuf>,
    include_root: bool,
    lane_dictionary: String,
    anki: Anki,
}

impl Default for ConfigFile {
    fn default() -> ConfigFile {
        ConfigFile {
            data_dir: None,
            group: "Arabic".to_string(),
            gd_config: None,
            gd_index_dir: None,
            include_root: true,
            lane_dictionary: "Lane".to_string(),
            anki: Anki::default(),
        }
    }
}

impl ConfigFile {
    /// Reads the file. A missing file means that every setting has its default.
    fn read(path: &Path) -> Result<ConfigFile, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(ConfigFile::default()),
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        toml::from_str(&text).map_err(|error| {
            let line = error.span().map(|span| {
                let line_ends = text.bytes().take(span.start).filter(|&byte| byte == b'\n');
                format!(", line {}", line_ends.count() + 1)
            });
            let line = line.unwrap_or_default();
            format!("{}{line}: {}", path.display(), error.message())
        })
    }
}

impl Settings {
    pub fn load(options: Options) -> Result<Settings, String> {
        load_with(options, |name| std::env::var_os(name), std::env::home_dir())
    }
}

/// `Settings::load` with the environment as a parameter, so that a test can choose it without
/// changing the environment of the whole test process.
fn load_with(
    options: Options,
    variable: impl Fn(&str) -> Option<OsString>,
    home: Option<PathBuf>,
) -> Result<Settings, String> {
    // The folders of the XDG Base Directory Specification, which says to ignore a variable that
    // does not hold an absolute path.
    let folder = |name: &str, in_home: &str| {
        let named = variable(name).map(PathBuf::from);
        named
            .filter(|path| path.is_absolute())
            .or_else(|| Some(home.as_ref()?.join(in_home)))
    };
    #[cfg(windows)]
    let (config_home, data_home, cache_home) = (
        folder("APPDATA", "AppData/Roaming"),
        folder("LOCALAPPDATA", "AppData/Local"),
        folder("APPDATA", "AppData/Roaming"),
    );
    #[cfg(not(windows))]
    let config_home = folder("XDG_CONFIG_HOME", ".config");
    #[cfg(not(windows))]
    let data_home = folder("XDG_DATA_HOME", ".local/share");
    #[cfg(not(windows))]
    let cache_home = folder("XDG_CACHE_HOME", ".cache");

    let config_file = path_or(
        options.config_file,
        config_home.as_ref(),
        "gd-arabic/config.toml",
    )?;
    let file = ConfigFile::read(&config_file)?;
    let data_dir = options.data_dir.or(file.data_dir);
    let gd_config = options.gd_config.or(file.gd_config);
    let gd_index_dir = options.gd_index_dir.or(file.gd_index_dir);
    Ok(Settings {
        config_file,
        data_dir: path_or(data_dir, data_home.as_ref(), "gd-arabic")?,
        group: options.group.unwrap_or(file.group),
        gd_config: path_or(gd_config, config_home.as_ref(), "goldendict/config")?,
        gd_index_dir: path_or(gd_index_dir, cache_home.as_ref(), "goldendict/index")?,
        include_root: file.include_root,
        lane_dictionary: file.lane_dictionary,
        anki: file.anki,
    })
}

/// The path that was given, else `name` in `folder`. That the folder is not known matters only when
/// it is needed.
fn path_or(
    given: Option<PathBuf>,
    folder: Option<&PathBuf>,
    name: &str,
) -> Result<PathBuf, String> {
    match (given, folder) {
        (Some(path), _) => Ok(path),
        (None, Some(folder)) => Ok(folder.join(name)),
        (None, None) => Err("cannot find your home folder: HOME is not set".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loads the settings with this text as the settings file and with nothing else set.
    fn load_file(text: &str) -> Result<Settings, String> {
        let folder = tempfile::tempdir().unwrap();
        let config_file = folder.path().join("config.toml");
        std::fs::write(&config_file, text).unwrap();
        load_with(
            Options {
                config_file: Some(config_file),
                ..Options::default()
            },
            |_| None,
            Some("/home/reader".into()),
        )
    }

    #[test]
    fn defaults_without_a_file() {
        let home = tempfile::tempdir().unwrap();
        let settings = load_with(Options::default(), |_| None, Some(home.path().into())).unwrap();
        assert_eq!(
            settings,
            Settings {
                config_file: home.path().join(".config/gd-arabic/config.toml"),
                data_dir: home.path().join(".local/share/gd-arabic"),
                group: "Arabic".to_string(),
                gd_config: home.path().join(".config/goldendict/config"),
                gd_index_dir: home.path().join(".cache/goldendict/index"),
                include_root: true,
                lane_dictionary: "Lane".to_string(),
                anki: Anki {
                    deck: "Arabic Mining".to_string(),
                    model: "Arabic Sentence".to_string(),
                    word: "Word".to_string(),
                    sentence: "Sentence".to_string(),
                    gloss: "Gloss".to_string(),
                    definition: "Definition".to_string(),
                    root: "Root".to_string(),
                    info: "Info".to_string(),
                    audio: "Audio".to_string(),
                    allow_duplicate: true,
                    tags: vec!["gd-arabic".to_string()],
                    connect_port: 8765,
                    router_file: String::new(),
                },
            }
        );
    }

    #[test]
    fn the_xdg_variables_change_the_defaults() {
        let folder = tempfile::tempdir().unwrap();
        let config_home = folder.path().join("config");
        std::fs::create_dir_all(config_home.join("gd-arabic")).unwrap();
        std::fs::write(
            config_home.join("gd-arabic/config.toml"),
            "include_root = false",
        )
        .unwrap();
        let variable = |name: &str| match name {
            "XDG_CONFIG_HOME" => Some(config_home.clone().into()),
            "XDG_DATA_HOME" => Some("/data".into()),
            "XDG_CACHE_HOME" => Some("/cache".into()),
            _ => None,
        };
        // Nothing needs the home folder when all three variables are set.
        let settings = load_with(Options::default(), variable, None).unwrap();
        assert!(!settings.include_root, "the settings file was not found");
        assert_eq!(settings.data_dir, Path::new("/data/gd-arabic"));
        assert_eq!(settings.gd_config, config_home.join("goldendict/config"));
        assert_eq!(settings.gd_index_dir, Path::new("/cache/goldendict/index"));
    }

    #[test]
    fn a_relative_xdg_variable_is_ignored() {
        let home = Some("/home/reader".into());
        let settings = load_with(Options::default(), |_| Some("data".into()), home).unwrap();
        assert_eq!(
            settings.data_dir,
            Path::new("/home/reader/.local/share/gd-arabic")
        );
    }

    #[test]
    fn an_unknown_home_folder_is_an_error_only_when_it_is_needed() {
        let error = load_with(Options::default(), |_| None, None).unwrap_err();
        assert!(error.contains("home folder"), "{error}");
        let options = Options {
            config_file: Some("/nowhere/config.toml".into()),
            data_dir: Some("/data".into()),
            gd_config: Some("/gd/config".into()),
            gd_index_dir: Some("/gd/index".into()),
            group: None,
        };
        assert!(load_with(options, |_| None, None).is_ok());
    }

    #[test]
    fn the_file_changes_only_what_it_names() {
        let settings = load_file(
            "data_dir = \"/data\"\n\
             [anki]\n\
             gloss = \"\"\n",
        )
        .unwrap();
        assert_eq!(settings.data_dir, Path::new("/data"));
        assert_eq!(settings.group, "Arabic");
        assert_eq!(settings.anki.gloss, "");
        assert_eq!(settings.anki.word, "Word");
    }

    #[test]
    fn the_command_line_is_stronger_than_the_file() {
        let text = "data_dir = \"/file\"\n\
                    group = \"File\"\n\
                    gd_config = \"/file/config\"\n\
                    gd_index_dir = \"/file/index\"\n\
                    lane_dictionary = \"File Lane\"\n";
        let settings = load_file(text).unwrap();
        assert_eq!(settings.data_dir, Path::new("/file"));
        assert_eq!(settings.group, "File");
        assert_eq!(settings.gd_config, Path::new("/file/config"));
        assert_eq!(settings.gd_index_dir, Path::new("/file/index"));
        // No option sets this one.
        assert_eq!(settings.lane_dictionary, "File Lane");

        let folder = tempfile::tempdir().unwrap();
        let config_file = folder.path().join("config.toml");
        std::fs::write(&config_file, text).unwrap();
        let options = Options {
            config_file: Some(config_file),
            data_dir: Some("/option".into()),
            group: Some("Option".to_string()),
            gd_config: Some("/option/config".into()),
            gd_index_dir: Some("/option/index".into()),
        };
        let settings = load_with(options, |_| None, None).unwrap();
        assert_eq!(settings.data_dir, Path::new("/option"));
        assert_eq!(settings.group, "Option");
        assert_eq!(settings.gd_config, Path::new("/option/config"));
        assert_eq!(settings.gd_index_dir, Path::new("/option/index"));
    }

    #[test]
    fn a_misspelled_key_is_an_error_that_names_it() {
        let error = load_file("include_root = true\ndata_dri = \"/data\"\n").unwrap_err();
        assert!(error.contains("config.toml, line 2: "), "{error}");
        assert!(error.contains("`data_dri`"), "{error}");
        let error = load_file("[anki]\ndefinitoin = \"Back\"\n").unwrap_err();
        assert!(error.contains("`definitoin`"), "{error}");
    }
}
