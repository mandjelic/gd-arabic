// SPDX-License-Identifier: GPL-3.0-or-later

//! The files of the Anki note type fit together, and they fit the default settings.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use gd_arabic::settings::Anki;

fn asset(name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/anki");
    fs::read_to_string(folder.join(name)).unwrap()
}

/// Everything that stands between `start` and `end`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Vec<&'a str> {
    let rest = text.split(start).skip(1);
    rest.map(|rest| rest.split_once(end).unwrap().0).collect()
}

/// The default names of the fields, in the order of the note type.
fn fields() -> [String; 9] {
    let anki = Anki::default();
    [
        anki.word,
        anki.sentence,
        anki.gloss,
        anki.definition,
        anki.root,
        anki.info,
        anki.audio,
        "SentenceAudio".into(),
        "Thumbnail".into(),
    ]
}

#[test]
fn arabic_text_uses_noto_naskh_on_both_sides_and_inside_definitions() {
    let css = asset("arabic-sentence.css");
    assert!(css.contains(r#".ar { font-family: "Noto Naskh Arabic","#));
    assert!(css.contains(r#"src: local("Noto Naskh Arabic"),"#));
    assert!(css.contains(
        r#".card {
  font-family: "GDA Arabic","#
    ));
}

#[test]
fn the_back_shows_every_field() {
    let back = asset("arabic-sentence.back.html");
    for field in fields() {
        assert!(back.contains(&format!("{{{{{field}}}}}")), "{field}");
    }
}

/// `{{#Word}}` and `{{^Word}}` begin a part that is shown only when the field has a text, or only when it
/// is empty. `{{/Word}}` ends it.
#[test]
fn the_front_gives_nothing_away() {
    let front = asset("arabic-sentence.front.html");
    let names = between(&front, "{{", "}}").into_iter();
    let names: BTreeSet<&str> = names
        .map(|name| name.trim_start_matches(['#', '^', '/']))
        .collect();
    let anki = Anki::default();
    assert_eq!(names, BTreeSet::from([&*anki.sentence, &*anki.word]));
}

#[test]
fn every_class_of_the_templates_has_a_style() {
    let css = asset("arabic-sentence.css");
    let selectors = css.split('}').filter_map(|rule| rule.split_once('{'));
    let selectors: Vec<&str> = selectors
        .flat_map(|(selector, _)| selector.split([' ', ',', '\n']))
        .collect();
    let mut classes = BTreeSet::new();
    let templates = ["arabic-sentence.front.html", "arabic-sentence.back.html"].map(asset);
    for template in &templates {
        for class in between(template, "class=\"", "\"") {
            classes.extend(class.split(' '));
        }
    }
    assert!(classes.len() > 1, "{classes:?}");
    for class in classes {
        assert!(selectors.contains(&&*format!(".{class}")), "{class}");
    }
}

/// The card has to work on a phone and without a network. Bold letters smear their vowel marks, and
/// `inline-block` can break the joining of letters.
#[test]
fn what_the_card_must_not_have() {
    let parts = [
        "arabic-sentence.front.html",
        "arabic-sentence.back.html",
        "arabic-sentence.css",
    ];
    let card = parts.map(asset).concat();
    for text in ["<script", "url(", "@import", "http", "bold", "inline-block"] {
        assert!(!card.contains(text), "{text}");
    }
}

#[test]
fn the_script_makes_the_note_type_of_the_default_settings() {
    let script = asset("create-notetype.py");
    let fields = fields().map(|field| format!("\"{field}\"")).join(", ");
    assert!(script.contains(&format!("\nFIELDS = [{fields}]\n")));
    let name = Anki::default().model;
    let option = format!("\"--name\", default=\"{name}\"");
    assert!(script.contains(&option), "{option}");
}

#[test]
fn mpvacious_uses_the_standard_note_fields() {
    let profile = include_str!("../assets/mpvacious/gd-arabic.conf");
    let settings: std::collections::BTreeMap<_, _> = profile
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .collect();
    let anki = Anki::default();
    assert_eq!(settings["deck_name"], anki.deck);
    assert_eq!(settings["model_name"], anki.model);
    assert_eq!(settings["sentence_field"], anki.sentence);
    assert_eq!(settings["audio_field"], "SentenceAudio");
    assert_eq!(settings["image_field"], "Thumbnail");
    for field in ["secondary_field", "miscinfo_field"] {
        assert_eq!(settings[field], "");
    }
    assert_eq!(settings["autoclip_method"], "goldendict");
    assert_eq!(settings["nuke_spaces"], "no");
    assert_eq!(settings["enable_new_note_timer"], "no");
    assert_eq!(settings["append_media"], "yes");
}
