// SPDX-License-Identifier: GPL-3.0-or-later

//! Connect the selected local dictionaries without reserializing GoldenDict's
//! settings. Unrelated settings can include credentials and must stay private.

use std::collections::HashSet;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{
    config::{append, unique, Config, Dictionary, Hunspell},
    dictid, hwcache,
};
use crate::{
    anki, doctor, headwords, links, morph,
    settings::Settings,
    text::{has_arabic, html_escape as escape},
};

fn parse(xml: &str) -> Result<Document<'_>, String> {
    let doc = Document::parse(xml).map_err(|_| "Invalid GoldenDict XML")?;
    if !doc.root_element().has_tag_name("config") {
        return Err("Expected a GoldenDict config file".into());
    }
    Ok(doc)
}

fn closed() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let running = doctor::goldendict_start(Path::new("/proc")).is_some();
    #[cfg(windows)]
    let running = {
        let system = std::env::var_os("SystemRoot").ok_or("Cannot find Windows")?;
        let output =
            std::process::Command::new(PathBuf::from(system).join("System32/tasklist.exe"))
                .args(["/FO", "CSV", "/NH"])
                .output()
                .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("Cannot check running programs".into());
        }
        String::from_utf8_lossy(&output.stdout).lines().any(|line| {
            matches!(
                line.split(',')
                    .next()
                    .unwrap_or("")
                    .trim_matches('"')
                    .to_ascii_lowercase()
                    .as_str(),
                "goldendict.exe" | "goldendict-ng.exe"
            )
        })
    };
    if running {
        return Err("Quit GoldenDict completely, including its tray icon, then try again.".into());
    }
    Ok(())
}

fn ask(prompt: &str) -> Result<String, String> {
    eprint!("{prompt} ");
    let mut answer = String::new();
    if io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?
        == 0
    {
        return Err("Cancelled.".into());
    }
    Ok(answer.trim().to_owned())
}

// New profiles can have an empty dictionaryOrder even after indexing.
// Only consider files from the configured folders with a matching cache.
fn local_files(folder: &Path, recursive: bool, entries: &mut Vec<Dictionary>) {
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<_> = files.flatten().collect();
    files.sort_by_key(|f| f.file_name());
    for file in files {
        let path = file.path();
        if file.file_type().is_ok_and(|t| t.is_dir()) {
            if recursive {
                local_files(&path, true, entries);
            }
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let Some(ext) = [".ifo", ".mdx", ".dsl", ".dsl.dz"]
            .into_iter()
            .find(|ext| lower.ends_with(ext))
        else {
            continue;
        };
        if let Ok(id) = dictid::id_of_dictionary(&path) {
            entries.push(Dictionary {
                id,
                name: name[..name.len() - ext.len()].into(),
            });
        }
    }
}

fn discover(root: Node, config: &Config, settings: &Settings) -> Result<Vec<Dictionary>, String> {
    let mut seen = HashSet::new();
    let mut found = vec![];
    // Include dictionaries that GoldenDict has only listed in a group.
    let order = unique(root, "dictionaryOrder")?
        .into_iter()
        .flat_map(|n| n.children());
    let groups = unique(root, "groups")?
        .into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.has_tag_name("group"))
        .flat_map(|n| n.children());
    let mut entries: Vec<_> = order
        .chain(groups)
        .filter(|n| n.has_tag_name("dictionary"))
        .map(|n| {
            let id = n.text().unwrap_or("").trim();
            Dictionary {
                id: id.into(),
                name: n.attribute("name").unwrap_or(id).into(),
            }
        })
        .collect();
    for node in unique(root, "paths")?
        .into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.has_tag_name("path"))
    {
        let folder = Path::new(node.text().unwrap_or(""));
        if folder.is_absolute() {
            local_files(
                folder,
                node.attribute("recursive") == Some("1"),
                &mut entries,
            );
        }
    }
    for entry in entries {
        let id = entry.id.as_str();
        if id.len() != 32
            || !id.bytes().all(|c| c.is_ascii_hexdigit())
            || !seen.insert(id.to_owned())
            || config.inactive.iter().any(|x| x == id)
            || config.online_ids.iter().any(|x| x == id)
            || config.programs.iter().any(|p| p.id == id)
        {
            continue;
        }
        let path = hwcache::path(&settings.gd_index_dir, id);
        if !path.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            eprintln!("Skipping an unreadable headword cache: {}", path.display());
            continue;
        };
        let Ok(cache) = hwcache::HwCache::parse(&bytes) else {
            eprintln!("Skipping an unreadable headword cache: {}", path.display());
            continue;
        };
        // Sample throughout the sorted list. A single borrowed word in a large
        // non-Arabic dictionary should not opt it into a new group.
        let count = cache.count().min(256);
        let hits = (0..count)
            .filter(|row| {
                cache
                    .at(row * cache.count() / count)
                    .and_then(|w| std::str::from_utf8(w).ok())
                    .is_some_and(has_arabic)
            })
            .count();
        if hits > 0 && hits * 10 >= count {
            found.push(entry);
        }
    }
    if found.is_empty() {
        return Err("No active dictionaries with Arabic headwords found. Add dictionaries in GoldenDict, wait for the headword cache to finish, then quit it.".into());
    }
    Ok(found)
}

fn select(
    found: &[Dictionary],
    names: &[String],
    interactive: bool,
    defaults: Vec<usize>,
) -> Result<Vec<usize>, String> {
    for (i, d) in found.iter().enumerate() {
        println!(
            "  {}. [{}] {}",
            i + 1,
            if defaults.contains(&i) { "x" } else { " " },
            d.name
        );
    }
    let mut chosen = vec![];
    if !names.is_empty() {
        for name in names {
            let matches: Vec<_> = found
                .iter()
                .enumerate()
                .filter(|(_, d)| d.name == *name || d.id == *name)
                .collect();
            if matches.len() != 1 {
                return Err(format!("Unknown or ambiguous dictionary: {name}"));
            }
            chosen.push(matches[0].0);
        }
    } else if interactive {
        let answer = ask(
            "Choose numbers separated by spaces [Enter for checked]. Existing entries are kept:",
        )?;
        for part in answer.split_whitespace() {
            let n = part
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=found.len()).contains(n))
                .ok_or("Invalid dictionary number")?;
            chosen.push(n - 1);
        }
    }
    if chosen.is_empty() {
        chosen = defaults;
    }
    let mut seen = HashSet::new();
    chosen.retain(|i| seen.insert(*i));
    Ok(chosen)
}

// A slot is either one section of config, or one named child inside it.
#[derive(Clone, Copy)]
struct Slot<'a>(&'a str, &'a str, Option<&'a str>);

impl Slot<'_> {
    fn get<'a, 'd>(self, root: Node<'a, 'd>) -> Result<Option<Node<'a, 'd>>, String> {
        let Some(parent) = unique(root, self.0)? else {
            return Ok(None);
        };
        if self.1.is_empty() {
            return Ok(Some(parent));
        }
        let mut items = parent.children().filter(|n| {
            n.has_tag_name(self.1) && self.2.is_none_or(|name| n.attribute("name") == Some(name))
        });
        let one = items.next();
        if items.next().is_some() {
            return Err(format!("Ambiguous GoldenDict setting: {}", self.1));
        }
        Ok(one)
    }
    fn put(self, xml: &str, value: &str) -> Result<String, String> {
        let doc = parse(xml)?;
        let root = doc.root_element();
        if let Some(n) = self.get(root)? {
            let mut result = xml.to_owned();
            result.replace_range(n.range(), value);
            Ok(result)
        } else if value.is_empty() {
            Ok(xml.into())
        } else if self.1.is_empty() {
            append(xml, root, value)
        } else if let Some(parent) = unique(root, self.0)? {
            append(xml, parent, &format!("{value}\n "))
        } else {
            append(xml, root, &format!("<{0}>{value}</{0}>", self.0))
        }
    }
}

const PROGRAM: Slot = Slot("programs", "program", Some("gd-arabic"));
const HUNSPELL: Slot = Slot("hunspell", "", None);
const PUNCT: Slot = Slot("preferences", "ignorePunctuation", None);
const MARKS: Slot = Slot("preferences", "ignoreDiacritics", None);
const ANKI: Slot = Slot("preferences", "ankiConnectServer", None);

fn member(name: &str, id: &str) -> String {
    format!(
        r#"<dictionary name="{}">{}</dictionary>"#,
        escape(name),
        escape(id)
    )
}

fn edit(
    xml: &str,
    settings: &Settings,
    found: &[Dictionary],
    chosen: &[usize],
    binary: &Path,
    preferences: bool,
) -> Result<String, String> {
    let doc = parse(xml)?;
    let root = doc.root_element();
    let cfg = Config::of(root);
    let folder =
        std::path::absolute(settings.data_dir.join(links::FOLDER)).map_err(|e| e.to_string())?;
    if cfg.hunspell.dictionaries_path.is_empty() && !cfg.hunspell.enabled.is_empty() {
        return Err("Choose a folder for existing morphology dictionaries first.".into());
    }
    let mut path = folder
        .to_str()
        .ok_or("Invalid morphology path")?
        .to_string();
    if !cfg.hunspell.dictionaries_path.is_empty() {
        path = cfg.hunspell.dictionaries_path.clone();

        let existing = Path::new(&path);
        if existing != folder {
            for file in [links::AFF_FILE, links::DIC_FILE] {
                let link = existing.join(file);
                let target = folder.join(file);
                if fs::read_link(&link).ok().as_ref() != Some(&target)
                    && !(target.exists()
                        && fs::canonicalize(&link).ok() == fs::canonicalize(&target).ok())
                {
                    return Err(format!("Keeping your existing morphology folder. Link {} to {} as described in README step 5, then retry.",link.display(),target.display()));
                }
            }
        }
    }
    let table = Hunspell {
        dictionaries_path: path.clone(),
        ..Default::default()
    }
    .id(links::NAME);
    let old_table = cfg.hunspell.id(links::NAME);
    let mut hun = HUNSPELL
        .get(root)?
        .map(|n| xml[n.range()].to_string())
        .unwrap_or_else(|| "<hunspell/>".into());
    let hd = Document::parse(&hun).map_err(|_| "Invalid morphology settings")?;
    let h = hd.root_element();
    if let Some(attr) = h.attribute_node("dictionariesPath") {
        hun.replace_range(attr.range_value(), &escape(&path));
    } else {
        hun.insert_str(
            "<hunspell".len(),
            &format!(r#" dictionariesPath="{}""#, escape(&path)),
        );
    }
    if !cfg.hunspell.enabled.iter().any(|s| s == links::NAME) {
        let hd = Document::parse(&hun).map_err(|_| "Invalid morphology settings")?;
        hun = append(
            &hun,
            hd.root_element(),
            &format!("<enabled>{}</enabled>\n ", links::NAME),
        )?;
    }
    let mut result = HUNSPELL.put(xml, &hun)?;
    let existing = PROGRAM.get(root)?;
    let default_id = dictid::md5_hex(b"gd-arabic");
    let id = existing
        .and_then(|n| n.attribute("id"))
        .unwrap_or(&default_id);
    if id.is_empty()
        || cfg
            .programs
            .iter()
            .any(|p| p.id == id && p.name != "gd-arabic")
        || cfg.inactive.iter().any(|x| x == id || *x == table)
    {
        return Err("Conflicting or inactive gd-arabic entry in GoldenDict".into());
    }
    let command = doctor::command_line(binary);
    if cfg
        .groups
        .iter()
        .any(|g| g.name != settings.group && g.dictionaries.iter().any(|m| m.id == id))
        && !cfg
            .programs
            .iter()
            .any(|p| p.id == id && p.enabled && p.kind == 2 && p.command_line == command)
    {
        return Err(
            "Another group uses this program. Keeping its existing command unchanged.".into(),
        );
    }
    if let Some(n) = existing {
        let previous = n.attribute("commandLine").unwrap_or("");
        if !previous.contains("gd-arabic")
            || !previous.ends_with("--word %GDWORD% --sentence %GDSEARCH%")
        {
            return Err("Another program is named gd-arabic. Rename it before setup.".into());
        }
    }
    let icon = existing.and_then(|n| n.attribute("icon")).unwrap_or("");
    let program = format!(
        r#"<program name="gd-arabic" id="{}" commandLine="{}" enabled="1" type="2" icon="{}"/>"#,
        escape(id),
        escape(&command),
        escape(icon)
    );
    result = PROGRAM.put(&result, &program)?;
    let slot = Slot("groups", "group", Some(&settings.group));
    let mut entries = member("gd-arabic", id);

    let mut group = if let Some(node) = slot.get(root)? {
        let mut raw = xml[node.range()].to_string();
        for child in node
            .children()
            .rev()
            .filter(|c| c.has_tag_name("dictionary"))
        {
            let offset = node.range().start;
            let r = child.range();
            raw.replace_range(r.start - offset..r.end - offset, "");
        }
        for child in node.children().filter(|c| c.has_tag_name("dictionary")) {
            let key = child.text().unwrap_or("");
            if key != id && key != table && key != old_table {
                entries.push_str(&xml[child.range()]);
            }
        }
        raw
    } else {
        let number = (1u64..)
            .find(|n| !cfg.groups.iter().any(|g| g.id == n.to_string()))
            .unwrap();
        format!(
            r#"<group name="{}" id="{number}"><mutedDictionaries/></group>"#,
            escape(&settings.group)
        )
    };
    for &i in chosen {
        if !cfg
            .group(&settings.group)
            .is_some_and(|g| g.dictionaries.iter().any(|d| d.id == found[i].id))
        {
            entries.push_str(&member(&found[i].name, &found[i].id));
        }
    }
    entries.push_str(&member("Arabic (GDARABIC) Morphology", &table));
    let gd = Document::parse(&group).map_err(|_| "Invalid group settings")?;
    if let Some(muted) = unique(gd.root_element(), "mutedDictionaries")? {
        group.insert_str(muted.range().start, &entries);
    } else {
        group = append(&group, gd.root_element(), &entries)?;
    }
    result = slot.put(&result, &group)?;
    if preferences && !cfg.ignore_punctuation {
        result = PUNCT.put(&result, "<ignorePunctuation>1</ignorePunctuation>")?;
    }
    if preferences && cfg.ignore_diacritics {
        result = MARKS.put(&result, "<ignoreDiacritics>0</ignoreDiacritics>")?;
    }
    parse(&result)?;
    Ok(result)
}

// Store both versions privately. GoldenDict rewrites its XML on exit, so
// compare parsed values before reverting only the sections we changed.
#[derive(Serialize, Deserialize)]
struct Backup {
    group: String,
    before: String,
    after: String,
}

fn equivalent(a: Node, b: Node) -> bool {
    // GoldenDict replaces filename labels with the actual dictionary titles.
    if a.has_tag_name("dictionary")
        && b.has_tag_name("dictionary")
        && a.text() == b.text()
        && a.attributes()
            .chain(b.attributes())
            .all(|attr| attr.name() == "name")
    {
        return true;
    }
    if a.tag_name() != b.tag_name()
        || a.attributes().len() != b.attributes().len()
        || !a
            .attributes()
            .all(|v| b.attribute(v.name()) == Some(v.value()))
    {
        return false;
    }

    if !a.children().any(|c| c.is_element()) && !b.children().any(|c| c.is_element()) {
        return a.text() == b.text();
    }
    let mut right = b.children().filter(Node::is_element);
    a.children()
        .filter(Node::is_element)
        .all(|n| right.next().is_some_and(|m| equivalent(n, m)))
        && right.next().is_none()
}

impl Backup {
    fn restore(&self, current: &str) -> Result<String, String> {
        let before = parse(&self.before)?;
        let after = parse(&self.after)?;
        let now = parse(current)?;
        if current == self.after {
            return Ok(self.before.clone());
        }
        let mut result = current.to_owned();
        for slot in [
            PROGRAM,
            Slot("groups", "group", Some(&self.group)),
            HUNSPELL,
            PUNCT,
            MARKS,
            ANKI,
        ] {
            let old = slot.get(before.root_element())?;
            let applied = slot.get(after.root_element())?;
            let live = slot.get(now.root_element())?;
            let equal = |x: Option<Node>, y: Option<Node>| match (x, y) {
                (Some(a), Some(b)) => equivalent(a, b),
                (None, None) => true,
                _ => false,
            };
            if equal(old, applied) || equal(old, live) {
                continue;
            }
            if !equal(applied, live) {
                return Err(format!(
                    "GoldenDict's {} {} settings changed since setup. Refusing to overwrite them.",
                    slot.0, slot.1
                ));
            }
            result = slot.put(&result, old.map(|n| &self.before[n.range()]).unwrap_or(""))?;
        }
        parse(&result)?;
        Ok(result)
    }
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))
}

fn profile(settings: &Settings) -> Result<(PathBuf, String, PathBuf, Option<Backup>), String> {
    let path = settings.gd_config.canonicalize().map_err(|e| {
        format!(
            "Cannot find {}: {e}. Start GoldenDict once and add your dictionaries.",
            settings.gd_config.display()
        )
    })?;
    let xml = read(&path)?;
    let mut name = path.as_os_str().to_owned();
    name.push(".before-gd-arabic-setup.json");
    let state = PathBuf::from(name);
    let backup = if state.try_exists().map_err(|e| e.to_string())? {
        Some(
            serde_json::from_str(&read(&state)?)
                .map_err(|_| "Cannot read setup backup. It has been left untouched.")?,
        )
    } else {
        None
    };
    Ok((path, xml, state, backup))
}

// Prepare all replacements before committing. Keep the previous files until
// the last rename (the live GoldenDict config) succeeds.
struct Change {
    path: PathBuf,
    next: NamedTempFile,
    old: Option<NamedTempFile>,
}

impl Change {
    fn new(path: &Path, bytes: &[u8]) -> io::Result<Self> {
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut next = NamedTempFile::new_in(dir)?;
        next.write_all(bytes)?;
        next.as_file().sync_all()?;
        let old = if path.try_exists()? {
            let mut saved = NamedTempFile::new_in(dir)?;
            io::copy(&mut fs::File::open(path)?, &mut saved)?;
            Some(saved)
        } else {
            None
        };
        Ok(Self {
            path: path.into(),
            next,
            old,
        })
    }
}

fn commit(changes: Vec<Change>, path: &Path, original: &str) -> Result<(), String> {
    closed()?;
    if read(path)? != original {
        return Err("GoldenDict settings changed. Run setup again.".into());
    }
    let mut applied: Vec<(PathBuf, Option<NamedTempFile>)> = vec![];
    for change in changes {
        if let Err(e) = change.next.persist(&change.path) {
            let mut message = format!("Cannot update {}: {}", change.path.display(), e.error);
            for (file, old) in applied.into_iter().rev() {
                let result = match old {
                    Some(f) => f.persist(&file).map(|_| ()).map_err(|e| e.error),
                    None => fs::remove_file(&file),
                };
                if let Err(e) = result {
                    message.push_str(&format!(" Could not restore {}: {e}", file.display()));
                }
            }
            return Err(message);
        }
        applied.push((change.path, change.old));
    }
    Ok(())
}

pub(crate) fn uninstall(settings: &Settings, dry: bool) -> Result<(), String> {
    let (path, xml, state, backup) = profile(settings)?;
    let Some(backup) = backup else {
        println!("No setup backup found. Nothing changed.");
        return Ok(());
    };
    let restored = backup.restore(&xml)?;
    println!(
        "Restore GoldenDict settings from {}. Keep indexes, dictionaries and Anki cards.",
        state.display()
    );
    if !dry {
        commit(
            vec![Change::new(&path, restored.as_bytes()).map_err(|e| e.to_string())?],
            &path,
            &xml,
        )?;
        fs::remove_file(&state)
            .map_err(|e| format!("Settings restored but could not remove backup: {e}"))?;
    }
    Ok(())
}

pub(crate) fn run(
    settings: &Settings,
    dry: bool,
    yes: bool,
    names: &[String],
    mut with_anki: bool,
    mut preferences: bool,
) -> Result<(), String> {
    let (path, xml, state, backup) = profile(settings)?;
    if !dry {
        closed()?;
    }
    let doc = parse(&xml)?;
    let cfg = Config::of(doc.root_element());
    let morph = morph::Morph::open(&settings.data_dir.join(morph::FILE_NAME))?;
    let found = discover(doc.root_element(), &cfg, settings)?;
    println!(
        "GoldenDict: {}\nDictionaries with Arabic headwords:",
        path.display()
    );
    let group = cfg.group(&settings.group);
    let defaults = found
        .iter()
        .enumerate()
        .filter(|(_, d)| group.is_none_or(|g| g.dictionaries.iter().any(|m| m.id == d.id)))
        .map(|(i, _)| i)
        .collect();
    let interactive = !dry && !yes;
    if interactive && !io::stdin().is_terminal() {
        return Err("Use --dry-run to preview, then --yes to apply without prompting.".into());
    }
    let chosen = select(&found, names, interactive, defaults)?;
    if chosen.is_empty() {
        return Err("No Arabic dictionaries selected. Choose one with --dictionary NAME.".into());
    }
    let confirm =
        |prompt: &str| ask(prompt).map(|s| matches!(s.to_ascii_lowercase().as_str(), "y" | "yes"));
    if !cfg.ignore_punctuation || cfg.ignore_diacritics {
        if interactive && !preferences {
            preferences = confirm(
                "Change search for ALL languages to ignore punctuation and respect diacritics? [y/N]"
            )?;
        }
        if !preferences {
            println!("Keeping global search preferences. Root links may be limited. Use --search-preferences to change them.");
        }
    }
    if interactive
        && !with_anki
        && settings.anki.router_file.is_empty()
        && cfg.anki == Default::default()
    {
        with_anki =
            confirm("Set up Anki now? This changes GoldenDict's global Anki destination. [y/N]")?;
    }
    let binary = std::env::current_exe().map_err(|e| e.to_string())?;
    // Keep the Nix profile path stable across upgrades.
    let binary = std::env::args_os()
        .next()
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.canonicalize().ok().as_ref() == Some(&binary))
        .unwrap_or(binary);
    let mut updated = edit(&xml, settings, &found, &chosen, &binary, preferences)?;
    println!(
        "{} group '{}', keep existing members, add gd-arabic first and Arabic morphology last.",
        if group.is_some() { "Update" } else { "Create" },
        settings.group
    );
    for &i in &chosen {
        println!("  Include {}", found[i].name);
    }
    if preferences {
        println!("Global search for all languages: ignore punctuation and respect diacritics.");
    }
    println!(
        "Build headwords and links in {}. Anki: {}.",
        settings.data_dir.display(),
        if with_anki { "configure" } else { "unchanged" }
    );

    let before = match backup {
        Some(b) if b.group != settings.group => {
            return Err("Another group is managed by setup. Uninstall that setup first.".into())
        }
        Some(b) => b.restore(&xml)?,
        None => xml.clone(),
    };
    if with_anki {
        if !settings.anki.router_file.is_empty() {
            return Err(
                "Keeping your external Anki router. Use setup-anki --collection-only.".into(),
            );
        }
        anki::validate_settings(&updated, &settings.anki, None)?;
    }
    if dry {
        return Ok(());
    }
    if interactive && !confirm("Apply these changes? [y/N]")? {
        return Err("Cancelled.".into());
    }
    let io = |e: io::Error| e.to_string();
    let stage = tempfile::tempdir_in(path.parent().unwrap()).map_err(io)?;
    let config = stage.path().join("config");
    let mut private = NamedTempFile::new_in(stage.path()).map_err(io)?;
    private.write_all(updated.as_bytes()).map_err(io)?;
    drop(private.persist(&config).map_err(|e| io(e.error))?);
    let index = stage.path().join(headwords::FILE_NAME);
    let report = headwords::build(&config, &settings.gd_index_dir, &settings.group, &index)?;
    if report.words == 0 {
        return Err("No indexable Arabic words. Settings unchanged.".into());
    }
    let words = headwords::Headwords::open(&index)?;
    words.verify()?;
    links::build(
        &morph,
        &words,
        settings.include_root,
        &settings.lane_dictionary,
    )
    .write(&stage.path().join(links::FOLDER))?;
    let mut changes = vec![];
    for name in [
        PathBuf::from(headwords::FILE_NAME),
        Path::new(links::FOLDER).join(links::AFF_FILE),
        Path::new(links::FOLDER).join(links::DIC_FILE),
    ] {
        changes.push(
            Change::new(
                &settings.data_dir.join(&name),
                &fs::read(stage.path().join(name)).map_err(io)?,
            )
            .map_err(io)?,
        );
    }
    if with_anki {
        let mut tmp = settings.clone();
        tmp.gd_config = config.clone();
        anki::setup(&tmp, false, false, None)?;
        updated = read(&config)?;
    }
    if updated != xml {
        let backup = Backup {
            group: settings.group.clone(),
            before,
            after: updated.clone(),
        };
        changes.push(
            Change::new(
                &state,
                &serde_json::to_vec(&backup).map_err(|e| e.to_string())?,
            )
            .map_err(io)?,
        );
        changes.push(Change::new(&path, updated.as_bytes()).map_err(io)?);
    }
    commit(changes, &path, &xml)?;
    if updated != xml {
        println!("Private settings backup: {}", state.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{headword_list, home_with_goldendict, GD_CONFIG};
    use crate::settings::Options;

    fn settings(home: &Path) -> Settings {
        Settings::load(Options {
            config_file: Some(home.join("settings.toml")),
            gd_config: Some(home.join("config/goldendict/config")),
            gd_index_dir: Some(home.join("cache/goldendict/index")),
            data_dir: Some(home.join("data")),
            ..Default::default()
        })
        .unwrap()
    }

    fn connect(xml: &str, settings: &Settings, preferences: bool) -> Result<String, String> {
        let doc = parse(xml)?;
        let root = doc.root_element();
        let found = discover(root, &Config::of(root), settings)?;
        edit(
            xml,
            settings,
            &found,
            &[0],
            Path::new("/a b/gd-arabic"),
            preferences,
        )
    }

    #[test]
    fn multilingual_setup_is_additive_and_repeatable() {
        let home = home_with_goldendict();
        let settings = settings(home.path());
        let xml = GD_CONFIG
            .replace(
                "/usr/share/hunspell",
                settings.data_dir.join("hunspell").to_str().unwrap(),
            )
            .replace("<ignorePunctuation>1", "<ignorePunctuation>0")
            .replace("<ignoreDiacritics>0", "<ignoreDiacritics>1");
        let updated = connect(&xml, &settings, false).unwrap();
        assert_eq!(updated, connect(&updated, &settings, false).unwrap());
        let old = Config::of(parse(&xml).unwrap().root_element());
        let new = Config::of(parse(&updated).unwrap().root_element());
        assert_eq!(old.group("日本語"), new.group("日本語"));
        assert_eq!(old.anki, new.anki);
        assert_eq!(old.hunspell, new.hunspell);
        assert_eq!(old.ignore_diacritics, new.ignore_diacritics);
        assert!(!new.ignore_punctuation);
        assert!(updated.contains("SECRET-KEY"));
        assert_eq!(old.programs[1..], new.programs[1..]);
        let arabic = &new.group("Arabic").unwrap().dictionaries;
        assert_eq!(arabic[0].name, "gd-arabic");
        assert_eq!(arabic.last().unwrap().id, new.hunspell.id(links::NAME));
        assert!(arabic.iter().any(|d| d.name == "A wiki"));
        assert!(arabic.iter().any(|d| d.name == "B & Sons"));
        assert_eq!(
            arabic.iter().filter(|d| d.name == "Dictionary A").count(),
            1
        );
        assert!(connect(&xml, &settings, true)
            .unwrap()
            .contains("<ignorePunctuation>1"));
    }

    #[test]
    fn discover_select_and_undo_preserve_later_unrelated_changes() {
        let home = home_with_goldendict();
        let settings = settings(home.path());
        let xml = format!(
            r#"<config><dictionaryOrder>{}{}{}</dictionaryOrder><groups/><programs/><hunspell/><preferences><theme>dark</theme></preferences></config>"#,
            member("Arabic & English", &"a".repeat(32)),
            member("Another", &"b".repeat(32)),
            member("Japanese", &"d".repeat(32))
        );
        fs::write(
            hwcache::path(&settings.gd_index_dir, &"d".repeat(32)),
            headword_list(&["日本語"]),
        )
        .unwrap();
        let doc = parse(&xml).unwrap();
        let root = doc.root_element();
        let found = discover(root, &Config::of(root), &settings).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(
            select(&found, &["Another".into()], false, vec![]).unwrap(),
            [1]
        );
        assert!(select(&found, &["Japanese".into()], false, vec![]).is_err());
        let after = connect(&xml, &settings, false).unwrap();
        let cfg = Config::of(parse(&after).unwrap().root_element());
        let members = cfg.members("Arabic").unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].name, "Arabic & English");
        let b = Backup {
            before: xml.clone(),
            after: after.clone(),
            group: "Arabic".into(),
        };
        assert_eq!(b.restore(&after).unwrap(), xml);
        let undo = b.restore(&after.replace("dark", "light")).unwrap();
        assert!(undo.contains("<theme>light</theme>"));
        assert!(!undo.contains("gd-arabic"));
        assert!(b
            .restore(&after.replace("type=\"2\"", "type=\"1\""))
            .is_err());
    }

    #[test]
    fn never_redirect_another_languages_morphology_or_program() {
        let home = home_with_goldendict();
        let settings = settings(home.path());
        let path = home.path().join("shared");
        let xml = GD_CONFIG.replace("/usr/share/hunspell", path.to_str().unwrap());
        assert!(connect(&xml, &settings, false)
            .unwrap_err()
            .contains("existing morphology"));
        assert!(!path.exists());
        let xml = xml.replace(
            path.to_str().unwrap(),
            settings.data_dir.join("hunspell").to_str().unwrap(),
        );
        assert!(connect(
            &xml.replace("/bin/gd-arabic", "/bin/other"),
            &settings,
            false
        )
        .is_err());
    }
}
