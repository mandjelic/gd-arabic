// SPDX-License-Identifier: GPL-3.0-or-later

//! Start on the first Arabic lookup, keep the socket for the lifetime of that
//! GoldenDict process, and accept only its small subset of AnkiConnect.

use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};

use super::{card, collection, fill_in, http, setup, Sent};
use crate::cli::catch_panic;
use crate::gd::{config::Config, is_goldendict};
use crate::settings::Settings;
use crate::text::{has_arabic, html_escape};

const PING: &str = "gd-arabic-ping";

/// GoldenDict gives up after 3 seconds and then reports a failure (GoldenDict-ng 26.11.3,
/// src/ankiconnector.hh). A card saved after that would be saved again when the user retries.
const EXPORT_TIME: Duration = Duration::from_millis(2700);
/// Do not start saving with less time than this left.
const SAVE_TIME: Duration = Duration::from_millis(700);

/// How long a new receiver waits for the previous one to close the port.
const PORT_RELEASE: Duration = Duration::from_millis(300);

/// The reason of the last failed export, for `doctor`. GoldenDict itself only says that it failed.
pub(crate) fn failure_file(data_dir: &Path) -> PathBuf {
    data_dir.join("anki-error.txt")
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::{serve, start};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{serve, start};

/// Asks whatever listens on the port which GoldenDict it serves.
fn ping(port: u16, timeout: Duration) -> Result<Value, String> {
    http::post(port, &json!({"action":PING}), timeout)
}

/// A dictionary lookup must still work without a readable GoldenDict profile.
fn lookup_port(settings: &Settings) -> Result<Option<u16>, String> {
    if !settings.anki.router_file.is_empty() {
        return Ok(None);
    }
    let Ok(config) = Config::read(&settings.gd_config) else {
        return Ok(None);
    };
    setup::receiver_port(&settings.anki, &config.anki)
}

/// Answers requests until `exited` returns, which it does when GoldenDict has gone. Each connection
/// has its own thread, so a slow Anki or a silent client never keeps a lookup's ping waiting.
fn run(
    listener: TcpListener,
    settings: &Settings,
    port: u16,
    pid: u32,
    exited: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    let stopped = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&stopped);
    thread::spawn(move || {
        exited();
        stop.store(true, Ordering::Release);
        // Wake `accept`.
        let _ = TcpStream::connect_timeout(&http::address(port), Duration::from_secs(1));
    });
    let turn = Mutex::new(());
    let turn = &turn;
    // Leaving the scope waits for the exports in progress. The listener is closed before that, so
    // that a restarted GoldenDict can have the port at once.
    thread::scope(|scope| {
        let listener = listener;
        let mut failures = 0;
        loop {
            let accepted = listener.accept();
            if stopped.load(Ordering::Acquire) {
                return Ok(());
            }
            match accepted {
                Ok((stream, _)) => {
                    failures = 0;
                    // Without a thread the connection is closed, and the next one may do better.
                    let _ = thread::Builder::new()
                        .spawn_scoped(scope, move || handle(stream, settings, port, pid, turn));
                }
                // A client that has already gone is reported here too. It must not end the receiver.
                Err(error) => {
                    failures += 1;
                    if failures == 20 {
                        return Err(error.to_string());
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    })
}

fn handle(mut stream: TcpStream, settings: &Settings, port: u16, pid: u32, turn: &Mutex<()>) {
    // GoldenDict counts from its connection, so the time to receive the request is part of it.
    let deadline = Instant::now() + EXPORT_TIME;
    let result = http::receive(&mut stream, port).and_then(|request| {
        if request["action"] == PING {
            return Ok(json!({"goldendict":pid}));
        }
        // One at a time, or two first exports could both create the deck.
        let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
        let result = if Instant::now() < deadline {
            catch_panic(|| send(settings, &request, deadline))
        } else {
            Err("Anki is still busy with the previous request. Try again.".into())
        };
        if request["action"] == "addNote" {
            let file = failure_file(&settings.data_dir);
            // The report is only a help, so an export does not fail over it.
            let _ = match &result {
                Ok(_) => fs::remove_file(file),
                Err(message) => fs::write(file, message),
            };
        }
        result
    });
    http::reply(stream, result);
}

fn send(settings: &Settings, request: &Value, deadline: Instant) -> Result<Value, String> {
    if request["version"] != 6 {
        return Err("expected AnkiConnect version 6".into());
    }
    let anki = &settings.anki;
    let ask = |action: &str, params| http::ask_until(anki.connect_port, action, params, deadline);
    match request["action"].as_str() {
        Some("guiBrowse") => {
            let query = request["params"]["query"]
                .as_str()
                .ok_or("missing search term")?;
            ask("guiBrowse", json!({"query":query}))
        }
        Some("addNote") => {
            let note = transform(settings, &request["params"]["note"])?;
            collection::prepare_with(anki, false, ask)?;
            if deadline.saturating_duration_since(Instant::now()) < SAVE_TIME {
                return Err("Anki answers too slowly. The card was not saved. Try again.".into());
            }
            // No retries. A lost response does not mean the note wasn't saved.
            ask("addNote", json!({"note":note}))
        }
        _ => Err("only GoldenDict card export and search are supported".into()),
    }
}

/// Build a new note from scratch. In particular, never pass through media URLs,
/// file paths, arbitrary AnkiConnect options or caller-selected collections.
fn transform(settings: &Settings, input: &Value) -> Result<Value, String> {
    let anki = &settings.anki;
    if input["deckName"] != anki.deck || input["modelName"] != anki.model {
        return Err("unexpected GoldenDict deck or note type".into());
    }
    let field = |name: &str| {
        input["fields"][name]
            .as_str()
            .ok_or("missing GoldenDict field")
    };
    let sent = Sent {
        word: field(setup::WORD)?.trim(),
        text: field(setup::TEXT)?,
        sentence: field(setup::SENTENCE)?,
    };
    if !has_arabic(sent.word) {
        return Err("choose an Arabic word first".into());
    }
    let mut fields = card(settings, &sent)?;
    // GoldenDict sends plain text with just the line breaks converted to HTML.
    if let Some(definition) = fields.get_mut(&anki.definition) {
        let text = definition.as_str().unwrap_or_default();
        *definition = Value::String(html_escape(text).replace("&lt;br&gt;", "<br>"));
    }
    let mut note = json!({"audio":audio(&input["audio"])});
    fill_in(&mut note, fields, anki);
    Ok(note)
}

fn audio(input: &Value) -> Value {
    let Some(data) = input[0]["data"].as_str().filter(|s| !s.is_empty()) else {
        return json!([]);
    };
    let Some((_, ext @ ("mp3" | "wav" | "ogg" | "opus"))) = input[0]["filename"]
        .as_str()
        .and_then(|s| s.rsplit_once('.'))
    else {
        return json!([]);
    };
    if !data
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
    {
        return json!([]);
    }
    let timestamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    json!([{"data":data, "filename":format!("gd-arabic-{timestamp}.{ext}")}])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Options;
    use crate::{common, headwords, morph};

    fn settings(folder: &std::path::Path) -> Settings {
        let mut settings = Settings::load(Options {
            config_file: Some(folder.join("config.toml")),
            data_dir: Some(folder.to_owned()),
            ..Options::default()
        })
        .unwrap();
        // These tests must never contact a real AnkiConnect.
        settings.anki.connect_port = 0;
        settings
    }

    fn soon() -> Instant {
        Instant::now() + EXPORT_TIME
    }

    fn student() -> Value {
        json!({
            "modelName":"Arabic Sentence", "deckName":"Arabic Mining",
            "fields":{
                (setup::WORD):"طالب", (setup::SENTENCE):"ذهب الطلاب إلى المكتبة",
                (setup::TEXT):"student & learner<br><i>example</i>"
            },
        })
    }

    #[test]
    fn preserves_the_sentence_and_uses_only_local_options_and_audio_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings(folder.path());
        let db = common::write_db(&folder, &common::mini_db());
        morph::build::build(&db, &folder.path().join(morph::FILE_NAME), &[], &[]).unwrap();
        fs::write(folder.path().join("a.txt"), "طالب\nطلب\n").unwrap();
        headwords::build_from_lists(folder.path(), &folder.path().join(headwords::FILE_NAME))
            .unwrap();

        let mut input = student();
        input["audio"] = json!([{"filename":"../other.mp3", "data":"QUJD", "path":"/file", "url":"https://example.invalid"}]);
        input["picture"] = json!([{"path":"/file"}]);
        input["video"] = json!([{"url":"https://example.invalid"}]);
        input["tags"] = json!(["foreign"]);
        input["options"] = json!({"allowDuplicate":false, "extra":true});
        input["fields"]["Extra"] = json!("unrelated");
        let note = transform(&settings, &input).unwrap();
        assert_eq!(note["fields"]["Word"], "طالِب");
        assert_eq!(note["fields"]["Sentence"], "ذهب <b>الطلاب</b> إلى المكتبة");
        assert_eq!(
            note["fields"]["Definition"],
            "student &amp; learner<br>&lt;i&gt;example&lt;/i&gt;"
        );
        assert_eq!(note["fields"]["Root"], "طلب");
        assert!(note["fields"].get("Extra").is_none());
        assert_eq!(note["tags"], json!(["gd-arabic"]));
        assert_eq!(note["options"], json!({"allowDuplicate":true}));
        assert!(note.get("video").is_none() && note.get("picture").is_none());
        let sound = &note["audio"][0];
        let filename = sound["filename"].as_str().unwrap();
        assert!(filename.starts_with("gd-arabic-"));
        assert_eq!(Path::new(filename).extension().unwrap(), "mp3");
        assert_eq!(
            sound,
            &json!({"filename": filename, "fields":["Audio"],"data":"QUJD"})
        );
    }

    #[test]
    fn drops_unsupported_or_external_media() {
        for input in [
            json!(null),
            json!([]),
            json!([{"url":"https://example.invalid", "filename":"a.mp3"}]),
            json!([{"path":"/file", "filename":"a.mp3"}]),
            json!([{"data":"QUJD", "filename":"a.html"}]),
            json!([{"data":"!invalid", "filename":"a.mp3"}]),
        ] {
            assert_eq!(audio(&input), json!([]));
        }
    }

    #[test]
    fn rejects_other_actions_non_arabic_words_and_mismatched_routes_locally() {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings(folder.path());
        for action in ["multi", "createDeck", "deleteNotes", "addNotes", "sync", ""] {
            let message =
                send(&settings, &json!({"version":6,"action":action}), soon()).unwrap_err();
            assert!(message.starts_with("only GoldenDict"), "{message}");
        }
        for (path, value, expected) in [
            (
                "/fields/gd-arabic-word",
                json!("book"),
                "choose an Arabic word",
            ),
            (
                "/fields/gd-arabic-sentence",
                Value::Null,
                "missing GoldenDict field",
            ),
            ("/modelName", json!("Basic"), "unexpected GoldenDict"),
            ("/deckName", json!("Default"), "unexpected GoldenDict"),
        ] {
            let mut note = student();
            *note.pointer_mut(path).unwrap() = value;
            let request = json!({"version":6,"action":"addNote","params":{"note":note}});
            let message = send(&settings, &request, soon()).unwrap_err();
            assert!(message.starts_with(expected), "{message}");
        }
    }
}
