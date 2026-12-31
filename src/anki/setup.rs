// SPDX-License-Identifier: GPL-3.0-or-later

//! Opt in through a distinctive set of GoldenDict field names. No service file,
//! separate configuration file or edits to an external router are needed.

use std::fs;
use std::io::{ErrorKind, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use roxmltree::{Document, Node};
use tempfile::NamedTempFile;

use super::{collection, http};
use crate::doctor::goldendict_start;
use crate::gd::config::AnkiConnect;
use crate::settings::{Anki, Settings};
use crate::text::html_escape;

const DEFAULT_PORT: u16 = 8767;
pub(super) const WORD: &str = "gd-arabic-word";
pub(super) const TEXT: &str = "gd-arabic-definition";
pub(super) const SENTENCE: &str = "gd-arabic-sentence";

fn ours(server: &AnkiConnect) -> bool {
    server.host == "127.0.0.1"
        && server.word == WORD
        && server.text == TEXT
        && server.sentence == SENTENCE
}

pub(crate) fn receiver_port(anki: &Anki, server: &AnkiConnect) -> Result<Option<u16>, String> {
    if !server.enabled || !ours(server) || !anki.router_file.is_empty() {
        return Ok(None);
    }
    if server.deck != anki.deck
        || server.model != anki.model
        || server.port == 0
        || server.port == anki.connect_port
        || anki.connect_port == 0
    {
        return Err("check the Anki ports, deck and note type with gd-arabic setup-anki".into());
    }
    Ok(Some(server.port))
}

fn unique<'a, 'd>(parent: Node<'a, 'd>, name: &str) -> Result<Option<Node<'a, 'd>>, String> {
    let mut nodes = parent.children().filter(|child| child.has_tag_name(name));
    let node = nodes.next();
    if nodes.next().is_some() {
        return Err(format!("duplicate <{name}> in GoldenDict settings"));
    }
    Ok(node)
}

fn append(xml: &str, parent: Node, child: &str) -> Result<String, String> {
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

/// Edit just the Anki preference. Other preferences can contain secrets and
/// should neither be serialized anew nor included in diagnostic messages.
fn edit(xml: &str, anki: &Anki, listen_port: Option<u16>) -> Result<(String, u16), String> {
    let doc = Document::parse(xml).map_err(|_| "GoldenDict settings are not valid XML")?;
    let root = doc.root_element();
    if !root.has_tag_name("config") {
        return Err("expected a GoldenDict <config> file".into());
    }
    let prefs = unique(root, "preferences")?;
    let node = prefs
        .map(|p| unique(p, "ankiConnectServer"))
        .transpose()?
        .flatten();
    let old = if let Some(node) = node {
        let fields = [
            "host", "port", "deck", "model", "word", "text", "sentence", "addAudio",
        ];
        // Refuse to discard unrecognised options from a newer GoldenDict.
        if node
            .attributes()
            .any(|attr| attr.name() != "enabled" || !matches!(attr.value(), "0" | "1"))
            || node
                .children()
                .filter(Node::is_element)
                .any(|n| !fields.contains(&n.tag_name().name()))
        {
            return Err(
                "unknown GoldenDict Anki settings. Use setup-anki --collection-only.".into(),
            );
        }
        for field in fields {
            unique(node, field)?;
        }
        if !node.children().any(|n| n.is_element()) && node.attribute("enabled") != Some("1") {
            AnkiConnect::default()
        } else {
            AnkiConnect::of(node)
        }
    } else {
        AnkiConnect::default()
    };
    if old != AnkiConnect::default() && !ours(&old) {
        return Err("GoldenDict already has custom Anki settings. Keep that route and use setup-anki --collection-only with anki-rewrite.".into());
    }
    let port = listen_port.unwrap_or(if ours(&old) { old.port } else { DEFAULT_PORT });
    if port == 0 || port == anki.connect_port {
        return Err("choose a nonzero --listen-port different from AnkiConnect's port".into());
    }
    if receiver_port(anki, &old) == Ok(Some(port)) {
        return Ok((xml.into(), port));
    }
    let block = format!(
        "<ankiConnectServer enabled=\"1\"><host>127.0.0.1</host><port>{port}</port>\
         <deck>{}</deck><model>{}</model><word>{WORD}</word><text>{TEXT}</text>\
         <sentence>{SENTENCE}</sentence><addAudio>{}</addAudio></ankiConnectServer>",
        html_escape(&anki.deck),
        html_escape(&anki.model),
        u8::from(old.add_audio)
    );
    let updated = if let Some(node) = node {
        let mut updated = xml.to_owned();
        updated.replace_range(node.range(), &block);
        updated
    } else if let Some(prefs) = prefs {
        append(xml, prefs, &block)?
    } else {
        append(xml, root, &format!("<preferences>{block}</preferences>"))?
    };
    Document::parse(&updated).map_err(|_| "cannot encode the new GoldenDict settings")?;
    Ok((updated, port))
}

fn save(path: &Path, original: &str, updated: &str) -> Result<PathBuf, String> {
    let io_error = |e: std::io::Error| format!("cannot save {}: {e}", path.display());
    let temp = |contents: &str| -> std::io::Result<NamedTempFile> {
        let mut file = NamedTempFile::new_in(path.parent().unwrap())?;
        file.write_all(contents.as_bytes())?;
        file.as_file().sync_all()?;
        Ok(file)
    };
    let replacement = temp(updated).map_err(io_error)?;
    let mut backup = temp(original).map_err(io_error)?;
    let mut name = path.as_os_str().to_os_string();
    name.push(".before-gd-arabic-anki");
    let base = name;
    if goldendict_start(Path::new("/proc")).is_some()
        || fs::read_to_string(path).map_err(io_error)? != original
    {
        return Err(
            "GoldenDict started or its settings changed. Quit it fully and run setup-anki again."
                .into(),
        );
    }
    // A change of port or deck gets a separate backup. Preserve the first one.
    let mut name = PathBuf::from(&base);
    let mut number = 1;
    loop {
        match backup.persist_noclobber(&name) {
            Ok(_) => break,
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                backup = e.file;
                let mut next = base.clone();
                next.push(format!(".{number}"));
                name = next.into();
                number += 1;
            }
            Err(e) => {
                return Err(format!(
                    "cannot make backup {}: {}",
                    name.display(),
                    e.error
                ))
            }
        }
    }
    replacement.persist(path).map_err(|e| io_error(e.error))?;
    Ok(name)
}

pub(crate) fn setup(
    settings: &Settings,
    dry_run: bool,
    collection_only: bool,
    listen_port: Option<u16>,
) -> Result<String, String> {
    let anki = &settings.anki;
    if collection_only {
        return collection::prepare(anki, dry_run);
    }
    if !anki.router_file.is_empty() {
        return Err(
            "an external router is configured. Use setup-anki --collection-only to keep it.".into(),
        );
    }
    let path = settings.gd_config.canonicalize().map_err(|e| {
        format!(
            "cannot find {}: {e}. Run GoldenDict once first.",
            settings.gd_config.display()
        )
    })?;
    let original =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let (updated, port) = edit(&original, anki, listen_port)?;
    let changed = original != updated;
    if changed && !dry_run && goldendict_start(Path::new("/proc")).is_some() {
        return Err(
            "quit GoldenDict fully before setup-anki. It writes its settings on exit.".into(),
        );
    }
    let address = http::address(port);
    let _reservation = TcpListener::bind(address).map_err(|error| {
        format!(
            "cannot listen on {address}: {error}. Quit GoldenDict or choose another --listen-port."
        )
    })?;
    let mut report = collection::prepare(anki, dry_run)?;
    if !changed {
        report.push_str(&format!("GoldenDict already uses gd-arabic at {address}\n"));
    } else if dry_run {
        report.push_str(&format!(
            "would connect GoldenDict to gd-arabic at {address}\n"
        ));
    } else {
        let backup = save(&path, &original, &updated)?;
        report.push_str(&format!("backed up GoldenDict settings to {}\nGoldenDict will use gd-arabic at {address} on the next Arabic lookup.\n",backup.display()));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::GD_CONFIG;

    fn mapping(xml: &str) -> AnkiConnect {
        let doc = Document::parse(xml).unwrap();
        AnkiConnect::of(
            doc.descendants()
                .find(|n| n.has_tag_name("ankiConnectServer"))
                .unwrap(),
        )
    }

    #[test]
    fn edits_only_the_anki_preference_and_encodes_names() {
        let anki = Anki {
            deck: "My & your <cards>".into(),
            ..Anki::default()
        };
        for xml in [
            "<config/>",
            "<config version=\"2\"><preferences /></config>",
            "<config><preferences><ankiConnectServer enabled=\"0\"/></preferences></config>",
            "<config><preferences><other id='42'>SECRET</other></preferences></config>",
        ] {
            let (updated, port) = edit(xml, &anki, None).unwrap();
            assert_eq!(port, DEFAULT_PORT);
            assert_eq!(mapping(&updated).deck, anki.deck);
            assert_eq!(receiver_port(&anki, &mapping(&updated)), Ok(Some(port)));
            if xml.contains("SECRET") {
                assert!(updated.contains("<other id='42'>SECRET</other>"));
            }
            assert_eq!(edit(&updated, &anki, None).unwrap().0, updated);
        }
    }

    #[test]
    fn custom_routes_duplicates_and_malformed_settings_are_left_alone() {
        for xml in [
            GD_CONFIG,
            "<config><preferences/><preferences/></config>",
            "<config><preferences><ankiConnectServer/><ankiConnectServer/></preferences></config>",
            "<config><preferences><ankiConnectServer><host>SECRET</host></ankiConnectServer></preferences></config>",
            "<config><preferences><ankiConnectServer enabled=\"0\"><apiKey>SECRET</apiKey></ankiConnectServer></preferences></config>",
            "<config><preferences><ankiConnectServer enabled=\"1\"/></preferences></config>",
            "<config><SECRET>",
            "<other/>",
        ] {
            let message = edit(xml, &Anki::default(), None).unwrap_err();
            assert!(!message.contains("SECRET"));
        }
    }

    #[test]
    fn the_receiver_is_opt_in_and_cannot_point_to_itself() {
        let mut anki = Anki::default();
        assert_eq!(receiver_port(&anki, &mapping(GD_CONFIG)), Ok(None));
        assert!(edit("<config/>", &anki, Some(0)).is_err());
        assert!(edit("<config/>", &anki, Some(anki.connect_port)).is_err());
        let (xml, _) = edit("<config/>", &anki, Some(19998)).unwrap();
        assert_eq!(edit(&xml, &anki, None).unwrap(), (xml.clone(), 19998));
        let mut endpoint = mapping(&xml);
        assert_eq!(receiver_port(&anki, &endpoint), Ok(Some(19998)));
        endpoint.enabled = false;
        assert_eq!(receiver_port(&anki, &endpoint), Ok(None));
        endpoint.enabled = true;
        anki.router_file = "router.py".into();
        assert_eq!(receiver_port(&anki, &endpoint), Ok(None));
        anki.router_file.clear();
        anki.connect_port = 19998;
        assert!(receiver_port(&anki, &endpoint).is_err());
        endpoint.host = "example.com".into();
        assert_eq!(receiver_port(&anki, &endpoint), Ok(None));
    }

    #[test]
    fn port_conflict_is_checked_before_changing_anything() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config");
        fs::write(&path, "<config/>").unwrap();
        let listener = TcpListener::bind(http::address(0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut settings = Settings::load(crate::settings::Options {
            config_file: Some(folder.path().join("empty.toml")),
            gd_config: Some(path.clone()),
            ..Default::default()
        })
        .unwrap();
        let message = setup(&settings, true, false, Some(port)).unwrap_err();
        assert!(message.contains("cannot listen"), "{message}");
        settings.anki.router_file = "router.py".into();
        assert!(setup(&settings, false, false, None)
            .unwrap_err()
            .contains("external router"));
        assert_eq!(fs::read_to_string(path).unwrap(), "<config/>");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
