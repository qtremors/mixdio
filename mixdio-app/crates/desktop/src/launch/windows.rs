// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Requests between copies through a named pipe.

use super::{MAX_REQUEST_BYTES, Request, deliver};
use mixdio_core::signal::Sender;
use std::{
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions},
    hash::{Hash, Hasher},
    io::{self, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::Path,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING,
        ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
        WAIT_TIMEOUT,
    },
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_INBOUND, ReadFile,
        SECURITY_IDENTIFICATION,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResultEx, OVERLAPPED},
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
            PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
        },
    },
    UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
};

pub enum Claim {
    First,
    Sent,
}

/// How long to wait while other copies are being served.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long a connected client has to finish sending its request before being disconnected.
const READ_TIMEOUT: Duration = Duration::from_secs(2);

pub fn encode(path: &OsStr, bytes: &mut Vec<u8>) {
    bytes.extend(path.encode_wide().chain([0]).flat_map(u16::to_le_bytes));
}

pub fn decode(bytes: &[u8]) -> Vec<OsString> {
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    units
        .split(|unit| *unit == 0)
        .filter(|path| !path.is_empty())
        .map(OsString::from_wide)
        .collect()
}

fn pipe_name(data: &Path) -> String {
    // The library lives in the user's profile, so its path also keeps accounts apart.
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut hash);
    format!(r"\\.\pipe\Mixdio-{:016x}", hash.finish())
}

/// Deliver a request only if an instance is already listening, without creating a pipe.
pub fn send_existing(message: &[u8], data: &Path) -> io::Result<bool> {
    let name = pipe_name(data);
    let started = Instant::now();
    loop {
        match send(message, &name) {
            Ok(()) => return Ok(true),
            Err(error) if is(&error, ERROR_FILE_NOT_FOUND) => return Ok(false),
            Err(error) if is(&error, ERROR_PIPE_BUSY) && started.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error),
        }
    }
}

pub fn claim(message: &[u8], data: &Path, requests: Sender<Request>) -> io::Result<Claim> {
    let name = pipe_name(data);
    let started = Instant::now();
    loop {
        match send(message, &name) {
            Ok(()) => return Ok(Claim::Sent),
            Err(error) if is(&error, ERROR_FILE_NOT_FOUND) => match create(&name) {
                Ok(pipe) => {
                    std::thread::Builder::new()
                        .name("requests".into())
                        .spawn(move || serve(pipe, &requests))?;
                    return Ok(Claim::First);
                }
                // Another copy was a moment faster.
                Err(error) if is(&error, ERROR_ACCESS_DENIED) && started.elapsed() < PATIENCE => {}
                Err(error) => return Err(error),
            },
            Err(error) if is(&error, ERROR_PIPE_BUSY) && started.elapsed() < PATIENCE => {}
            Err(error) => return Err(error),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn is(error: &io::Error, code: u32) -> bool {
    error.raw_os_error() == Some(code as i32)
}

fn send(message: &[u8], name: &str) -> io::Result<()> {
    let mut pipe = OpenOptions::new()
        .write(true)
        // The other end may know who sent this, but not act in their name.
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(name)?;
    // Windows lets this copy pass on its right to come forward, because it was just opened.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    pipe.write_all(message)
}

fn create(name: &str) -> io::Result<File> {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: the name ends with a zero and outlives the call, and the handle is checked before
    // the file takes ownership of it.
    unsafe {
        let pipe = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            64 * 1024,
            0,
            std::ptr::null(),
        );
        if pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(pipe))
    }
}

/// Read one client request up to `MAX_REQUEST_BYTES` within `timeout`, cancelling any pending I/O
/// before returning so no stack buffer outlives an overlapped operation.
fn read_message(handle: HANDLE, timeout: Duration) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let mut message = Vec::new();
    let mut chunk = [0u8; 4096];
    while (message.len() as u64) < MAX_REQUEST_BYTES {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "pipe read timed out",
            ));
        }
        let room = (MAX_REQUEST_BYTES - message.len() as u64).min(chunk.len() as u64) as u32;
        let mut read = 0u32;
        // SAFETY: `OVERLAPPED` is an all-zeros C struct; `chunk` and `overlapped` remain alive
        // until the overlapped operation either finishes or is cancelled and drained below.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        let ok = unsafe { ReadFile(handle, chunk.as_mut_ptr(), room, &mut read, &mut overlapped) };
        if ok == 0 {
            let error = io::Error::last_os_error();
            if is(&error, ERROR_BROKEN_PIPE) {
                break;
            }
            if !is(&error, ERROR_IO_PENDING) {
                return Err(error);
            }
            let wait_ms = remaining.as_millis().clamp(1, u32::MAX as u128 - 1) as u32;
            let done = unsafe { GetOverlappedResultEx(handle, &overlapped, &mut read, wait_ms, 0) };
            if done == 0 {
                let error = io::Error::last_os_error();
                if is(&error, ERROR_BROKEN_PIPE) {
                    break;
                }
                unsafe {
                    CancelIoEx(handle, &overlapped);
                    let _ = GetOverlappedResultEx(handle, &overlapped, &mut read, u32::MAX, 0);
                }
                return Err(if is(&error, WAIT_TIMEOUT) {
                    io::Error::new(io::ErrorKind::TimedOut, "pipe read timed out")
                } else {
                    error
                });
            }
        }
        if read == 0 {
            break;
        }
        message.extend_from_slice(&chunk[..read as usize]);
    }
    Ok(message)
}

fn serve(pipe: File, requests: &Sender<Request>) {
    let handle = pipe.as_raw_handle() as HANDLE;
    loop {
        // SAFETY: `pipe` owns the handle for the whole loop and `overlapped` outlives the wait.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        let connected = unsafe { ConnectNamedPipe(handle, &mut overlapped) };
        if connected == 0 {
            let error = io::Error::last_os_error();
            if is(&error, ERROR_IO_PENDING) {
                let mut transferred = 0u32;
                let ok = unsafe {
                    GetOverlappedResultEx(handle, &overlapped, &mut transferred, u32::MAX, 0)
                };
                if ok == 0 {
                    let error = io::Error::last_os_error();
                    if is(&error, ERROR_BROKEN_PIPE) || is(&error, ERROR_NO_DATA) {
                        unsafe { DisconnectNamedPipe(handle) };
                        continue;
                    }
                    if !is(&error, ERROR_PIPE_CONNECTED) {
                        log::warn!("Stopped listening for other copies of Mixdio: {error}");
                        return;
                    }
                }
            } else if !is(&error, ERROR_PIPE_CONNECTED) && !is(&error, ERROR_NO_DATA) {
                log::warn!("Stopped listening for other copies of Mixdio: {error}");
                return;
            }
        }
        let listening = match read_message(handle, READ_TIMEOUT) {
            Ok(message) => deliver(&message, requests),
            Err(_) => true,
        };
        // SAFETY: as above.
        unsafe { DisconnectNamedPipe(handle) };
        if !listening {
            return;
        }
    }
}
