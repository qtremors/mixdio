// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Takes over the library of Tremors Music, as this app was called until version 0.1.8. It kept its
//! data in a folder of its own, which stays as it is.

use super::{decode_path, encode_path};
use crate::settings::AppPaths;
use anyhow::{Context, Result};
use directories::ProjectDirs;
use rusqlite::{Connection, OpenFlags};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

/// Bring over the library of the earlier app when there is none here yet. Returns whether there
/// was one.
pub fn take_over(paths: &AppPaths) -> Result<bool> {
    // A folder chosen by the listener says which library they mean.
    if !paths.usual {
        return Ok(false);
    }
    match ProjectDirs::from("com", "Tremors", "Tremors Music") {
        Some(earlier) => take_over_from(earlier.data_local_dir(), paths),
        None => Ok(false),
    }
}

fn take_over_from(earlier: &Path, paths: &AppPaths) -> Result<bool> {
    let theirs = earlier.join("library.sqlite3");
    if paths.database.exists() || !theirs.is_file() {
        return Ok(false);
    }
    // Unfinished, this starts anew the next time.
    let unfinished = paths.database.with_file_name("library-earlier.tmp");
    match std::fs::remove_file(&unfinished) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(error).with_context(|| format!("Cannot replace {}", unfinished.display()));
        }
        _ => {}
    }
    let library = Connection::open_with_flags(&theirs, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .with_context(|| format!("Cannot open {}", theirs.display()))?;
    library.busy_timeout(Duration::from_secs(2))?;
    library.execute(
        "VACUUM INTO ?",
        [unfinished.to_str().context("Unusual folder name")?],
    )?;
    drop(library);

    let covers = earlier.join("covers");
    share_files(&covers, &paths.covers);
    let mut library = Connection::open(&unfinished)?;
    let tx = library.transaction()?;
    for table in ["songs", "artwork_overrides"] {
        point_to_new_covers(&tx, table, &covers, &paths.covers)?;
    }
    // This version knows more formats and tags, so the next scan reads every file again.
    let columns = "SELECT COUNT(*) FROM pragma_table_info('songs') WHERE name='metadata'";
    if tx.query_row(columns, [], |row| row.get(0))? {
        tx.execute(
            "UPDATE songs SET metadata=json_set(metadata,'$.modified_ns',0)
            WHERE json_valid(metadata)",
            [],
        )?;
    }
    tx.commit()?;
    library
        .close()
        .map_err(|(_, error)| error)
        .context("Cannot finish the new library")?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&unfinished)?
        .sync_all()?;
    std::fs::rename(&unfinished, &paths.database)?;
    Ok(true)
}

/// Have the files of one folder in another one too. A link takes no room and no time; where there
/// are none, copies do. A picture that is missing afterwards is read from the music again.
fn share_files(from: &Path, to: &Path) {
    let Ok(files) = std::fs::read_dir(from) else {
        return;
    };
    for file in files.flatten() {
        let (from, to) = (file.path(), to.join(file.file_name()));
        if file.file_type().is_ok_and(|kind| kind.is_file())
            && !to.exists()
            && std::fs::hard_link(&from, &to).is_err()
            && let Err(error) = std::fs::copy(&from, &to)
        {
            log::warn!("Could not copy {}: {error}", from.display());
        }
    }
}

fn point_to_new_covers(library: &Connection, table: &str, from: &Path, to: &Path) -> Result<()> {
    if !library.table_exists(None, table)? {
        return Ok(());
    }
    let covers = library
        .prepare(&format!(
            "SELECT DISTINCT cover FROM {table} WHERE cover IS NOT NULL"
        ))?
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut update = library.prepare(&format!("UPDATE {table} SET cover=? WHERE cover=?"))?;
    for cover in covers {
        let moved = moved_cover(&decode_path(&cover), from, to);
        if let Some(moved) = moved {
            update.execute([encode_path(&moved), cover])?;
        }
    }
    Ok(())
}

fn moved_cover(cover: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let moved = to.join(crate::settings::strip_path_prefix(cover, from)?);
    moved.is_file().then_some(moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;

    /// Made with the code of version 0.1.0, except for the paths in it.
    const FIRST_VERSION: &str = include_str!("../../tests/fixtures/library-0.1.0.sql");

    fn earlier_library(folder: &Path) {
        let covers = folder.join("covers");
        std::fs::create_dir_all(&covers).unwrap();
        std::fs::write(covers.join("5ee1d3fe4ac14b57.png"), b"picture").unwrap();
        let separator = std::path::MAIN_SEPARATOR_STR;
        let prefix = format!("{}{separator}", covers.display());
        Connection::open(folder.join("library.sqlite3"))
            .unwrap()
            .execute_batch(&FIRST_VERSION.replace("{covers}/", &prefix))
            .unwrap();
    }

    #[test]
    fn the_library_of_the_first_version_comes_along_once() {
        let folder = tempfile::tempdir().unwrap();
        let earlier = folder.path().join("earlier");
        let paths = AppPaths::at(folder.path().join("data")).unwrap();
        assert!(!take_over_from(&earlier, &paths).unwrap());
        earlier_library(&earlier);
        assert!(take_over_from(&earlier, &paths).unwrap());

        let mut library = Library::open(&paths.database).unwrap();
        let snapshot = library.full_snapshot().unwrap();
        assert_eq!(snapshot.roots, [PathBuf::from("/music")]);
        assert_eq!(snapshot.songs.len(), 3);
        let song = |title: &str| {
            let found = snapshot.songs.iter().find(|song| song.title == title);
            found.unwrap_or_else(|| panic!("{title} is missing"))
        };
        let favorite = song("Neon Horizon");
        assert!(favorite.favorite);
        assert_eq!(favorite.play_count, 3);
        assert_eq!(favorite.details.modified_ns, 0);
        assert!(favorite.details.file_size > 0);
        let cover = favorite.cover.as_deref().unwrap();
        assert_eq!(cover, paths.covers.join("5ee1d3fe4ac14b57.png"));
        assert!(cover.is_file());
        let [playlist] = &snapshot.playlists[..] else {
            panic!("One playlist");
        };
        assert_eq!(playlist.name, "Evenings");
        let entries: Vec<_> = playlist.entries.iter().map(|entry| entry.song_id).collect();
        let (first, second) = (favorite.id, song("Glass Resonance").id);
        assert_eq!(entries, [second, first, second]);
        assert!(snapshot.preferences.light_theme);
        assert_eq!(snapshot.preferences.accent, "Blue");
        assert!(snapshot.preferences.shuffle);
        assert_eq!(snapshot.session.song_ids, [first, second]);
        assert_eq!(snapshot.session.position, 12.5);

        // From now on, the library here is the one that counts.
        library.create_playlist("New").unwrap();
        drop(library);
        assert!(!take_over_from(&earlier, &paths).unwrap());
        assert!(earlier.join("library.sqlite3").is_file());
        assert!(!paths.data.join("library-earlier.tmp").exists());
    }

    #[test]
    fn a_damaged_earlier_library_leaves_nothing_behind_that_counts() {
        let folder = tempfile::tempdir().unwrap();
        let earlier = folder.path().join("earlier");
        std::fs::create_dir(&earlier).unwrap();
        std::fs::write(earlier.join("library.sqlite3"), b"not a library").unwrap();
        let paths = AppPaths::at(folder.path().join("data")).unwrap();
        assert!(take_over_from(&earlier, &paths).is_err());
        assert!(!paths.database.exists());
    }
}
