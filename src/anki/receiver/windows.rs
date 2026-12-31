// SPDX-License-Identifier: GPL-3.0-or-later

//! GoldenDict starts a short-lived lookup with QProcess. Pass a handle to
//! GoldenDict itself to the background receiver so PID reuse cannot extend
//! its lifetime. The Start menu shortcut still runs in the foreground.

use super::{
    http, is_goldendict, json, lookup_port, ping, run, setup, thread, Config, Duration, Instant,
    Settings, TcpListener, PORT_RELEASE,
};
use crate::cli::complain;
use crate::settings::Options;
use std::io::{self, ErrorKind};
use std::net::SocketAddr;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows_sys::Win32::Foundation::{
    SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetProcessId, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, CREATE_NO_WINDOW,
    INFINITE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

// A manually started receiver is independent of any one GoldenDict process.
const MANUAL: u32 = 0;

fn parent() -> io::Result<Option<OwnedHandle>> {
    // SAFETY: check the snapshot for failure before taking ownership. Each
    // call to Process32* receives a full, initialized PROCESSENTRY32W.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = OwnedHandle::from_raw_handle(raw);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Process32FirstW(snapshot.as_raw_handle(), &raw mut entry);
        while found != 0 {
            if entry.th32ProcessID == std::process::id() {
                let owner = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    0,
                    entry.th32ParentProcessID,
                );
                if owner.is_null() {
                    return Ok(None);
                }
                return Ok(Some(OwnedHandle::from_raw_handle(owner)));
            }
            found = Process32NextW(snapshot.as_raw_handle(), &raw mut entry);
        }
        Ok(None)
    }
}

fn goldendict(owner: &OwnedHandle) -> Option<u32> {
    let mut path = vec![0u16; 32768];
    let mut len = path.len() as u32;
    // SAFETY: the handle stays open and len is the buffer size in WCHARs.
    unsafe {
        let handle = owner.as_raw_handle();
        if QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &raw mut len) == 0
            || WaitForSingleObject(handle, 0) != WAIT_TIMEOUT
        {
            return None;
        }
        let image = String::from_utf16_lossy(&path[..len as usize]);
        let name = std::path::Path::new(&image).file_name()?.to_str()?;
        is_goldendict(name).then(|| GetProcessId(handle))
    }
}

pub(crate) fn start(settings: &Settings) -> Result<(), String> {
    let Some(port) = lookup_port(settings)? else {
        return Ok(());
    };
    let Some(owner) = parent().map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let Some(pid) = goldendict(&owner) else {
        return Ok(());
    };
    let address = http::address(port);
    let ready = |timeout| {
        let pong = ping(port, timeout);
        match pong {
            Ok(reply)
                if reply == json!({"goldendict":pid}) || reply == json!({"goldendict":MANUAL}) =>
            {
                Ok(())
            }
            Ok(_) => Err("another GoldenDict or program answers there".to_string()),
            Err(error) => Err(error),
        }
    };

    // Only receivers bind the port. Even a temporary listener in a lookup
    // could swallow a concurrent lookup's ping, or block the real receiver.
    if ready(Duration::from_millis(75)).is_ok() {
        return Ok(());
    }
    // Redirecting the child's stdio alone still lets CreateProcess copy
    // inheritable pipes from QProcess. GoldenDict must see EOF as soon as
    // this lookup exits, even while the receiver lives on.
    for handle in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            continue;
        }
        // SAFETY: only clear inheritance on this process's standard handles.
        let cleared = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
        if cleared == 0 {
            return Err(format!(
                "Cannot detach the Anki receiver: {}",
                io::Error::last_os_error()
            ));
        }
    }
    let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .arg("--anki-receiver")
        .arg(&settings.config_file)
        .arg(&settings.data_dir)
        .stdin(Stdio::from(owner))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Cannot start Anki receiver: {e}"))?;

    // Do not return a clickable article until the local receiver is ready.
    // Anki itself can be closed until the user wants to save the card.
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        thread::sleep(Duration::from_millis(10));
        // Two lookups can launch together. A child losing the bind race
        // may exit before the winner has answered its first request.
        let exited = child.try_wait().map_err(|e| e.to_string())?.is_some();
        // Windows retries a refused connection instead of failing at once.
        // Poll in short attempts while the child is still starting up.
        let timeout = Duration::from_millis(if exited { 300 } else { 50 });
        let Err(error) = ready(timeout) else {
            return Ok(());
        };
        if exited || Instant::now() >= deadline {
            let detail = if exited {
                let output = child.wait_with_output().map_err(|e| e.to_string())?;
                String::from_utf8_lossy(&output.stderr).trim().to_owned()
            } else {
                String::new()
            };
            return Err(format!("Cannot reach the Anki receiver on {address} ({error}). {detail} Open Start > gd-arabic > Anki receiver."));
        }
    }
}

pub(crate) fn serve() -> Result<(), String> {
    let mut args = std::env::args_os().skip(2);
    let (options, owner, pid) = if let Some(config) = args.next() {
        let options = Options {
            config_file: Some(config.into()),
            data_dir: Some(args.next().ok_or("missing data folder")?.into()),
            ..Options::default()
        };
        let owner = io::stdin()
            .as_handle()
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?;
        let pid = goldendict(&owner).ok_or("GoldenDict has exited")?;
        (options, Some(owner), pid)
    } else {
        (Options::default(), None, MANUAL)
    };
    let settings = Settings::load(options)?;
    let port = setup::receiver_port(&settings.anki, &Config::read(&settings.gd_config)?.anki)?
        .ok_or("Run gd-arabic setup-anki first.")?;
    let address = http::address(port);
    let listener = bind(address).map_err(|error| {
        let pong = ping(port, Duration::from_millis(300));
        if owner.is_none() && pong.is_ok_and(|reply| reply["goldendict"].is_u64()) {
            return "The Anki receiver is already running, so this window is not needed.".into();
        }
        format!("cannot listen on {address}: {error}")
    })?;
    run(listener, &settings, port, pid, move || match owner {
        // SAFETY: this closure owns the handle for the entire wait.
        Some(owner) => unsafe {
            WaitForSingleObject(owner.as_raw_handle(), INFINITE);
        },
        None => {
            complain(&format!(
                "Anki receiver listening on {address}. Close this window to stop."
            ));
            loop {
                thread::park();
            }
        }
    })
}

/// The receiver of a GoldenDict that has just quit can need a moment to release the port.
fn bind(address: SocketAddr) -> io::Result<TcpListener> {
    let deadline = Instant::now() + PORT_RELEASE;
    loop {
        match TcpListener::bind(address) {
            Err(error) if error.kind() == ErrorKind::AddrInUse && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
}
