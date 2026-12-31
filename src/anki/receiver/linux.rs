// SPDX-License-Identifier: GPL-3.0-or-later

//! The lookup binds the port and passes the socket to the receiver.

use super::{
    fs, http, is_goldendict, json, lookup_port, ping, run, setup, thread, Config, Duration,
    Instant, Settings, TcpListener, PORT_RELEASE,
};
use crate::settings::Options;
use rustix::event::{poll, PollFd, PollFlags};
use rustix::process::{getppid, pidfd_open, Pid, PidfdFlags};
use std::io::{self, ErrorKind};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

fn runs_goldendict(pid: Pid) -> bool {
    fs::read_to_string(format!("/proc/{}/comm", pid.as_raw_nonzero()))
        .is_ok_and(|s| is_goldendict(s.trim()))
}

/// Returning the page must not wait for Anki. Bind before spawning, so an
/// immediate click can queue even while the new process is starting up.
pub(crate) fn start(settings: &Settings) -> Result<(), String> {
    let Some(parent) = getppid().filter(|&pid| runs_goldendict(pid)) else {
        return Ok(());
    };
    let Some(port) = lookup_port(settings)? else {
        return Ok(());
    };
    let address = http::address(port);
    let pid = parent.as_raw_nonzero().get();
    // The receiver of a GoldenDict that has just quit can need a moment to release the port.
    let deadline = Instant::now() + PORT_RELEASE;
    let socket = loop {
        match TcpListener::bind(address) {
            Ok(socket) => break socket,
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                let pong = ping(port, Duration::from_millis(300));
                if pong == Ok(json!({"goldendict":pid})) {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    return Err(format!(
                        "another process is using {address}. Check gd-arabic setup-anki."
                    ));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(format!("cannot listen on {address}: {error}")),
        }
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
    if !runs_goldendict(pid) {
        return Err("GoldenDict has exited".into());
    }
    let settings = Settings::load(Options {
        config_file: Some(args.next().ok_or("missing configuration")?.into()),
        data_dir: Some(args.next().ok_or("missing data folder")?.into()),
        ..Options::default()
    })?;
    let port = setup::receiver_port(&settings.anki, &Config::read(&settings.gd_config)?.anki)?
        .ok_or("receiver disabled")?;
    let listener = TcpListener::from(
        io::stdin()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?,
    );
    // The copy on stdin would keep the port after `run` has closed the listener.
    fs::File::open("/dev/null")
        .and_then(|null| Ok(rustix::stdio::dup2_stdin(null)?))
        .map_err(|e| e.to_string())?;
    if listener.local_addr().ok() != Some(http::address(port)) {
        return Err("missing local socket".into());
    }
    let pid = pid.as_raw_nonzero().get().unsigned_abs();
    run(listener, &settings, port, pid, move || {
        let mut fds = [PollFd::new(&lifetime, PollFlags::IN)];
        while poll(&mut fds, None) == Err(rustix::io::Errno::INTR) {}
    })
}
