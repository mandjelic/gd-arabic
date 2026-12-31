// SPDX-License-Identifier: GPL-3.0-or-later

//! The Arabic Anki card. GoldenDict asks AnkiConnect to add a note with the looked-up word, the text of the
//! search bar and the text of an article (GoldenDict-ng 26.11.3, src/ankiconnector.cc). Here this request
//! becomes the one for the Arabic note type.
//!
//! After a click the looked-up word is a dictionary form, and the sentence has another form of it. So the
//! sentence is not searched for the word. `describe` says which word it is, as it does for the page, and
//! the card adds the word class and short meaning from that reading.

mod collection;
mod http;
mod receiver;
mod setup;

pub(crate) use receiver::{failure_file, serve, start};
pub(crate) use setup::{edit as edit_settings, prepare, receiver_port, setup};

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::gd::config::Config;
use crate::headwords::{self, Headwords};
use crate::morph::{self, Morph};
use crate::render;
use crate::select::{describe, text_to_show, Sentence, Subject, MAX_WORDS};
use crate::settings::{Anki, Options, Settings};
use crate::text::{self, html_escape};

const NO_WORD_CHOSEN: &str =
    "no word chosen: click a word of the sentence first, then send the card";
const NOTHING_KNOWN: &str =
    "nothing is known about this word: send a dictionary entry or a selection";

/// Characters that nobody sees: the one that `render::MARKER` is made of, and the one that stands for an
/// object in a text. The second one is in front of the text after "Select all".
const UNSEEN: [char; 2] = ['\u{2063}', '\u{FFFC}'];

/// Has no glyph. A line that begins with it runs from left to right.
const LEFT_TO_RIGHT_MARK: char = '\u{200E}';

/// An English line has at least one Latin letter for this many Arabic ones. A line with fewer is an Arabic
/// one in which a Latin word stands, such as `(DNA)`.
const ARABIC_FOR_ONE_LATIN: usize = 10;

/// The fields of the note that GoldenDict wants to add.
struct Sent<'a> {
    /// The looked-up word.
    word: &'a str,
    /// The text of the search bar.
    sentence: &'a str,
    /// The text of an article or a selection. Each of its line breaks is a `<br>`, but nothing else in it
    /// is HTML. It is empty when nothing on the page was clicked or selected.
    text: &'a str,
}

/// Makes the request for the Arabic card out of the one that GoldenDict has sent.
///
/// `None` means that the request is not about an Arabic word. The caller then goes on as if this program
/// did not exist, and a mistake in the settings or a missing index must not change that. An error says why
/// an Arabic word gets no card.
pub fn rewrite(request: &[u8], options: Options) -> Result<Option<String>, String> {
    let Ok(mut request) = serde_json::from_slice::<Value>(request) else {
        return Ok(None);
    };
    let Some(fields) = fields_of_new_note(&request) else {
        return Ok(None);
    };
    let loaded = Settings::load(options).and_then(|settings| {
        let names = Config::read(&settings.gd_config)?.anki;
        Ok((settings, names))
    });
    let (settings, names) = match loaded {
        Ok(loaded) => loaded,
        // Now nothing says which of the fields has the word.
        Err(message) if fields.values().any(|text| text::has_arabic(text)) => return Err(message),
        Err(_) => return Ok(None),
    };
    let field = |name: &str| fields.get(name).map_or("", String::as_str);
    let sent = Sent {
        word: field(&names.word).trim(),
        // GoldenDict sends no sentence when its settings have no name for the field.
        sentence: match names.sentence.as_str() {
            "" => "",
            name => field(name),
        },
        text: field(&names.text),
    };
    if !text::has_arabic(sent.word) {
        return Ok(None);
    }
    validate_fields(&settings.anki)?;
    let fields = card(&settings, &sent)?;
    fill_in(&mut request["params"]["note"], fields, &settings.anki);
    Ok(Some(request.to_string()))
}

/// Only validate the router's destinations once we know this is an Arabic request.
fn validate_fields(anki: &Anki) -> Result<(), String> {
    if anki.word.trim().is_empty() {
        return Err("[anki] word must name a field in config.toml".into());
    }
    let mut seen = HashMap::new();
    for (key, name) in [
        ("word", &anki.word),
        ("sentence", &anki.sentence),
        ("gloss", &anki.gloss),
        ("definition", &anki.definition),
        ("root", &anki.root),
        ("info", &anki.info),
        ("audio", &anki.audio),
    ] {
        if name.is_empty() {
            continue;
        }
        if name.trim() != name {
            return Err(format!(
                "[anki] remove surrounding whitespace from {key} in config.toml"
            ));
        }
        if let Some(previous) = seen.insert(name, key) {
            return Err(format!("[anki] {previous} and {key} both use field \"{name}\". Choose distinct names in config.toml."));
        }
    }
    Ok(())
}

/// The fields of the note that is to be added, `None` when the request is another one.
fn fields_of_new_note(request: &Value) -> Option<HashMap<String, String>> {
    if request["action"] != "addNote" {
        return None;
    }
    HashMap::deserialize(&request["params"]["note"]["fields"]).ok()
}

/// The fields of the Arabic card, with the names that they have in the note type.
fn card(settings: &Settings, sent: &Sent) -> Result<Map<String, Value>, String> {
    let morph = Morph::open(&settings.data_dir.join(morph::FILE_NAME))?;
    let headwords = Headwords::open(&settings.data_dir.join(headwords::FILE_NAME))?;
    // This is the sentence of the page.
    let search_bar = without_marks(sent.sentence);
    let shown = text_to_show(&search_bar, sent.word);
    let sentence = Sentence::new(&morph, &headwords, shown, MAX_WORDS);
    let subject = describe(&sentence, sent.word);

    // What the page of this program says is on the card anyway, so it is no definition.
    // A selected passage is sent on its own. The automatic whole-article export includes
    // the summary marker even with Other meanings expanded. Stop before the summary and its entries.
    let main = sent
        .text
        .split_once("\u{2063}\u{2062}\u{2063}Other meanings")
        .map_or(sent.text, |(main, _)| main);
    let text = main.replace(UNSEEN, "");
    let text = trimmed(&text);
    let is_definition = !text.is_empty()
        && !sent.text.starts_with(render::MARKER)
        && !is_in_block(text, render::block_text(&sentence, sent.word));

    let only_word = text::only_word(sent.word);
    let (word, gloss, root, info) = match subject.described() {
        Some((word, at)) => {
            let reading = &word.analyzed.readings[at];
            let mut info = reading.label.clone();
            // The parts explain the word in the search bar, not one that was clicked in an article.
            let is_in_search_bar = !subject.selected.is_empty() && shown == search_bar;
            if is_in_search_bar && reading.parts > 1 {
                info.push_str(&format!(" · {}", reading.seg));
            }
            let root = word.root_spellings(at).join(" / ");
            (&*reading.lemma, &*reading.gloss, root, info)
        }
        None if is_definition => {
            let word = only_word.unwrap_or(sent.word);
            (word, "", String::new(), String::new())
        }
        None if only_word.is_some() => return Err(NOTHING_KNOWN.to_string()),
        // The looked-up text has several words. It is the sentence itself, or a phrase out of an article
        // that was sent without its entry.
        None => return Err(NO_WORD_CHOSEN.to_string()),
    };

    let anki = &settings.anki;
    let gloss = html_escape(gloss);
    let definition = if is_definition {
        with_directions(text)
    } else if anki.gloss.is_empty() {
        gloss.clone()
    } else {
        String::new()
    };
    let fields = [
        (&anki.word, html_escape(word)),
        (&anki.sentence, marked_sentence(&sentence, &subject)),
        (&anki.gloss, gloss),
        (&anki.definition, definition),
        (&anki.root, html_escape(&root)),
        (&anki.info, html_escape(&info)),
    ];
    let fields = fields.into_iter().filter(|(name, _)| !name.is_empty());
    let fields = fields.map(|(name, text)| (name.clone(), Value::String(text)));
    Ok(fields.collect())
}

/// The text of the search bar without what GoldenDict has put into it: `<b>` around the looked-up word,
/// wherever it has found it, and backslashes.
fn without_marks(sentence: &str) -> String {
    let plain = sentence.replace("<b>", "").replace("</b>", "");
    let plain = text::unescape_search_bar(&plain);
    let words: Vec<&str> = plain.split_whitespace().collect();
    words.join(" ")
}

/// The text without the line breaks and the white space at both ends.
fn trimmed(text: &str) -> &str {
    let mut text = text.trim();
    while let Some(rest) = text
        .strip_prefix("<br>")
        .or_else(|| text.strip_suffix("<br>"))
    {
        text = rest.trim();
    }
    text
}

/// The text with a left-to-right mark in front of each English line that begins with an Arabic word.
///
/// GoldenDict sends the text of an entry without the direction that it has on the page. On the card every
/// line takes the direction of its first letter, and in Lane's and Salmoné's lexicon this is a letter of
/// the Arabic headword. Without the mark the English words behind it would run from right to left.
fn with_directions(text: &str) -> String {
    let mut marked = String::with_capacity(text.len());
    for (i, line) in text.split("<br>").enumerate() {
        if i > 0 {
            marked.push_str("<br>");
        }
        if is_english_behind_arabic(line) {
            marked.push(LEFT_TO_RIGHT_MARK);
        }
        // Only the line breaks are HTML. The dictionary text itself is plain text.
        marked.push_str(&html_escape(line));
    }
    marked
}

fn is_english_behind_arabic(line: &str) -> bool {
    if line.trim_start().starts_with(LEFT_TO_RIGHT_MARK) {
        return false;
    }
    let is_letter = |c: &char| c.is_ascii_alphabetic() || text::is_arabic_letter(*c);
    let mut letters = line.chars().filter(is_letter);
    if !letters.next().is_some_and(text::is_arabic_letter) {
        return false;
    }
    let (mut arabic, mut latin) = (1, 0);
    for letter in letters {
        if letter.is_ascii() {
            latin += 1;
        } else {
            arabic += 1;
        }
    }
    latin * ARABIC_FOR_ONE_LATIN >= arabic
}

/// Whether a text is a part of the block that this program has printed, such as the sentence or root.
///
/// Keep text that appears only among the other readings. It can be a dictionary selection and
/// the card does not already contain those forms.
fn is_in_block(text: &str, block: [String; 2]) -> bool {
    let bare = |text: &str| -> String {
        let text = text.replace("<br>", "").replace(UNSEEN, "");
        text.split_whitespace().collect()
    };
    let text = bare(text);
    let [first, other_readings] = block.map(|part| bare(&part));
    let whole = format!("{first}{other_readings}");
    first.contains(&text) || (whole.contains(&text) && !other_readings.contains(&text))
}

/// The sentence as HTML, with `<b>` around each selected word. The tag is never inside a word, because
/// that can break the joining of its letters.
///
/// A standalone word with punctuation has no context. Other scripts and numbers do count.
fn marked_sentence(sentence: &Sentence, subject: &Subject) -> String {
    let Some(first) = subject.selected.first() else {
        return String::new();
    };
    let has_context = sentence.pieces.iter().enumerate().any(|(place, piece)| {
        place != first.place && piece.token.text.chars().any(char::is_alphanumeric)
    });
    if !has_context {
        return String::new();
    }
    let pieces = sentence.pieces.iter().enumerate();
    let pieces = pieces.map(|(place, piece)| {
        let text = html_escape(piece.token.text);
        if subject.selects(place) {
            format!("<b>{text}</b>")
        } else {
            text
        }
    });
    pieces.collect()
}

/// Makes the note one of the Arabic note type. Everything that is not named here stays as it was sent.
fn fill_in(note: &mut Value, fields: Map<String, Value>, anki: &Anki) {
    note["deckName"] = json!(anki.deck);
    note["modelName"] = json!(anki.model);
    note["fields"] = Value::Object(fields);

    if !note["options"].is_object() {
        note["options"] = json!({});
    }
    note["options"]["allowDuplicate"] = json!(anki.allow_duplicate);

    let mut tags = match note["tags"].take() {
        Value::Array(tags) => tags,
        _ => Vec::new(),
    };
    for tag in &anki.tags {
        if !tags.iter().any(|sent| sent == tag) {
            tags.push(json!(tag));
        }
    }
    note["tags"] = Value::Array(tags);

    // A sound names the field that it goes into, and that is one of GoldenDict's own note type. When there
    // is no field for it here, AnkiConnect would store the file for nothing.
    if anki.audio.is_empty() {
        note["audio"] = json!([]);
    }
    let sounds = note.get_mut("audio").and_then(Value::as_array_mut);
    for sound in sounds.into_iter().flatten() {
        if sound.is_object() {
            sound["fields"] = json!([anki.audio]);
        }
    }
}
