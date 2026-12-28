// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Music folders and the tracks found in them.

use super::{Library, decode_path, encode_path};
use crate::{
    model::{Song, now},
    settings::path_starts_with,
};
use anyhow::{Result, bail};
use rusqlite::{Connection, params};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

impl Library {
    pub fn add_root(&mut self, root: &Path) -> Result<()> {
        if !root.is_dir() {
            bail!("Music folder does not exist: {}", root.display());
        }
        let root = dunce::canonicalize(root)?;
        self.connection.execute(
            "INSERT OR IGNORE INTO roots(path) VALUES(?)",
            [encode_path(&root)],
        )?;
        Ok(())
    }

    pub fn remove_root(&mut self, root: &Path) -> Result<()> {
        let roots: Vec<PathBuf> = self
            .connection
            .prepare("SELECT path FROM roots")?
            .query_map([], |r| Ok(decode_path(&r.get::<_, String>(0)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let remaining: Vec<_> = roots.iter().filter(|p| p.as_path() != root).collect();
        let existing: Vec<(i64, PathBuf)> = self
            .connection
            .prepare("SELECT id,path FROM songs")?
            .query_map([], |r| {
                Ok((r.get(0)?, decode_path(&r.get::<_, String>(1)?)))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let tx = self.connection.transaction()?;
        tx.execute("DELETE FROM roots WHERE path=?", [encode_path(root)])?;
        for (id, path) in existing {
            if path_starts_with(&path, root)
                && !remaining.iter().any(|p| path_starts_with(&path, p))
            {
                tx.execute("DELETE FROM songs WHERE id=?", [id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Keep new and changed tracks.
    pub fn store(&mut self, songs: &[Song]) -> Result<()> {
        let tx = self.connection.transaction()?;
        store(&tx, songs)?;
        tx.commit()?;
        Ok(())
    }

    /// Keep what a scan of `root` found, and with `prune` forget what it did not see there.
    pub fn apply_scan(
        &mut self,
        root: &Path,
        songs: &[Song],
        seen: &HashSet<PathBuf>,
        prune: bool,
    ) -> Result<()> {
        let old: Vec<(i64, PathBuf)> = if prune {
            self.connection
                .prepare("SELECT id,path FROM songs")?
                .query_map([], |r| {
                    Ok((r.get(0)?, decode_path(&r.get::<_, String>(1)?)))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        let tx = self.connection.transaction()?;
        store(&tx, songs)?;
        for (id, path) in old {
            if path_starts_with(&path, root) && !seen.contains(&path) {
                tx.execute("DELETE FROM songs WHERE id=?", [id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Forget tracks of the folders in `scanned` that are gone, and recognize those that only
    /// moved or were renamed, so that they keep their history and their places in playlists.
    ///
    /// `known` holds the tracks from before the scan. Returns the old and new path of moved ones.
    pub fn finish_scan(
        &mut self,
        scanned: &[PathBuf],
        seen: &HashSet<PathBuf>,
        known: &HashSet<PathBuf>,
    ) -> Result<Vec<(PathBuf, PathBuf)>> {
        let tracks = self
            .connection
            .prepare(
                "SELECT id,path,title,track,CAST(json_extract(metadata,'$.file_size') AS TEXT),
                CAST(json_extract(metadata,'$.modified_ns') AS TEXT) FROM songs",
            )?
            .query_map([], |row| {
                Ok(Stored {
                    id: row.get(0)?,
                    path: decode_path(&row.get::<_, String>(1)?),
                    title: row.get(2)?,
                    contents: Contents {
                        track: row.get(3)?,
                        size: row.get(4)?,
                        time: row.get(5)?,
                    },
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut arrived: HashMap<&Contents, Vec<&Stored>> = HashMap::new();
        for track in &tracks {
            if seen.contains(&track.path) && !known.contains(&track.path) {
                arrived.entry(&track.contents).or_default().push(track);
            }
        }
        let tx = self.connection.transaction()?;
        let mut moved = Vec::new();
        for gone in tracks.iter().filter(|track| {
            !seen.contains(&track.path)
                && scanned
                    .iter()
                    .any(|root| path_starts_with(&track.path, root))
        }) {
            if let Some(new) = gone.moved_to(&mut arrived) {
                replace(&tx, gone.id, new.id)?;
                moved.push((gone.path.clone(), new.path.clone()));
            } else {
                tx.execute("DELETE FROM songs WHERE id=?", [gone.id])?;
            }
        }
        tx.commit()?;
        Ok(moved)
    }

    pub fn replace_root(&mut self, old: &Path, new: &Path) -> Result<()> {
        if !new.is_dir() {
            bail!("Music folder does not exist: {}", new.display());
        }
        let new = dunce::canonicalize(new)?;
        let snapshot = self.full_snapshot()?;
        if !snapshot.roots.iter().any(|r| r == old) {
            bail!("Folder no longer exists in your library");
        }
        if old == new {
            return Ok(());
        }
        let mut preferences = snapshot.preferences.clone();
        let relocated = preferences.relocate(old, &new);
        let tx = self.connection.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO roots(path) VALUES(?)",
            [encode_path(&new)],
        )?;
        tx.execute("DELETE FROM roots WHERE path=?", [encode_path(old)])?;
        for song in snapshot.songs {
            if let Ok(relative) = song.path.strip_prefix(old) {
                let replacement = new.join(relative);
                // Check symlink_metadata (matching WalkDir::follow_links(false)) so symlinks are
                // not kept only to be pruned by the immediately following scan.
                if std::fs::symlink_metadata(&replacement)
                    .is_ok_and(|meta| meta.file_type().is_file())
                {
                    if destination_conflict(&tx, &replacement, song.id)? {
                        bail!(
                            "The destination already contains tracks in your library. Add it as a folder and remove the old folder instead."
                        );
                    }
                    // Preserve cached metadata so ReplaceFolder without immediate scan keeps tags/lyrics.
                    tx.execute(
                        "UPDATE songs SET path=? WHERE id=?",
                        params![encode_path(&replacement), song.id],
                    )?;
                } else if !snapshot
                    .roots
                    .iter()
                    .any(|r| r != old && path_starts_with(&song.path, r))
                {
                    tx.execute("DELETE FROM songs WHERE id=?", [song.id])?;
                }
            }
        }
        if relocated {
            let sanitized = preferences.sanitized();
            tx.execute(
                "INSERT INTO settings(key,value) VALUES('preferences',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                [serde_json::to_string(&sanitized)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// What a file keeps when it moves. The numbers stay text, because some are too large for the
/// database.
#[derive(PartialEq, Eq, Hash)]
struct Contents {
    track: Option<u32>,
    size: Option<String>,
    time: Option<String>,
}

struct Stored {
    id: i64,
    path: PathBuf,
    title: String,
    contents: Contents,
}

impl Stored {
    /// The new track that is this one in another place. Each is only found once.
    fn moved_to<'a>(
        &self,
        arrived: &mut HashMap<&Contents, Vec<&'a Stored>>,
    ) -> Option<&'a Stored> {
        let known = |number: &Option<String>| number.as_ref().is_some_and(|number| number != "0");
        if !known(&self.contents.size) || !known(&self.contents.time) {
            return None;
        }
        let candidates = arrived.get_mut(&self.contents)?;
        let same = |test: &dyn Fn(&Stored) -> bool| {
            let mut matching = (0..candidates.len()).filter(|index| test(candidates[*index]));
            matching.next().filter(|_| matching.next().is_none())
        };
        // Copies made together can have the same size and time, so look for what differs.
        let index = same(&|_| true)
            .or_else(|| same(&|new| new.path.file_name() == self.path.file_name()))
            .or_else(|| same(&|new| new.title == self.title))?;
        Some(candidates.swap_remove(index))
    }
}

/// Let the track `old` take over everything read for `new`, which is the same file elsewhere.
fn replace(connection: &Connection, old: i64, new: i64) -> Result<()> {
    connection.execute(
        "UPDATE songs SET (favorite,play_count,last_played)=(
            SELECT songs.favorite OR other.favorite, songs.play_count+other.play_count,
                NULLIF(MAX(IFNULL(songs.last_played,0),IFNULL(other.last_played,0)),0)
            FROM songs AS other WHERE other.id=?2
        ) WHERE id=?1",
        [old, new],
    )?;
    connection.execute(
        "UPDATE playlist_entries SET song_id=?1 WHERE song_id=?2",
        [old, new],
    )?;
    connection.execute("UPDATE listens SET song_id=?1 WHERE song_id=?2", [old, new])?;
    // Paths are unique, so the new track has to go before its path can be used.
    connection.execute(
        "CREATE TEMP TABLE IF NOT EXISTS arriving AS SELECT * FROM songs WHERE 0",
        [],
    )?;
    connection.execute("DELETE FROM arriving", [])?;
    connection.execute("INSERT INTO arriving SELECT * FROM songs WHERE id=?", [new])?;
    connection.execute("DELETE FROM songs WHERE id=?", [new])?;
    connection.execute(
        "UPDATE songs SET (path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,metadata)=(
            SELECT path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,metadata
            FROM arriving
        ) WHERE id=?",
        [old],
    )?;
    Ok(())
}

fn store(connection: &Connection, songs: &[Song]) -> Result<()> {
    let mut insert = connection.prepare_cached(
        "INSERT INTO songs(path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,added_at,metadata)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
        ON CONFLICT(path) DO UPDATE SET title=excluded.title,artist=excluded.artist,album=excluded.album,
        album_artist=excluded.album_artist,genre=excluded.genre,year=excluded.year,track=excluded.track,
        disc=excluded.disc,duration=excluded.duration,cover=excluded.cover,metadata=excluded.metadata",
    )?;
    for song in songs {
        insert.execute(params![
            encode_path(&song.path),
            song.title,
            song.artist,
            song.album,
            song.album_artist,
            song.genre,
            song.year,
            song.track,
            song.disc,
            song.duration,
            song.cover.as_deref().map(encode_path),
            now(),
            serde_json::to_string(&song.details)?
        ])?;
    }
    Ok(())
}

fn destination_conflict(connection: &Connection, path: &Path, id: i64) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM songs WHERE path=? AND id!=?)",
        params![encode_path(path), id],
        |r| r.get(0),
    )?)
}
