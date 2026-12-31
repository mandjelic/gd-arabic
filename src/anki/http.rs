// SPDX-License-Identifier: GPL-3.0-or-later

//! One JSON message per loopback connection. Both Qt and AnkiConnect send a fixed
//! Content-Length. Don't follow redirects, use proxies or accept browser requests.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use httparse::{Header, Request, Response, EMPTY_HEADER};
use serde_json::{json, Value};

const MAX_HEADERS: usize = 16 * 1024;
const MAX_BODY: usize = 16 * 1024 * 1024; // includes any base64 dictionary recording
const TIMEOUT: Duration = Duration::from_secs(2);

pub(super) fn address(port: u16) -> SocketAddr {
    (Ipv4Addr::LOCALHOST, port).into()
}

fn io_error(error: std::io::Error) -> String {
    error.to_string()
}

fn header<'a>(headers: &[Header<'a>], name: &str) -> Result<Option<&'a str>, String> {
    let mut matches = headers.iter().filter(|h| h.name.eq_ignore_ascii_case(name));
    let Some(first) = matches.next() else {
        return Ok(None);
    };
    if matches.next().is_some() {
        return Err(format!("duplicate HTTP {name}"));
    }
    std::str::from_utf8(first.value)
        .map(Some)
        .map_err(|_| "invalid HTTP header".into())
}

fn length(headers: &[Header<'_>]) -> Result<usize, String> {
    if header(headers, "Transfer-Encoding")?.is_some() {
        return Err("unsupported HTTP transfer encoding".into());
    }
    header(headers, "Content-Length")?
        .and_then(|s| s.parse().ok())
        .filter(|&n| n <= MAX_BODY)
        .ok_or_else(|| "missing, invalid or excessive Content-Length".into())
}

fn time_left(deadline: Instant) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or_else(|| "HTTP request timed out".into())
}

fn read_message(
    stream: &mut TcpStream,
    deadline: Instant,
    headers: impl FnOnce(&[u8]) -> Result<usize, String>,
) -> Result<Value, String> {
    let mut data = Vec::new();
    let mut chunk = [0; 8192];
    let mut receive = |data: &mut Vec<u8>| -> Result<(), String> {
        let left = time_left(deadline)?;
        stream.set_read_timeout(Some(left)).map_err(io_error)?;
        let n = stream.read(&mut chunk).map_err(io_error)?;
        if n == 0 {
            return Err("incomplete HTTP message".into());
        }
        data.extend_from_slice(&chunk[..n]);
        Ok(())
    };
    let end = loop {
        let start = data.len().saturating_sub(3);
        receive(&mut data)?;
        if let Some(pos) = data[start..].windows(4).position(|s| s == b"\r\n\r\n") {
            break start + pos + 4;
        }
        if data.len() >= MAX_HEADERS {
            return Err("HTTP headers too large".into());
        }
    };
    if end > MAX_HEADERS {
        return Err("HTTP headers too large".into());
    }
    let size = headers(&data[..end])?;
    while data.len() < end + size {
        receive(&mut data)?;
    }
    serde_json::from_slice(&data[end..end + size]).map_err(|_| "invalid JSON".into())
}

fn request_length(bytes: &[u8], port: u16) -> Result<usize, String> {
    let mut headers = [EMPTY_HEADER; 32];
    let mut req = Request::new(&mut headers);
    if !req.parse(bytes).is_ok_and(|s| s.is_complete())
        || req.method != Some("POST")
        || req.path != Some("/")
        || header(req.headers, "Host")? != Some(&address(port).to_string())
        || header(req.headers, "Content-Type")? != Some("application/json")
        || req.headers.iter().any(|h| {
            let name = h.name.to_ascii_lowercase();
            matches!(name.as_str(), "origin" | "referer") || name.starts_with("sec-fetch-")
        })
    {
        return Err("expected a local GoldenDict request".into());
    }
    length(req.headers)
}

pub(super) fn receive(stream: &mut TcpStream, port: u16) -> Result<Value, String> {
    read_message(stream, Instant::now() + TIMEOUT, |bytes| {
        request_length(bytes, port)
    })
}

pub(super) fn reply(mut stream: TcpStream, result: Result<Value, String>) {
    let body = match result {
        Ok(value) => json!({"result":value, "error":null}),
        Err(message) => json!({"result":null, "error":message}),
    }
    .to_string();
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}

/// What the other side answered: its result, or the error that it reported itself.
type Answer = Result<Value, String>;

/// The outer error means that there was no usable answer. The request may still have been carried out.
fn exchange(port: u16, request: &Value, deadline: Instant) -> Result<Answer, String> {
    let address = address(port);
    let mut stream =
        TcpStream::connect_timeout(&address, time_left(deadline)?).map_err(io_error)?;
    stream
        .set_write_timeout(Some(time_left(deadline)?))
        .map_err(io_error)?;
    let body = request.to_string();
    write!(stream, "POST / HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).map_err(io_error)?;
    let mut response = read_message(&mut stream, deadline, |bytes| {
        let mut headers = [EMPTY_HEADER; 32];
        let mut res = Response::new(&mut headers);
        if !res.parse(bytes).is_ok_and(|status| status.is_complete()) || res.code != Some(200) {
            return Err("expected HTTP 200".into());
        }
        length(res.headers)
    })?;
    match response.get("error") {
        Some(Value::Null) if response.get("result").is_some() => Ok(Ok(response["result"].take())),
        Some(Value::String(error)) => Ok(Err(error.clone())),
        _ => Err("invalid AnkiConnect reply".into()),
    }
}

pub(super) fn post(port: u16, request: &Value, timeout: Duration) -> Answer {
    exchange(port, request, Instant::now() + timeout)?
}

pub(super) fn ask(port: u16, action: &str, params: Value) -> Answer {
    ask_until(port, action, params, Instant::now() + TIMEOUT)
}

/// `ask` for a caller that itself waits only until `deadline`.
pub(super) fn ask_until(port: u16, action: &str, params: Value, deadline: Instant) -> Answer {
    let request = json!({"action":action, "version":6, "params":params});
    let anki = format!("AnkiConnect at {} ({action})", address(port));
    match exchange(port, &request, deadline) {
        Ok(answer) => answer.map_err(|error| format!("{anki}: {error}")),
        Err(error) => Err(format!(
            "{anki}: {error}. Check that Anki is open with AnkiConnect enabled."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_local_fixed_length_json() {
        let valid = "POST / HTTP/1.1\r\nHost: 127.0.0.1:8767\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n";
        assert_eq!(request_length(valid.as_bytes(), 8767), Ok(2));
        for (from, to) in [
            ("POST", "GET"),
            ("POST /", "POST /other"),
            ("127.0.0.1", "site.example"),
            ("8767", "8765"),
            ("application/json", "text/plain"),
            ("Length: 2", "Length: 20000000"),
            ("Length: 2", "Length: 2\r\ncontent-Length: 3"),
            ("Length: 2", "Length: 2\r\nTransfer-Encoding: chunked"),
            ("Length: 2", "Length: 2\r\nOrigin: null"),
            ("Length: 2", "Length: 2\r\nSec-Fetch-Site: cross-site"),
        ] {
            assert!(
                request_length(valid.replace(from, to).as_bytes(), 8767).is_err(),
                "{to}"
            );
        }
    }
}
