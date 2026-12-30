// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Music folders and the tracks found in them.

use super::{Library, decode_path, encode_path};
use crate::{
    cue,
    model::{Song, TrackDetails, now},
    settings::{path_starts_with, paths_equal, strip_path_prefix},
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
        let removed: Vec<_> = roots.iter().filter(|p| paths_equal(p, root)).collect();
        let remaining: Vec<_> = roots.iter().filter(|p| !paths_equal(p, root)).collect();
        let existing: Vec<(i64, PathBuf)> = self
            .connection
            .prepare("SELECT id,path FROM songs")?
            .query_map([], |r| {
                Ok((r.get(0)?, decode_path(&r.get::<_, String>(1)?)))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let tx = self.connection.transaction()?;
        if removed.is_empty() {
            tx.execute("DELETE FROM roots WHERE path=?", [encode_path(root)])?;
        } else {
            for target in removed {
                tx.execute("DELETE FROM roots WHERE path=?", [encode_path(target)])?;
            }
        }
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
        self.store_some(songs)?;
        self.settle_albums()?;
        Ok(())
    }

    /// Keep some of many tracks. After the last ones, [`Library::settle_albums`] is due.
    pub(crate) fn store_some(&mut self, songs: &[Song]) -> Result<()> {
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
        self.settle_albums()?;
        Ok(())
    }

    pub fn replace_root(&mut self, old: &Path, new: &Path) -> Result<()> {
        if !new.is_dir() {
            bail!("Music folder does not exist: {}", new.display());
        }
        let new = dunce::canonicalize(new)?;
        let snapshot = self.full_snapshot()?;
        let Some(stored_old) = snapshot.roots.iter().find(|r| paths_equal(r, old)).cloned() else {
            bail!("Folder no longer exists in your library");
        };
        if paths_equal(&stored_old, &new) {
            return Ok(());
        }
        enum Relocation {
            Move {
                id: i64,
                replacement: PathBuf,
                cue_audio: Option<PathBuf>,
            },
            Delete(i64),
        }
        // Check filesystem existence outside the SQLite write transaction so large libraries do
        // not stall database locks during disk stat calls.
        let mut actions = Vec::new();
        let covered_by_other = |path: &Path| {
            snapshot
                .roots
                .iter()
                .any(|r| !paths_equal(r, &stored_old) && path_starts_with(path, r))
        };
        for song in &snapshot.songs {
            if let Some((cue_path, track_number)) = cue::split_virtual_track_path(&song.path) {
                if let Some(relative) = strip_path_prefix(&cue_path, &stored_old) {
                    let new_cue = new.join(relative);
                    let replacement = cue::virtual_track_path(&new_cue, track_number);
                    if std::fs::symlink_metadata(&new_cue)
                        .is_ok_and(|meta| meta.file_type().is_file())
                    {
                        let cue_audio = song.details.cue_audio_path.as_deref().and_then(|audio| {
                            strip_path_prefix(audio, &stored_old).map(|rel| new.join(rel))
                        });
                        actions.push(Relocation::Move {
                            id: song.id,
                            replacement,
                            cue_audio,
                        });
                    } else if !covered_by_other(&cue_path) {
                        actions.push(Relocation::Delete(song.id));
                    }
                }
            } else if let Some(relative) = strip_path_prefix(&song.path, &stored_old) {
                let replacement = new.join(relative);
                // Check symlink_metadata (matching WalkDir::follow_links(false)) so symlinks are
                // not kept only to be pruned by the immediately following scan.
                if std::fs::symlink_metadata(&replacement)
                    .is_ok_and(|meta| meta.file_type().is_file())
                {
                    actions.push(Relocation::Move {
                        id: song.id,
                        replacement,
                        cue_audio: None,
                    });
                } else if !covered_by_other(&song.path) {
                    actions.push(Relocation::Delete(song.id));
                }
            }
        }
        let mut preferences = snapshot.preferences.clone();
        let relocated = preferences.relocate(&stored_old, &new);
        let tx = self.connection.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO roots(path) VALUES(?)",
            [encode_path(&new)],
        )?;
        tx.execute("DELETE FROM roots WHERE path=?", [encode_path(&stored_old)])?;
        for action in actions {
            match action {
                Relocation::Move {
                    id,
                    replacement,
                    cue_audio,
                } => {
                    if destination_conflict(&tx, &replacement, id)? {
                        bail!(
                            "The destination already contains tracks in your library. Add it as a folder and remove the old folder instead."
                        );
                    }
                    // Preserve cached metadata so ReplaceFolder without immediate scan keeps tags/lyrics.
                    if let Some(new_audio) = cue_audio {
                        let raw_meta: String =
                            tx.query_row("SELECT metadata FROM songs WHERE id=?", [id], |r| {
                                r.get(0)
                            })?;
                        if let Ok(mut details) = serde_json::from_str::<TrackDetails>(&raw_meta) {
                            details.cue_audio_path = Some(new_audio);
                            tx.execute(
                                "UPDATE songs SET path=?,metadata=? WHERE id=?",
                                params![
                                    encode_path(&replacement),
                                    serde_json::to_string(&details)?,
                                    id
                                ],
                            )?;
                        } else {
                            tx.execute(
                                "UPDATE songs SET path=? WHERE id=?",
                                params![encode_path(&replacement), id],
                            )?;
                        }
                    } else {
                        tx.execute(
                            "UPDATE songs SET path=? WHERE id=?",
                            params![encode_path(&replacement), id],
                        )?;
                    }
                }
                Relocation::Delete(id) => {
                    tx.execute("DELETE FROM songs WHERE id=?", [id])?;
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
