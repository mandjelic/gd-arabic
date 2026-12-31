// SPDX-License-Identifier: GPL-3.0-or-later

//! Start on the first Arabic lookup, keep the socket for the lifetime of that
//! GoldenDict process, and accept only its small subset of AnkiConnect.

use std::net::{TcpListener, TcpStream};
use std::time::SystemTime;

use serde_json::{json, Value};

use super::{card, collection, fill_in, http, setup, Sent};
use crate::cli::catch_panic;
use crate::gd::config::Config;
use crate::settings::Settings;
use crate::text::{has_arabic, html_escape};

const PING: &str = "gd-arabic-ping";

#[cfg(target_os = "linux")]
pub(crate) use linux::{serve, start};

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::settings::Options;
    use rustix::event::{poll, PollFd, PollFlags};
    use rustix::process::{getppid, pidfd_open, Pid, PidfdFlags};
    use std::fs;
    use std::io::{self, ErrorKind};
    use std::os::fd::{AsFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    fn is_goldendict(pid: Pid) -> bool {
        fs::read_to_string(format!("/proc/{}/comm", pid.as_raw_nonzero()))
            .is_ok_and(|s| matches!(s.trim(), "goldendict" | "goldendict-ng"))
    }

    /// Returning the page must not wait for Anki. Bind before spawning, so an
    /// immediate click can queue even while the new process is starting up.
    pub(crate) fn start(settings: &Settings) -> Result<(), String> {
        let Some(parent) = getppid().filter(|&pid| is_goldendict(pid)) else {
            return Ok(());
        };
        if !settings.anki.router_file.is_empty() {
            return Ok(());
        }
        let Ok(config) = Config::read(&settings.gd_config) else {
            return Ok(());
        };
        let Some(port) = setup::receiver_port(&settings.anki, &config.anki)? else {
            return Ok(());
        };
        let address = http::address(port);
        let pid = parent.as_raw_nonzero().get();
        let socket = match TcpListener::bind(address) {
            Ok(socket) => socket,
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                let pong = http::post(port, &json!({"action":PING}), Duration::from_millis(300));
                if pong == Ok(json!({"goldendict":pid})) {
                    return Ok(());
                }
                return Err(format!(
                    "another process is using {address}. Check gd-arabic setup-anki."
                ));
            }
            Err(error) => return Err(format!("cannot listen on {address}: {error}")),
        };
        let binary = std::env::current_exe().map_err(|e| e.to_string())?;
        Command::new(binary)
            .arg("--anki-receiver")
            .arg(pid.to_string())
            .arg(&settings.config_file)
            .arg(&settings.data_dir)
            .stdin(Stdio::from(OwnedFd::from(socket)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("cannot start Anki receiver: {e}"))?;
        Ok(())
    }

    /// Private invocation, with the already bound loopback listener on stdin.
    /// A pidfd wakes us on shutdown without a timer or the risk of PID reuse.
    pub(crate) fn serve() -> Result<(), String> {
        let mut args = std::env::args_os().skip(2);
        let pid = args
            .next()
            .and_then(|s| s.to_str()?.parse::<i32>().ok())
            .filter(|&n| n > 0)
            .and_then(Pid::from_raw)
            .ok_or("missing GoldenDict process")?;
        let lifetime = pidfd_open(pid, PidfdFlags::empty()).map_err(|e| e.to_string())?;
        if !is_goldendict(pid) {
            return Err("GoldenDict has exited".into());
        }
        let settings = Settings::load(Options {
            config_file: Some(args.next().ok_or("missing configuration")?.into()),
            data_dir: Some(args.next().ok_or("missing data folder")?.into()),
            ..Options::default()
        })?;
        let config = Config::read(&settings.gd_config)?;
        let port =
            setup::receiver_port(&settings.anki, &config.anki)?.ok_or("receiver disabled")?;
        let listener = TcpListener::from(
            io::stdin()
                .as_fd()
                .try_clone_to_owned()
                .map_err(|e| e.to_string())?,
        );
        if listener.local_addr().ok() != Some(http::address(port)) {
            return Err("missing local socket".into());
        }
        let mut fds = [
            PollFd::new(&lifetime, PollFlags::IN),
            PollFd::new(&listener, PollFlags::IN),
        ];
        loop {
            match poll(&mut fds, None) {
                Err(rustix::io::Errno::INTR) => continue,
                Err(error) => return Err(error.to_string()),
                Ok(_) if !fds[0].revents().is_empty() => break,
                Ok(_) if !fds[1].revents().contains(PollFlags::IN) => break,
                Ok(_) => {}
            }
            match listener.accept() {
                Ok((stream, _)) => handle(stream, &settings, port, pid.as_raw_nonzero().get()),
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(())
    }
}

// Windows has no pidfd or inherited Unix listener. Keep the receiver in
// the foreground so the user can stop it by closing the console.
#[cfg(windows)]
pub(crate) fn serve() -> Result<(), String> {
    let settings = Settings::load(Default::default())?;
    let config = Config::read(&settings.gd_config)?;
    let port = setup::receiver_port(&settings.anki, &config.anki)?
        .ok_or("Run gd-arabic setup-anki first.")?;
    let listener = TcpListener::bind(http::address(port)).map_err(|e| e.to_string())?;
    eprintln!("Anki receiver listening on 127.0.0.1:{port}. Close this window to stop.");
    for stream in listener.incoming() {
        handle(
            stream.map_err(|e| e.to_string())?,
            &settings,
            port,
            std::process::id() as i32,
        );
    }
    Ok(())
}

fn handle(mut stream: TcpStream, settings: &Settings, port: u16, pid: i32) {
    let result = http::receive(&mut stream, port).and_then(|request| {
        if request["action"] == PING {
            return Ok(json!({"goldendict":pid}));
        }
        catch_panic(|| send(settings, &request))
    });
    http::reply(stream, result);
}

fn send(settings: &Settings, request: &Value) -> Result<Value, String> {
    if request["version"] != 6 {
        return Err("expected AnkiConnect version 6".into());
    }
    let anki = &settings.anki;
    match request["action"].as_str() {
        Some("guiBrowse") => {
            let query = request["params"]["query"]
                .as_str()
                .ok_or("missing search term")?;
            http::ask(anki.connect_port, "guiBrowse", json!({"query":query}))
        }
        Some("addNote") => {
            let note = transform(settings, &request["params"]["note"])?;
            collection::prepare(anki, false)?;
            // No retries. A lost response does not mean the note wasn't saved.
            http::ask(anki.connect_port, "addNote", json!({"note":note}))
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
    use std::fs;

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
        assert!(filename.starts_with("gd-arabic-") && filename.ends_with(".mp3"));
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
            let message = send(&settings, &json!({"version":6,"action":action})).unwrap_err();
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
            let message = send(&settings, &request).unwrap_err();
            assert!(message.starts_with(expected), "{message}");
        }
    }
}
