// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The Recycle Bin of Windows.

use anyhow::{Result, ensure};
use std::{
    os::windows::ffi::OsStrExt,
    path::{Component, Path, Prefix},
};
use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW, SHQUERYRBINFO, SHQueryRecycleBinW,
};

const DRIVE_FIXED: u32 = 3;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDriveTypeW(lp_root_path_name: *const u16) -> u32;
}

/// Confirm the volume is a fixed local drive with an available Recycle Bin so we never trigger a
/// hidden unparented permanent-delete dialog on removable drives or network shares.
fn ensure_recycle_bin(file: &Path) -> Result<()> {
    let drive = match file.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter),
            _ => None,
        },
        _ => None,
    };
    let Some(letter) = drive else {
        anyhow::bail!("This drive has no Recycle Bin, so the file was kept");
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: `root` is a NUL-terminated UTF-16 drive root path.
    let drive_type = unsafe { GetDriveTypeW(root.as_ptr()) };
    ensure!(
        drive_type == DRIVE_FIXED,
        "This drive has no Recycle Bin, so the file was kept"
    );
    // SAFETY: `SHQUERYRBINFO` is plain old data with `cbSize` set to its byte size.
    let mut info: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
    // SAFETY: `root` is NUL-terminated UTF-16 and `info` is valid for the duration of the call.
    let hr = unsafe { SHQueryRecycleBinW(root.as_ptr(), &raw mut info) };
    ensure!(
        hr >= 0,
        "This drive has no Recycle Bin, so the file was kept"
    );
    Ok(())
}

pub(super) fn discard(file: &Path) -> Result<()> {
    let file = std::path::absolute(file)?;
    let file = dunce::simplified(&file);
    ensure_recycle_bin(file)?;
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
    // Keep FOF_WANTNUKEWARNING as a final safety net if the Recycle Bin is disabled on a fixed
    // drive, so Windows never silently permanently deletes a file.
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
