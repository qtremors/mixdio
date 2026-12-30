// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! A daily copy of the library beside it, for the day a failing disk or another program damages it.

use crate::model::now;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime},
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Starting the app comes first.
const DELAY: Duration = Duration::from_secs(30);
/// How often to see whether a copy is due, for an app that stays open for days.
const CHECK: Duration = Duration::from_secs(60 * 60);

/// Held while the copy is written or removed.
static COPYING: Mutex<()> = Mutex::new(());

/// What to do about a library that cannot be opened. The unreadable file is always kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    TryAgain,
    UseCopy,
    StartEmpty,
}

fn copy_of(database: &Path) -> PathBuf {
    database.with_file_name("library-copy.sqlite3")
}

fn written(copy: &Path) -> Option<SystemTime> {
    std::fs::metadata(copy).ok()?.modified().ok()
}

/// When the copy was made, in seconds since 1970.
pub fn copied_at(database: &Path) -> Option<i64> {
    let since = written(&copy_of(database))?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?;
    i64::try_from(since.as_secs()).ok()
}

/// Copy the library in the background whenever the last copy is a day old.
pub(crate) fn copy_daily(database: &Path) {
    let database = database.to_path_buf();
    let started = std::thread::Builder::new()
        .name("mixdio-copy".into())
        .spawn(move || {
            std::thread::sleep(DELAY);
            loop {
                let recent = written(&copy_of(&database))
                    .and_then(|written| written.elapsed().ok())
                    .is_some_and(|age| age < DAY);
                if !recent && let Err(error) = copy(&database) {
                    log::warn!("Could not copy the library: {error:#}");
                }
                std::thread::sleep(CHECK);
            }
        });
    if let Err(error) = started {
        log::warn!("Could not copy the library: {error}");
    }
}

/// Write the copy. This reads the whole library, so a damaged one never replaces a good copy.
pub fn copy(database: &Path) -> Result<()> {
    let _copying = COPYING.lock().unwrap_or_else(PoisonError::into_inner);
    let unfinished = database.with_file_name("library-copy.tmp");
    remove(&unfinished)?;
    let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.execute(
        "VACUUM INTO ?",
        [unfinished.to_str().context("Unusual folder name")?],
    )?;
    // Windows only lets those who may write to a file wait until it is on the disk.
    let written = std::fs::OpenOptions::new().write(true).open(&unfinished)?;
    written.sync_all()?;
    drop(written);
    std::fs::rename(&unfinished, copy_of(database))?;
    Ok(())
}

/// Remove the copy, when what it holds should be forgotten.
pub(crate) fn forget_copy(database: &Path) -> Result<()> {
    let _copying = COPYING.lock().unwrap_or_else(PoisonError::into_inner);
    remove(&copy_of(database))
}

fn remove(file: &Path) -> Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("Cannot remove {}", file.display()))
        }
        _ => Ok(()),
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn unique_damaged_path(database: &Path) -> PathBuf {
    let stamp = now();
    let is_free = |candidate: &Path| {
        !["", "-wal", "-shm"]
            .iter()
            .any(|suffix| with_suffix(candidate, suffix).exists())
    };
    let base = database.with_file_name(format!("library-damaged-{stamp}.sqlite3"));
    if is_free(&base) {
        return base;
    }
    for n in 1..10_000u32 {
        let candidate = database.with_file_name(format!("library-damaged-{stamp}-{n}.sqlite3"));
        if is_free(&candidate) {
            return candidate;
        }
    }
    base
}

/// Make a library that cannot be opened usable again.
pub(crate) fn recover(database: &Path, recovery: Recovery) -> Result<()> {
    if recovery == Recovery::TryAgain {
        return Ok(());
    }
    let _copying = COPYING.lock().unwrap_or_else(PoisonError::into_inner);
    let copy = copy_of(database);
    let unfinished = database.with_file_name("library-copy.tmp");
    if recovery == Recovery::UseCopy {
        ensure!(copy.is_file(), "There is no copy of the library");
        remove(&unfinished)?;
        // The copy itself stays, in case this goes wrong as well.
        std::fs::copy(&copy, &unfinished).context("Cannot read the copy of the library")?;
    }
    let aside = unique_damaged_path(database);
    // The database keeps its latest changes in files of its own.
    for suffix in ["", "-wal", "-shm"] {
        let from = with_suffix(database, suffix);
        if from.exists()
            && let Err(error) = std::fs::rename(&from, with_suffix(&aside, suffix))
        {
            if recovery == Recovery::UseCopy {
                let _ = remove(&unfinished);
            }
            return Err(error).with_context(|| format!("Cannot move {}", from.display()));
        }
    }
    if recovery == Recovery::UseCopy
        && let Err(error) = std::fs::rename(&unfinished, database)
    {
        let _ = remove(&unfinished);
        return Err(error).context("Cannot use the copy of the library");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;

    #[test]
    fn a_damaged_library_never_replaces_its_copy_and_comes_back_from_it() {
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("library.sqlite3");
        let mut library = Library::open(&database).unwrap();
        library.create_playlist("Kept").unwrap();
        assert_eq!(copied_at(&database), None);
        copy(&database).unwrap();
        assert!(copied_at(&database).is_some_and(|at| now() - at < 60));
        drop(library);

        std::fs::write(&database, b"not a library any more").unwrap();
        assert!(Library::open(&database).is_err());
        assert!(copy(&database).is_err());
        recover(&database, Recovery::UseCopy).unwrap();
        let library = Library::open(&database).unwrap();
        assert_eq!(library.snapshot().unwrap().playlists[0].name, "Kept");
        let kept = std::fs::read_dir(folder.path())
            .unwrap()
            .flatten()
            .any(|file| {
                file.file_name()
                    .to_string_lossy()
                    .starts_with("library-damaged-")
            });
        assert!(kept);

        drop(library);
        recover(&database, Recovery::StartEmpty).unwrap();
        let library = Library::open(&database).unwrap();
        assert!(library.snapshot().unwrap().playlists.is_empty());
        forget_copy(&database).unwrap();
        assert_eq!(copied_at(&database), None);
        assert!(recover(&database, Recovery::UseCopy).is_err());
    }
}
