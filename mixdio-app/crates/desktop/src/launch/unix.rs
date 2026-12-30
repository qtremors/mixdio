// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Requests between copies through a socket next to the library.

use super::{MAX_REQUEST_BYTES, Request, deliver};
use mixdio_core::signal::Sender;
use std::{
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    time::{Duration, Instant},
};

pub enum Claim {
    First,
    Sent,
}

/// How long to wait for a copy that is only just starting.
const PATIENCE: Duration = Duration::from_secs(3);

pub fn encode(path: &OsStr, bytes: &mut Vec<u8>) {
    bytes.extend_from_slice(path.as_bytes());
    bytes.push(0);
}

pub fn decode(bytes: &[u8]) -> Vec<OsString> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| OsString::from_vec(path.to_vec()))
        .collect()
}

/// Deliver a request only if an instance is already listening, without creating a lock or socket.
pub fn send_existing(message: &[u8], data: &Path) -> io::Result<bool> {
    let socket = data.join("mixdio.sock");
    match UnixStream::connect(&socket) {
        Ok(mut stream) => {
            stream.write_all(message)?;
            Ok(true)
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

pub fn claim(message: &[u8], data: &Path, requests: Sender<Request>) -> io::Result<Claim> {
    let _ = std::fs::set_permissions(data, std::fs::Permissions::from_mode(0o700));
    // The lock goes away with its process, unlike the socket file.
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(data.join("mixdio.lock"))?;
    let socket = data.join("mixdio.sock");
    let started = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => {
                let _ = std::fs::remove_file(&socket);
                let listener = UnixListener::bind(&socket)?;
                let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));
                std::thread::Builder::new()
                    .name("requests".into())
                    .spawn(move || serve(&listener, &requests, &lock))?;
                return Ok(Claim::First);
            }
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(error)) => return Err(error),
        }
        match UnixStream::connect(&socket).and_then(|mut stream| stream.write_all(message)) {
            Ok(()) => return Ok(Claim::Sent),
            Err(error) if started.elapsed() > PATIENCE => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}

/// The lock is held for as long as this runs.
fn serve(listener: &UnixListener, requests: &Sender<Request>, _lock: &File) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut message = Vec::new();
        if stream
            .take(MAX_REQUEST_BYTES)
            .read_to_end(&mut message)
            .is_ok()
            && !deliver(&message, requests)
        {
            break;
        }
    }
}
