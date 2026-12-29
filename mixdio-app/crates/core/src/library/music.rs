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
    collections::HashSet,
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

    /// Forget tracks, along with their places in playlists.
    pub fn forget(&mut self, songs: &[i64]) -> Result<()> {
        let tx = self.connection.transaction()?;
        for id in songs {
            tx.execute("DELETE FROM songs WHERE id=?", [id])?;
        }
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
