// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Moving files to where the system keeps deleted ones. Where a drive
//! has no such place, the file stays, or Windows asks before it erases it.

#[cfg(unix)]
mod freedesktop;
#[cfg(windows)]
mod recycle_bin;

#[cfg(unix)]
use freedesktop as system;
#[cfg(windows)]
use recycle_bin as system;

use crate::{lyrics::file::EXTENSIONS, scanner};
use anyhow::Result;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// What people call that place on this system.
pub const NAME: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "trash"
};

/// Move a file to the trash.
pub(crate) fn discard(file: &Path) -> Result<()> {
    system::discard(file)
}

/// Whether a directory name belongs to an operating system trash or recycle bin.
pub(crate) fn is_trash_dir_name(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    name == ".Trash"
        || name.starts_with(".Trash-")
        || name == ".Trashes"
        || name.eq_ignore_ascii_case("$RECYCLE.BIN")
        || name.eq_ignore_ascii_case("System Volume Information")
}

/// Whether any path component is an operating system trash or recycle directory.
pub(crate) fn is_inside_trash(path: &Path) -> bool {
    path.components().any(|component| match component {
        std::path::Component::Normal(name) => is_trash_dir_name(name),
        _ => false,
    })
}

/// Lyrics that belong to this music file alone.
pub(crate) fn lyrics_of(music: &Path) -> Vec<PathBuf> {
    let (Some(folder), Some(name)) = (music.parent(), music.file_name()) else {
        return Vec::new();
    };
    // The names come from the folder itself: guessing at them finds a file twice where names do not
    // tell capital letters apart.
    let beside: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !same_name(&entry.file_name(), name))
        .map(|entry| entry.path())
        .filter(|other| {
            let stems = other.file_stem().zip(music.file_stem());
            stems.is_some_and(|(other, music)| same_name(other, music))
        })
        .collect();
    if beside.iter().any(|other| scanner::supported(other)) {
        return Vec::new();
    }
    beside
        .into_iter()
        .filter(|other| {
            scanner::has_extension(other, EXTENSIONS)
                && std::fs::symlink_metadata(other).is_ok_and(|meta| meta.is_file())
        })
        .collect()
}

/// Whether two names mean the same file in one folder.
fn same_name(a: &OsStr, b: &OsStr) -> bool {
    a == b
        || (cfg!(windows)
            && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_go_along_unless_another_file_has_them_too() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let path = folder.path().join(name);
            std::fs::write(&path, "x").unwrap();
            path
        };
        let song = file("song.flac");
        assert!(lyrics_of(&song).is_empty());
        let lyrics = file("song.lrc");
        file("song.jpg");
        file("other.lrc");
        assert_eq!(lyrics_of(&song), [lyrics]);
        file("song.mp3");
        assert!(lyrics_of(&song).is_empty());
    }
}
