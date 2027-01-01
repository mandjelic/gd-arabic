// SPDX-License-Identifier: GPL-3.0-or-later

//! The installed binary carries its own templates. Check the open profile, including
//! on export after a profile switch. Never rewrite a user's existing note type.

use serde_json::{json, Value};

use super::http;
use crate::settings::Anki;

const FIELDS: [&str; 9] = [
    "Word",
    "Sentence",
    "Gloss",
    "Definition",
    "Root",
    "Info",
    "Audio",
    "SentenceAudio",
    "Thumbnail",
];
// The original seven fields are the only ones GoldenDict writes.
const EXPORT_FIELDS: usize = 7;
const FRONT: &str = include_str!("../../assets/anki/arabic-sentence.front.html");
const BACK: &str = include_str!("../../assets/anki/arabic-sentence.back.html");
const CSS: &str = include_str!("../../assets/anki/arabic-sentence.css");

fn model(name: &str) -> Value {
    json!({
        "modelName": name,
        "inOrderFields": FIELDS,
        "cardTemplates": [{"Name": "Sentence", "Front": FRONT, "Back": BACK}],
        "css": CSS
    })
}

fn exists(names: Value, name: &str) -> Result<bool, String> {
    let names: Vec<String> =
        serde_json::from_value(names).map_err(|_| "expected a list of names from AnkiConnect")?;
    if names.iter().any(|n| n == name) {
        return Ok(true);
    }
    if names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(format!("Anki already has a name that differs from \"{name}\" only in case. Check the name in config.toml."));
    }
    Ok(false)
}

/// Check the question in both export modes. A Word inside {{#Sentence}}
/// disappears on a standalone lookup. Optional fields may also be empty.
fn shows_on_front(front: &str, field: &str) -> bool {
    let mut sections = Vec::new();
    let mut shown = false;
    for part in front.split("{{").skip(1) {
        let Some((tag, _)) = part.split_once("}}") else {
            return false;
        };
        let tag = tag.trim();
        if let Some(name) = tag.strip_prefix(['#', '^']) {
            let active = match name {
                "Word" => tag.starts_with('#'),
                "Sentence" => tag.starts_with('#') == (field == "Sentence"),
                _ => false, // Neither branch is guaranteed for an optional field.
            };
            sections.push((name, active));
        } else if let Some(name) = tag.strip_prefix('/') {
            if sections.pop().map(|(open, _)| open) != Some(name) {
                return false;
            }
        } else if tag.strip_prefix("text:").unwrap_or(tag) == field
            && sections.iter().all(|(_, active)| *active)
        {
            shown = true;
        }
    }
    shown && sections.is_empty()
}

fn check_model(
    anki: &Anki,
    ask: &mut impl FnMut(&str, Value) -> Result<Value, String>,
) -> Result<(), String> {
    let params = json!({"modelName":anki.model});
    let fields = ask("modelFieldNames", params.clone())?;
    if fields != json!(FIELDS) && fields != json!(&FIELDS[..EXPORT_FIELDS]) {
        return Err(format!("the existing \"{}\" note type has incompatible fields. Expected {}. Choose another model name in config.toml.", anki.model, FIELDS.join(", ")));
    }
    let templates = ask("modelTemplates", params)?;
    let compatible = templates.as_object().is_some_and(|cards| {
        cards.values().any(|card| {
            let front = card["Front"].as_str().unwrap_or_default();
            let back = card["Back"].as_str().unwrap_or_default();
            shows_on_front(front, "Sentence")
                && shows_on_front(front, "Word")
                && ["{{Word}}", "{{Root}}", "{{Definition}}"]
                    .iter()
                    .all(|field| back.contains(field))
        })
    });
    if !compatible {
        return Err(format!("the existing \"{}\" template needs Sentence on the front, Word on the front when Sentence is empty, and Word, Root and Definition on the back. Choose another model name in config.toml.", anki.model));
    }
    Ok(())
}

pub(super) fn prepare(anki: &Anki, dry_run: bool) -> Result<String, String> {
    prepare_with(anki, dry_run, |action, params| {
        http::ask(anki.connect_port, action, params)
    })
}

pub(super) fn prepare_with(
    anki: &Anki,
    dry_run: bool,
    mut ask: impl FnMut(&str, Value) -> Result<Value, String>,
) -> Result<String, String> {
    if anki.connect_port == 0
        || [&anki.model, &anki.deck].iter().any(|name| {
            name.trim().is_empty()
                || name.trim() != name.as_str()
                || name.contains(char::is_control)
        })
    {
        return Err("check the Anki port, deck and model names in config.toml".into());
    }
    if [
        &anki.word,
        &anki.sentence,
        &anki.gloss,
        &anki.definition,
        &anki.root,
        &anki.info,
        &anki.audio,
    ]
    .map(String::as_str)
        != FIELDS[..EXPORT_FIELDS]
    {
        return Err("setup-anki needs the standard seven field names. Use anki-rewrite with a router for custom fields.".into());
    }
    if !matches!(ask("version", json!({}))?.as_u64(), Some(6..)) {
        return Err("gd-arabic needs AnkiConnect API version 6 or later".into());
    }
    let has_model = exists(ask("modelNames", json!({}))?, &anki.model)?;
    let has_deck = exists(ask("deckNames", json!({}))?, &anki.deck)?;
    if !has_model && !dry_run {
        ask("createModel", model(&anki.model))?;
    }
    if has_model || !dry_run {
        check_model(anki, &mut ask)?;
    }
    if !has_deck && !dry_run {
        ask("createDeck", json!({"deck":anki.deck}))?;
        if !exists(ask("deckNames", json!({}))?, &anki.deck)? {
            return Err(format!("Anki did not create the deck \"{}\"", anki.deck));
        }
    }
    let status = |exists| {
        if exists {
            "ready"
        } else if dry_run {
            "would create"
        } else {
            "created"
        }
    };
    Ok(format!(
        "{} note type \"{}\"\n{} deck \"{}\"\n",
        status(has_model),
        anki.model,
        status(has_deck),
        anki.deck
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_only_missing_items_in_the_open_profile() {
        let anki = Anki::default();
        let (mut has_deck, mut has_model) = (false, false);
        let mut changes = Vec::new();
        let mut connect = |action: &str, params: Value| {
            Ok(match action {
                "version" => json!(6),
                "modelNames" if has_model => json!(["Basic", anki.model]),
                "modelNames" => json!(["Basic"]),
                "deckNames" if has_deck => json!(["Default", anki.deck]),
                "deckNames" => json!(["Default"]),
                "modelFieldNames" if has_model => json!(FIELDS),
                "modelTemplates" if has_model => json!({"Sentence":{"Front":FRONT,"Back":BACK}}),
                "createModel" => {
                    assert!(!has_model);
                    assert_eq!(params["modelName"], anki.model);
                    assert_eq!(params["inOrderFields"], json!(FIELDS));
                    assert!(params["css"]
                        .as_str()
                        .unwrap()
                        .contains("Noto Naskh Arabic"));
                    assert_eq!(params["cardTemplates"][0]["Front"], FRONT);
                    assert_eq!(params["cardTemplates"][0]["Back"], BACK);
                    has_model = true;
                    changes.push("model");
                    json!({})
                }
                "createDeck" => {
                    assert!(!has_deck && has_model);
                    assert_eq!(params["deck"], anki.deck);
                    has_deck = true;
                    changes.push("deck");
                    json!(42)
                }
                other => panic!("unexpected AnkiConnect action {other}"),
            })
        };
        for (preview, expected) in [(true, "would create"), (false, "created"), (false, "ready")] {
            let report = prepare_with(&anki, preview, &mut connect).unwrap();
            assert_eq!(report.matches(expected).count(), 2);
        }
        assert_eq!(changes, ["model", "deck"]);
    }

    #[test]
    fn the_same_template_must_work_with_and_without_a_sentence() {
        for (front, valid) in [
            (FRONT, true),
            ("{{Sentence}} {{Word}}", true),
            (
                "{{Sentence}}{{#Word}}{{^Sentence}}{{text:Word}}{{/Sentence}}{{/Word}}",
                true,
            ),
            ("{{Sentence}}", false),
            ("{{#Sentence}}{{Sentence}} {{Word}}{{/Sentence}}", false),
            ("{{Sentence}}{{#Audio}}{{Word}}{{/Audio}}", false),
            ("{{^Sentence}}{{Sentence}}{{Word}}{{/Sentence}}", false),
        ] {
            let result = check_model(&Anki::default(), &mut |action, _| {
                Ok(match action {
                    "modelFieldNames" => json!(FIELDS),
                    "modelTemplates" => json!({"Card": {"Front":front,"Back":BACK}}),
                    other => panic!("unexpected action {other}"),
                })
            });
            assert_eq!(result.is_ok(), valid, "{front}: {result:?}");
        }
    }

    #[test]
    fn legacy_notes_work_without_a_media_migration() {
        check_model(&Anki::default(), &mut |action, _| {
            Ok(match action {
                "modelFieldNames" => json!(&FIELDS[..EXPORT_FIELDS]),
                "modelTemplates" => {
                    json!({"Sentence":{"Front":FRONT,"Back":"{{Word}}{{Root}}{{Definition}}"}})
                }
                other => panic!("unexpected action {other}"),
            })
        })
        .unwrap();
    }

    #[test]
    fn an_incompatible_type_or_a_failed_read_never_triggers_writes() {
        for problem in ["version", "modelNames", "modelFieldNames", "modelTemplates"] {
            let result = prepare_with(&Anki::default(), false, |action, _| {
                if action == problem {
                    return match action {
                        "version" => Ok(json!(5)),
                        "modelNames" => Err("connection closed".into()),
                        "modelFieldNames" => Ok(json!(["Front", "Back"])),
                        _ => Ok(json!({"Card 1":{"Front":"{{Word}}", "Back":"{{Definition}}"}})),
                    };
                }
                Ok(match action {
                    "version" => json!(6),
                    "modelNames" => json!(["Arabic Sentence"]),
                    "deckNames" => json!(["Default"]),
                    "modelFieldNames" => json!(FIELDS),
                    unexpected => panic!("unexpected {unexpected}"),
                })
            });
            assert!(result.is_err(), "{problem}");
        }
    }
}
