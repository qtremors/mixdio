// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Playlists and their entries.

use super::{Library, encode_path};
use crate::model::{Song, now};
use anyhow::{Result, bail};
use rusqlite::{Connection, params};
use std::path::Path;

impl Library {
    pub fn create_playlist(&mut self, name: &str) -> Result<i64> {
        let name = valid_name(name)?;
        self.connection
            .execute("INSERT INTO playlists(name) VALUES(?)", [name])?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Create a playlist holding `songs` in order. Tracks that no longer exist are left out.
    pub fn create_playlist_with(
        &mut self,
        name: &str,
        songs: &[i64],
        cover: Option<&Path>,
    ) -> Result<i64> {
        let name = valid_name(name)?;
        let tx = self.connection.transaction()?;
        tx.execute("INSERT INTO playlists(name) VALUES(?)", [name])?;
        let id = tx.last_insert_rowid();
        for (position, song) in songs.iter().enumerate() {
            tx.execute(
                "INSERT INTO playlist_entries(playlist_id,song_id,position) SELECT ?1,id,?2 FROM songs WHERE id=?3",
                params![id, position as i64, song],
            )?;
        }
        if let Some(cover) = cover {
            tx.execute(
                "INSERT INTO artwork_overrides(key,cover) VALUES(?,?)",
                params![format!("playlist:{id}"), encode_path(cover)],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// Put a track back at an index within a playlist.
    pub fn insert_entry(&mut self, playlist: i64, song: i64, index: usize) -> Result<()> {
        let tx = self.connection.transaction()?;
        let mut entries = tx
            .prepare("SELECT id FROM playlist_entries WHERE playlist_id=? ORDER BY position,id")?
            .query_map([playlist], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        tx.execute(
            "INSERT INTO playlist_entries(playlist_id,song_id,position) VALUES(?,?,?)",
            params![playlist, song, entries.len() as i64],
        )?;
        entries.insert(index.min(entries.len()), tx.last_insert_rowid());
        write_positions(&tx, &entries)?;
        tx.commit()?;
        Ok(())
    }

    pub fn rename_playlist(&mut self, id: i64, name: &str) -> Result<()> {
        let name = valid_name(name)?;
        if self
            .connection
            .execute("UPDATE playlists SET name=? WHERE id=?", params![name, id])?
            == 0
        {
            bail!("Playlist no longer exists");
        }
        Ok(())
    }

    pub fn delete_playlist(&mut self, id: i64) -> Result<()> {
        let tx = self.connection.transaction()?;
        tx.execute(
            "DELETE FROM artwork_overrides WHERE key=?",
            [format!("playlist:{id}")],
        )?;
        tx.execute("DELETE FROM playlists WHERE id=?", [id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_to_playlist(&mut self, playlist: i64, song: i64) -> Result<()> {
        self.connection.execute(
            "INSERT INTO playlist_entries(playlist_id,song_id,position)
            VALUES(?1,?2,(SELECT COALESCE(MAX(position)+1,0) FROM playlist_entries WHERE playlist_id=?1))",
            params![playlist, song],
        )?;
        Ok(())
    }

    pub fn remove_entry(&mut self, entry: i64) -> Result<()> {
        self.connection
            .execute("DELETE FROM playlist_entries WHERE id=?", [entry])?;
        Ok(())
    }

    pub fn move_entry(&mut self, playlist: i64, entry: i64, delta: isize) -> Result<()> {
        let mut entries = self
            .connection
            .prepare("SELECT id FROM playlist_entries WHERE playlist_id=? ORDER BY position,id")?
            .query_map([playlist], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if let Some(index) = entries.iter().position(|id| *id == entry) {
            let target = index.saturating_add_signed(delta).min(entries.len() - 1);
            let moved = entries.remove(index);
            entries.insert(target, moved);
            let tx = self.connection.transaction()?;
            write_positions(&tx, &entries)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn add_many_to_playlist(&mut self, playlist: i64, songs: &[i64]) -> Result<()> {
        let tx = self.connection.transaction()?;
        for song in songs {
            tx.execute(
                "INSERT INTO playlist_entries(playlist_id,song_id,position) VALUES(?1,?2,(SELECT COALESCE(MAX(position)+1,0) FROM playlist_entries WHERE playlist_id=?1))",
                params![playlist, song],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn import_playlist(&mut self, name: &str, songs: &[Song]) -> Result<i64> {
        let name = valid_name(name)?;
        // File reads complete before the transaction; insertion and entry order commit together.
        let tx = self.connection.transaction()?;
        tx.execute("INSERT INTO playlists(name) VALUES(?)", [name])?;
        let id = tx.last_insert_rowid();
        for (position, song) in songs.iter().enumerate() {
            let encoded = encode_path(&song.path);
            tx.execute(
                "INSERT OR IGNORE INTO songs(path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,added_at,metadata) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
                params![
                    encoded,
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
                ],
            )?;
            tx.execute(
                "INSERT INTO playlist_entries(playlist_id,song_id,position) SELECT ?,id,? FROM songs WHERE path=?",
                params![id, position as i64, encoded],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }
}

fn write_positions(connection: &Connection, entries: &[i64]) -> Result<()> {
    for (position, id) in entries.iter().enumerate() {
        connection.execute(
            "UPDATE playlist_entries SET position=? WHERE id=?",
            params![position as i64, id],
        )?;
    }
    Ok(())
}

fn valid_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        bail!("Enter a playlist name");
    }
    if name.chars().count() > 120 {
        bail!("Playlist names must be 120 characters or fewer");
    }
    Ok(name)
}
