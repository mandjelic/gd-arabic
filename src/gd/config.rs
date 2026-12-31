// SPDX-License-Identifier: GPL-3.0-or-later

//! GoldenDict's settings file, as far as gd-arabic uses it.
//!
//! The file holds secrets too: the key for Forvo, the password of a proxy, the headers of an HTTP
//! service. So only the fields of `Config` are taken out of it, the rest is forgotten at once, and no
//! message quotes the file.
//!
//! The names of the elements, and what counts when one is missing, are those of GoldenDict-ng 26.11.3
//! (src/config.cc), with one difference: when the list of the programs, MediaWikis, web sites or DICT
//! servers is missing, GoldenDict takes its default entries, and here the list is empty. GoldenDict
//! always writes these four lists, also when nothing is in them.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use roxmltree::{Document, Node};

use super::dictid::{clean, id_of};

#[derive(Debug, PartialEq)]
pub struct Config {
    pub groups: Vec<Group>,
    pub programs: Vec<Program>,
    /// The ids of the MediaWikis, web sites, HTTP services and DICT servers.
    pub online_ids: Vec<String>,
    /// The ids of the dictionaries that are switched off. GoldenDict takes them out of every group
    /// when it runs, but they are still listed there.
    pub inactive: Vec<String>,
    pub hunspell: Hunspell,
    pub anki: AnkiConnect,
    /// Whether GoldenDict takes `كِتَاب` and `كتاب` for the same word.
    pub ignore_diacritics: bool,
    /// Whether GoldenDict drops the punctuation at both ends of a word.
    pub ignore_punctuation: bool,
}

/// A dictionary group.
#[derive(Debug, PartialEq)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub dictionaries: Vec<Dictionary>,
}

/// A dictionary as a group lists it.
#[derive(Debug, PartialEq)]
pub struct Dictionary {
    pub id: String,
    pub name: String,
}

/// A program that GoldenDict starts for a lookup, such as this one.
#[derive(Debug, PartialEq)]
pub struct Program {
    pub id: String,
    pub name: String,
    pub command_line: String,
    pub enabled: bool,
    /// What the program prints: 0 sound, 1 plain text, 2 HTML, 3 the words that begin like the typed
    /// one (`Program::Type` in src/config.hh).
    pub kind: i32,
    pub icon: String,
}

/// The morphology dictionaries.
#[derive(Debug, Default, PartialEq)]
pub struct Hunspell {
    pub dictionaries_path: String,
    /// The names of those that are switched on: `ja_JP` for `ja_JP.aff` and `ja_JP.dic`.
    pub enabled: Vec<String>,
}

/// How GoldenDict sends a word to Anki.
#[derive(Debug, PartialEq)]
pub struct AnkiConnect {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub deck: String,
    pub model: String,
    // The names of the fields.
    pub word: String,
    pub text: String,
    pub sentence: String,
    pub add_audio: bool,
}

impl Config {
    pub fn read(path: &Path) -> Result<Config, String> {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        // The error itself is not shown, because it can name what stands in the file.
        let document = Document::parse(&text)
            .map_err(|_| format!("cannot read {}: it is not valid XML", path.display()))?;
        Ok(Config::of(document.root_element()))
    }

    /// `root` is the element `<config>`.
    pub(crate) fn of(root: Node) -> Config {
        let preferences = child(root, "preferences");
        let preference = |name| preferences.and_then(|all| child(all, name));
        Config {
            groups: list(root, "groups", "group")
                .map(|group| Group {
                    id: attribute(group, "id"),
                    name: attribute(group, "name"),
                    dictionaries: children(group, "dictionary")
                        .map(|dictionary| Dictionary {
                            id: text(dictionary),
                            name: attribute(dictionary, "name"),
                        })
                        .collect(),
                })
                .collect(),
            programs: list(root, "programs", "program")
                .map(|program| Program {
                    id: attribute(program, "id"),
                    name: attribute(program, "name"),
                    command_line: attribute(program, "commandLine"),
                    enabled: attribute(program, "enabled") == "1",
                    kind: attribute(program, "type").parse().unwrap_or(0),
                    icon: attribute(program, "icon"),
                })
                .collect(),
            online_ids: [
                ("mediawikis", "mediawiki"),
                ("websites", "website"),
                ("httpServices", "httpService"),
                ("dictservers", "server"),
            ]
            .into_iter()
            .flat_map(|(outer, inner)| list(root, outer, inner))
            .map(|source| attribute(source, "id"))
            .collect(),
            inactive: list(root, "inactiveDictionaries", "dictionary")
                .map(text)
                .collect(),
            hunspell: child(root, "hunspell").map_or_else(Hunspell::default, |hunspell| Hunspell {
                dictionaries_path: attribute(hunspell, "dictionariesPath"),
                enabled: children(hunspell, "enabled").map(text).collect(),
            }),
            anki: preference("ankiConnectServer")
                .map_or_else(AnkiConnect::default, AnkiConnect::of),
            ignore_diacritics: preference("ignoreDiacritics").is_some_and(is_on),
            ignore_punctuation: preference("ignorePunctuation").is_none_or(is_on),
        }
    }

    /// The group with this name.
    pub fn group(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|group| group.name == name)
    }

    /// What to say when there is no such group. `file` is the file of these settings.
    pub fn no_group(&self, file: &Path, name: &str) -> String {
        let groups: Vec<&str> = self.groups.iter().map(|g| g.name.as_str()).collect();
        let groups = if groups.is_empty() {
            "it has no groups yet".to_string()
        } else {
            format!("its groups are: {}", groups.join(", "))
        };
        format!("{} has no group \"{name}\"; {groups}", file.display())
    }

    /// Whether this is the id of an inactive dictionary, a program or an online dictionary. None of them
    /// can have a headword list that counts.
    pub(crate) fn is_excluded(&self, id: &str) -> bool {
        self.inactive.iter().any(|inactive| inactive == id)
            || self.programs.iter().any(|program| program.id == id)
            || self.online_ids.iter().any(|online| online == id)
    }

    /// The dictionaries of a group that can have a headword list, in the order of the group. Left out
    /// are the inactive ones, the programs, the online dictionaries and the morphology dictionaries.
    /// A few other kinds have no headword list either (Forvo, voices, Lingua, transliterations), but
    /// nothing in the settings tells them from a dictionary that is made of files.
    ///
    /// A dictionary that the group lists more than once counts once, in its first place, as in
    /// GoldenDict (src/instances.cc, `Group::Group`).
    ///
    /// `None` when there is no such group.
    pub fn members(&self, group: &str) -> Option<Vec<&Dictionary>> {
        let group = self.group(group)?;
        let morphology: Vec<String> = self.hunspell.ids().collect();
        let is_left_out = |id: &String| self.is_excluded(id) || morphology.contains(id);
        let mut seen = HashSet::new();
        let members = group.dictionaries.iter();
        let members = members.filter(|member| !is_left_out(&member.id) && seen.insert(&member.id));
        Some(members.collect())
    }
}

impl Program {
    /// The number of the type Html (GoldenDict-ng 26.11.3, src/config.hh).
    pub(crate) const HTML: i32 = 2;
}

impl Hunspell {
    /// The id of the morphology dictionary with this name, whether it is switched on or not. GoldenDict
    /// takes the paths of the two files from Qt, which cleans them, so it does not matter how the folder is
    /// spelled in the settings (src/dict/hunspell.cc, `findDataFiles`).
    pub fn id(&self, name: &str) -> String {
        let folder = Path::new(&self.dictionaries_path);
        id_of(&["aff", "dic"].map(|ending| clean(&folder.join(format!("{name}.{ending}")))))
    }

    /// The ids of the morphology dictionaries that are switched on.
    fn ids(&self) -> impl Iterator<Item = String> + '_ {
        self.enabled.iter().map(|name| self.id(name))
    }
}

impl AnkiConnect {
    /// `element` is `<ankiConnectServer>`.
    pub(crate) fn of(element: Node) -> AnkiConnect {
        let field = |name| child(element, name).map(text).unwrap_or_default();
        AnkiConnect {
            enabled: attribute(element, "enabled") == "1",
            host: field("host"),
            port: field("port").parse().unwrap_or(0),
            deck: field("deck"),
            model: field("model"),
            word: field("word"),
            text: field("text"),
            sentence: field("sentence"),
            add_audio: child(element, "addAudio").is_none_or(is_on),
        }
    }
}

impl Default for AnkiConnect {
    fn default() -> AnkiConnect {
        AnkiConnect {
            enabled: false,
            host: "127.0.0.1".to_string(),
            port: 8765,
            deck: String::new(),
            model: String::new(),
            word: "word".to_string(),
            text: "selected_text".to_string(),
            sentence: "marked_sentence".to_string(),
            add_audio: true,
        }
    }
}

pub(crate) fn unique<'a, 'd>(
    parent: Node<'a, 'd>,
    name: &str,
) -> Result<Option<Node<'a, 'd>>, String> {
    let mut nodes = parent.children().filter(|child| child.has_tag_name(name));
    let node = nodes.next();
    if nodes.next().is_some() {
        return Err(format!("duplicate <{name}> in GoldenDict settings"));
    }
    Ok(node)
}

pub(crate) fn append(xml: &str, parent: Node, child: &str) -> Result<String, String> {
    let range = parent.range();
    let element = &xml[range.clone()];
    let mut updated = xml.to_owned();
    if element.ends_with("/>") {
        updated.replace_range(
            range.end - 2..range.end,
            &format!(">{child}</{}>", parent.tag_name().name()),
        );
    } else {
        let end = range.start + element.rfind("</").ok_or("missing XML closing tag")?;
        updated.insert_str(end, child);
    }
    Ok(updated)
}

/// The elements with this name that stand directly inside another one.
fn children<'a, 'input>(
    parent: Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    let children = parent.children();
    children.filter(move |child| child.has_tag_name(name))
}

fn child<'a, 'input>(parent: Node<'a, 'input>, name: &'static str) -> Option<Node<'a, 'input>> {
    children(parent, name).next()
}

/// The elements `<inner>` of the list `<outer>`.
fn list<'a, 'input>(
    root: Node<'a, 'input>,
    outer: &'static str,
    inner: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    let outer = child(root, outer).into_iter();
    outer.flat_map(move |outer| children(outer, inner))
}

/// An attribute that is missing is empty, and so is a missing text.
fn attribute(element: Node, name: &str) -> String {
    element.attribute(name).unwrap_or_default().to_string()
}

fn text(element: Node) -> String {
    element.text().unwrap_or_default().to_string()
}

fn is_on(element: Node) -> bool {
    text(element) == "1"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::GD_CONFIG;

    fn config(xml: &str) -> Config {
        Config::of(Document::parse(xml).unwrap().root_element())
    }

    fn strings<const N: usize>(strings: [&str; N]) -> Vec<String> {
        strings.map(String::from).to_vec()
    }

    #[test]
    fn everything_that_is_used_is_found() {
        let config = config(GD_CONFIG);
        let groups = config.groups.iter();
        let groups: Vec<_> = groups.map(|g| (g.id.as_str(), g.name.as_str())).collect();
        assert_eq!(groups, [("1", "日本語"), ("808405264", "Arabic")]);
        let japanese = [
            ("dddddddddddddddddddddddddddddddd", "Dictionary D"),
            (
                "a4b0c0b061cead2d9377d20dbf976b42",
                "Japanese (JP) Morphology",
            ),
        ];
        let dictionary = |(id, name): (&str, &str)| Dictionary {
            id: id.to_string(),
            name: name.to_string(),
        };
        assert_eq!(config.groups[0].dictionaries, japanese.map(dictionary));
        assert_eq!(config.groups[1].dictionaries.len(), 11);
        assert_eq!(config.groups[1].dictionaries[6].name, "B & Sons");

        assert_eq!(config.programs.len(), 2);
        let program = Program {
            id: "1".repeat(32),
            name: "gd-arabic".to_string(),
            command_line: "/bin/gd-arabic --word %GDWORD% --sentence %GDSEARCH%".to_string(),
            enabled: true,
            kind: 2,
            icon: "gd.svg".to_string(),
        };
        assert_eq!(config.programs[0], program);
        assert!(!config.programs[1].enabled);
        assert_eq!(config.programs[1].kind, 0);

        let mut online_ids = config.online_ids.clone();
        online_ids.sort();
        assert_eq!(
            online_ids,
            ["2", "3", "4", "5"].map(|digit| digit.repeat(32))
        );
        assert_eq!(config.inactive, ["6".repeat(32)]);
        assert_eq!(config.hunspell.dictionaries_path, "/usr/share/hunspell");
        assert_eq!(config.hunspell.enabled, strings(["ja_JP", "ar_GDARABIC"]));
        let anki = AnkiConnect {
            enabled: true,
            host: "127.0.0.1".to_string(),
            port: 8766,
            deck: "Sentences".to_string(),
            model: "Basic".to_string(),
            word: "Expression".to_string(),
            text: "Definition".to_string(),
            sentence: "Context".to_string(),
            add_audio: false,
        };
        assert_eq!(config.anki, anki);
        assert!(!config.ignore_diacritics);
        assert!(config.ignore_punctuation);
    }

    #[test]
    fn what_is_missing_has_its_default_and_a_missing_list_is_empty() {
        let empty = config("<config/>");
        assert!(empty.groups.is_empty() && empty.programs.is_empty());
        assert!(empty.online_ids.is_empty() && empty.inactive.is_empty());
        assert_eq!(empty.hunspell, Hunspell::default());
        assert_eq!(empty.anki, AnkiConnect::default());
        assert!(!empty.ignore_diacritics);
        assert!(empty.ignore_punctuation);
        assert_eq!(config("<config><preferences/></config>"), empty);

        // Once the element is there, what is missing in it is empty.
        let bare = "<config><preferences><ankiConnectServer/></preferences></config>";
        let bare = config(bare).anki;
        assert!(!bare.enabled && bare.add_audio);
        assert_eq!((bare.host.as_str(), bare.port), ("", 0));
        assert_eq!((bare.word, bare.text, bare.sentence), Default::default());
    }

    #[test]
    fn the_two_preferences_for_comparing_words() {
        let with = |value: &str| {
            config(&format!(
                "<config><preferences><ignoreDiacritics>{value}</ignoreDiacritics>\
                 <ignorePunctuation>{value}</ignorePunctuation></preferences></config>"
            ))
        };
        let on = with("1");
        assert!(on.ignore_diacritics && on.ignore_punctuation);
        for value in ["0", "", "true"] {
            let off = with(value);
            assert!(!off.ignore_diacritics && !off.ignore_punctuation, "{value}");
        }
    }

    #[test]
    fn the_members_of_a_group_are_those_that_can_have_a_headword_list() {
        let config = config(GD_CONFIG);
        let names = |group| {
            let members = config.members(group)?.into_iter();
            Some(
                members
                    .map(|member| member.name.as_str())
                    .collect::<Vec<_>>(),
            )
        };
        let arabic = ["Dictionary A", "B & Sons", "Voice", "Dictionary C"];
        assert_eq!(names("Arabic").unwrap(), arabic);
        assert_eq!(names("日本語").unwrap(), ["Dictionary D"]);
        assert_eq!(names("arabic"), None);
        assert_eq!(names("Arab"), None);
    }

    #[test]
    fn the_folder_of_the_morphology_dictionaries_can_be_spelled_in_several_ways() {
        // GoldenDict-ng 26.11.3 was tried with a folder that was spelled in each of these ways, and the
        // dictionary in it always had the same id.
        for folder in [
            "/usr/share/hunspell",
            "/usr/share/hunspell/",
            "/usr/share//hunspell/.",
            "/usr/share/../share/hunspell",
        ] {
            let config = config(&GD_CONFIG.replace("/usr/share/hunspell", folder));
            assert_eq!(config.hunspell.dictionaries_path, folder);
            let id = "a4b0c0b061cead2d9377d20dbf976b42";
            assert_eq!(config.hunspell.id("ja_JP"), id, "{folder}");
            assert_eq!(config.members("日本語").unwrap().len(), 1, "{folder}");
        }
    }

    #[test]
    fn a_dictionary_that_is_listed_twice_is_one_member() {
        let config = config(
            "<config><groups><group name=\"Arabic\">\
             <dictionary name=\"A\">a</dictionary><dictionary name=\"B\">b</dictionary>\
             <dictionary name=\"A again\">a</dictionary><dictionary name=\"C\">c</dictionary>\
             </group></groups></config>",
        );
        let members = config.members("Arabic").unwrap().into_iter();
        let names: Vec<_> = members.map(|member| member.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C"]);
    }

    #[test]
    fn no_secret_is_kept_and_no_error_quotes_the_file() {
        let printed = format!("{:?}", config(GD_CONFIG));
        // The command line of a program is one of the things that are asked for.
        assert_eq!(printed.matches("SECRET").count(), 1, "{printed}");
        assert!(printed.contains("SECRET-COMMAND"));

        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("config");
        for broken in [
            // Cut off in the middle, an unknown entity, a wrong end tag, no XML at all.
            GD_CONFIG.split("<websites>").next().unwrap(),
            &GD_CONFIG.replace("SECRET-KEY", "&SECRET-KEY;"),
            &GD_CONFIG.replace("</apiKey>", "</SECRET-KEY>"),
            "SECRET-KEY",
            "",
        ] {
            fs::write(&file, broken).unwrap();
            let expected = format!("cannot read {}: it is not valid XML", file.display());
            assert_eq!(Config::read(&file).unwrap_err(), expected);
        }
        fs::write(&file, b"<config>\xFF</config>").unwrap();
        for file in [file, folder.path().join("missing")] {
            let error = Config::read(&file).unwrap_err();
            let expected = format!("cannot read {}: ", file.display());
            assert!(error.starts_with(&expected), "{error}");
        }
    }
}
