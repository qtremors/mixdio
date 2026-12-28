// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Paths as the database stores them.

use std::path::{Path, PathBuf};

/// Store valid UTF-8 paths verbatim for full backward compatibility; encode non-UTF-8 Unix bytes
/// or unpaired Windows UTF-16 surrogates with a NUL-prefixed sentinel (impossible in real OS paths).
pub(crate) fn encode_path(path: &Path) -> String {
    if let Some(s) = path.to_str()
        && !s.starts_with('\0')
    {
        return s.to_owned();
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = path.as_os_str().as_bytes();
        let mut out = String::with_capacity(3 + bytes.len() * 2);
        out.push_str("\0u:");
        for b in bytes {
            use std::fmt::Write;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let units: Vec<u16> = path.as_os_str().encode_wide().collect();
        let mut out = String::with_capacity(3 + units.len() * 4);
        out.push_str("\0w:");
        for u in units {
            use std::fmt::Write;
            let _ = write!(&mut out, "{u:04x}");
        }
        out
    }
    #[cfg(not(any(unix, windows)))]
    {
        path.to_string_lossy().into_owned()
    }
}

pub(crate) fn decode_path(raw: &str) -> PathBuf {
    #[cfg(unix)]
    if let Some(hex) = raw.strip_prefix("\0u:")
        && hex.len().is_multiple_of(2)
    {
        use std::os::unix::ffi::OsStringExt;
        let mut bytes = Vec::with_capacity(hex.len() / 2);
        let mut ok = true;
        for chunk in hex.as_bytes().as_chunks::<2>().0 {
            if let Ok(s) = std::str::from_utf8(chunk)
                && let Ok(b) = u8::from_str_radix(s, 16)
            {
                bytes.push(b);
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            return PathBuf::from(std::ffi::OsString::from_vec(bytes));
        }
    }
    #[cfg(windows)]
    if let Some(hex) = raw.strip_prefix("\0w:")
        && hex.len().is_multiple_of(4)
    {
        use std::os::windows::ffi::OsStringExt;
        let mut units = Vec::with_capacity(hex.len() / 4);
        let mut ok = true;
        for chunk in hex.as_bytes().as_chunks::<4>().0 {
            if let Ok(s) = std::str::from_utf8(chunk)
                && let Ok(u) = u16::from_str_radix(s, 16)
            {
                units.push(u);
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            return PathBuf::from(std::ffi::OsString::from_wide(&units));
        }
    }
    PathBuf::from(raw)
}
