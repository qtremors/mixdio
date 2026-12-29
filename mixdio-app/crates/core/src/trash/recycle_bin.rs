// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The Recycle Bin of Windows.

use anyhow::{Result, ensure};
use std::{os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW,
};

pub(super) fn discard(file: &Path) -> Result<()> {
    let file = std::path::absolute(file)?;
    // Longer paths are not moved but erased, and wildcards would mean other files as well.
    let mut name: Vec<u16> = file.as_os_str().encode_wide().collect();
    ensure!(
        name.len() < 260,
        "The path is too long for the Recycle Bin, so the file was kept"
    );
    ensure!(
        !name
            .iter()
            .any(|unit| [0, u16::from(b'*'), u16::from(b'?')].contains(unit)),
        "The file name is not valid"
    );
    ensure!(file.exists(), "The file is not there any more");
    // The list of files ends with an empty one.
    name.extend([0, 0]);
    // SAFETY: every field may be zero, and `name` outlives the call.
    let mut operation: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    operation.wFunc = FO_DELETE;
    operation.pFrom = name.as_ptr();
    // Windows asks first where a drive has no Recycle Bin and the file would be erased.
    operation.fFlags =
        (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING)
            as u16;
    // SAFETY: as above.
    let result = unsafe { SHFileOperationW(&raw mut operation) };
    ensure!(
        result == 0,
        "Windows could not move the file to the Recycle Bin (code {result})"
    );
    ensure!(operation.fAnyOperationsAborted == 0, "The file was kept");
    Ok(())
}
