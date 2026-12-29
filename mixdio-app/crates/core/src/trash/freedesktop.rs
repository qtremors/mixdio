// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The trash that Linux desktops share: a folder for the files, and beside it a note for each
//! about where it came from.

use anyhow::{Context, Result, ensure};
use std::{
    ffi::OsString,
    fmt::Write as _,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write as _},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

/// A trash folder, and the folder that the notes in it are relative to.
struct Trash {
    folder: PathBuf,
    above: Option<PathBuf>,
}

pub(super) fn discard(file: &Path) -> Result<()> {
    let home = directories::BaseDirs::new().context("There is no home folder")?;
    discard_from(file, &home.data_dir().join("Trash"))
}

fn discard_from(file: &Path, home: &Path) -> Result<()> {
    let file = std::path::absolute(file)?;
    let parent = file.parent().context("Not a file")?;
    let file_name = file.file_name().context("Not a file")?;
    // Resolve symlinks in the parent directory chain (without dereferencing the file itself) so
    // mountpoint detection and relative trash paths stay consistent across symlinked folders.
    let canonical_parent = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let file = canonical_parent.join(file_name);
    let trash = trash_for(&file, home)?;
    let (files, notes) = (trash.folder.join("files"), trash.folder.join("info"));
    create_private(&files)?;
    create_private(&notes)?;

    let place = match &trash.above {
        Some(above) => file.strip_prefix(above)?,
        None => &file,
    };
    let note = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        escaped(place),
        local_time()?
    );
    let (name, note_file) = reserve(&file, &files, &notes)?;
    let written = write(&note_file, &note).and_then(|()| fs::rename(&file, files.join(name)));
    if written.is_err() {
        let _ = fs::remove_file(&note_file);
    }
    written.context("Could not move the file to the trash")
}

/// Files stay on their drive, because moving a large one elsewhere would take long and could fail
/// halfway.
fn trash_for(file: &Path, home: &Path) -> Result<Trash> {
    let folder = file.parent().context("Not a file")?;
    let drive = fs::metadata(folder)?.dev();
    create_private(home)?;
    if fs::metadata(home)?.dev() == drive {
        return Ok(Trash {
            folder: home.to_path_buf(),
            above: None,
        });
    }
    let top = folder
        .ancestors()
        .take_while(|above| fs::metadata(above).is_ok_and(|meta| meta.dev() == drive))
        .last()
        .context("Not a file")?;
    let user = current_uid();
    let shared = top.join(".Trash");
    let folder = if is_safe_to_share(&shared) {
        shared.join(user.to_string())
    } else {
        top.join(format!(".Trash-{user}"))
    };
    create_private(&folder).context("This drive has no trash, so the file was kept")?;
    let meta = fs::symlink_metadata(&folder)?;
    ensure!(
        meta.is_dir() && meta.uid() == user && meta.dev() == drive,
        "The trash of this drive belongs to someone else, so the file was kept"
    );
    Ok(Trash {
        folder,
        above: Some(top.to_path_buf()),
    })
}

fn current_uid() -> u32 {
    // SAFETY: POSIX `geteuid` takes no arguments and always succeeds.
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: as above.
    unsafe { geteuid() }
}

/// A trash for all users has to keep each of them from removing the folders of others.
fn is_safe_to_share(folder: &Path) -> bool {
    fs::symlink_metadata(folder)
        .is_ok_and(|meta| meta.is_dir() && meta.permissions().mode() & 0o1000 != 0)
}

fn create_private(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

/// Find a name that is free in the trash, and keep it with an empty note.
fn reserve(file: &Path, files: &Path, notes: &Path) -> Result<(OsString, PathBuf)> {
    let own = file.file_name().context("Not a file")?;
    for number in 1..10_000 {
        let mut name = own.to_owned();
        if number > 1 {
            // The ending stays, so that the file looks like what it is in there.
            name = file.file_stem().unwrap_or(own).to_owned();
            name.push(format!(".{number}"));
            if let Some(extension) = file.extension() {
                name.push(".");
                name.push(extension);
            }
        }
        let mut note = name.clone();
        note.push(".trashinfo");
        let note = notes.join(note);
        match OpenOptions::new().write(true).create_new(true).open(&note) {
            Ok(_) if fs::symlink_metadata(files.join(&name)).is_err() => return Ok((name, note)),
            // A file without a note is there already. Leave both alone.
            Ok(_) => fs::remove_file(&note)?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).context("Could not write to the trash"),
        }
    }
    anyhow::bail!("The trash holds too many files of this name")
}

fn write(note: &Path, text: &str) -> io::Result<()> {
    let mut note = OpenOptions::new().write(true).open(note)?;
    note.write_all(text.as_bytes())?;
    note.sync_all()
}

fn escaped(path: &Path) -> String {
    let mut text = String::new();
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            text.push(char::from(*byte));
        } else {
            let _ = write!(text, "%{byte:02X}");
        }
    }
    text
}

/// The database knows the time zone, which the standard library does not.
fn local_time() -> Result<String> {
    Ok(rusqlite::Connection::open_in_memory()?.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%S','now','localtime')",
        [],
        |row| row.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_wait_in_the_trash_with_a_note_of_their_place() {
        let folder = tempfile::tempdir().unwrap();
        let trash = folder.path().join("share/Trash");
        let music = folder.path().join("Müsic & more");
        fs::create_dir(&music).unwrap();
        for content in ["first", "second", "third"] {
            let song = music.join("a song.flac");
            fs::write(&song, content).unwrap();
            discard_from(&song, &trash).unwrap();
            assert!(!song.exists());
        }
        let read = |place: &str| fs::read_to_string(trash.join(place)).unwrap();
        assert_eq!(read("files/a song.flac"), "first");
        assert_eq!(read("files/a song.2.flac"), "second");
        assert_eq!(read("files/a song.3.flac"), "third");
        let note = read("info/a song.2.flac.trashinfo");
        let lines: Vec<_> = note.lines().collect();
        assert_eq!(lines[0], "[Trash Info]");
        assert!(lines[1].starts_with("Path=/"), "{note}");
        assert!(lines[1].ends_with("/M%C3%BCsic%20%26%20more/a%20song.flac"));
        assert_eq!(lines[2].len(), "DeletionDate=2026-01-01T00:00:00".len());
        let mode = fs::metadata(&trash).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn a_file_that_cannot_be_moved_leaves_no_note() {
        let folder = tempfile::tempdir().unwrap();
        let trash = folder.path().join("Trash");
        assert!(discard_from(&folder.path().join("gone.flac"), &trash).is_err());
        assert_eq!(fs::read_dir(trash.join("info")).unwrap().count(), 0);
    }

    #[test]
    fn files_already_in_the_trash_are_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let trash = folder.path().join("Trash");
        create_private(&trash.join("files")).unwrap();
        fs::write(trash.join("files/song.flac"), "older").unwrap();
        let song = folder.path().join("song.flac");
        fs::write(&song, "newer").unwrap();
        discard_from(&song, &trash).unwrap();
        let read = |name: &str| fs::read_to_string(trash.join("files").join(name)).unwrap();
        assert_eq!(read("song.flac"), "older");
        assert_eq!(read("song.2.flac"), "newer");
    }
}
