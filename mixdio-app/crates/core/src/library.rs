// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

use crate::{
    model::{Playlist, PlaylistEntry, Snapshot, Song, TrackDetails, now},
    queue::QueueState,
    settings::Preferences,
};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params, types::ValueRef};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

mod albums;
pub mod earlier;
mod listed;
mod moves;
mod music;
mod paths;
mod playlists;
pub mod safety;
mod schema;

pub use moves::Departures;

pub(crate) use paths::{decode_path, encode_path};

pub struct Library {
    pub(crate) connection: Connection,
}

const SONG_COLUMNS: &str = "id,path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,favorite,play_count,added_at,last_played,metadata";

fn song_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Song> {
    song_with_details(row, |text| {
        text.as_str()
            .ok()
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default()
    })
}

fn song_with_details(
    row: &rusqlite::Row<'_>,
    details: impl FnOnce(ValueRef<'_>) -> TrackDetails,
) -> rusqlite::Result<Song> {
    Ok(Song {
        id: row.get(0)?,
        path: decode_path(&row.get::<_, String>(1)?),
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: row.get(5)?,
        genre: row.get(6)?,
        year: row.get(7)?,
        track: row.get(8)?,
        disc: row.get(9)?,
        duration: row.get(10)?,
        cover: row.get::<_, Option<String>>(11)?.map(|s| decode_path(&s)),
        favorite: row.get(12)?,
        play_count: row.get(13)?,
        added_at: row.get(14)?,
        last_played: row.get(15)?,
        details: details(row.get_ref(16)?),
    })
}

fn folded(text: &str) -> impl Iterator<Item = u8> {
    text.bytes().map(|byte| byte.to_ascii_lowercase())
}

fn read_json_setting<T: serde::de::DeserializeOwned + Default>(
    connection: &Connection,
    key: &str,
) -> Result<T> {
    let raw: Option<String> = connection
        .query_row("SELECT value FROM settings WHERE key=?", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(raw.map(|text| parse_setting(&text)).unwrap_or_default())
}

/// Read a setting, giving up only the fields that make no sense to this version.
fn parse_setting<T: serde::de::DeserializeOwned + Default>(text: &str) -> T {
    use serde_json::{Map, Value};
    if let Ok(setting) = serde_json::from_str(text) {
        return setting;
    }
    let Ok(Value::Object(fields)) = serde_json::from_str(text) else {
        return T::default();
    };
    let mut readable = Map::new();
    for (name, value) in fields {
        let alone = Value::Object(Map::from_iter([(name.clone(), value.clone())]));
        if serde_json::from_value::<T>(alone).is_ok() {
            readable.insert(name, value);
        } else {
            log::warn!("Skipped the unreadable setting {name}");
        }
    }
    serde_json::from_value(Value::Object(readable)).unwrap_or_default()
}

/// The saved preferences, read before the library is open so that the window looks right from its
/// first frame. Falls back to the defaults, and never creates or changes the database.
pub fn saved_preferences(database: &Path) -> Preferences {
    let read = || -> Result<Preferences> {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE;
        let connection = Connection::open_with_flags(database, flags)?;
        connection.busy_timeout(Duration::from_millis(50))?;
        read_json_setting(&connection, "preferences")
    };
    read().unwrap_or_default()
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        let mut connection =
            Connection::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        connection.busy_timeout(Duration::from_secs(5))?;
        // A power cut can undo the last few changes, but never damages the library.
        connection.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;",
        )?;
        let version: i32 = connection.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > schema::VERSION {
            bail!(
                "This library was created by a newer version of Mixdio (database version {version}, supported up to {}). Update Mixdio to open it.",
                schema::VERSION
            );
        }
        if version < schema::VERSION {
            schema::migrate(&mut connection)?;
        }
        Ok(Self { connection })
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        let mut snapshot = self.full_snapshot()?;
        let filter = snapshot.preferences.filter();
        snapshot.songs.retain(|s| filter.includes(s));
        Ok(snapshot)
    }

    pub fn preferences(&self) -> Result<Preferences> {
        let mut preferences: Preferences = read_json_setting(&self.connection, "preferences")?;
        preferences.adopt_older();
        Ok(preferences)
    }

    /// A track with all that is known about it.
    pub fn get_song(&self, id: i64) -> Result<Option<Song>> {
        self.song_with(id, song_from_row)
    }

    /// A track as it is in a snapshot.
    pub(crate) fn get_listed_song(&self, id: i64) -> Result<Option<Arc<Song>>> {
        self.song_with(id, listed::song)
    }

    fn song_with<T>(
        &self,
        id: i64,
        read: fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Option<T>> {
        Ok(self
            .connection
            .query_row(
                &format!("SELECT {SONG_COLUMNS} FROM songs WHERE id=?"),
                [id],
                read,
            )
            .optional()?)
    }

    pub fn full_snapshot(&self) -> Result<Snapshot> {
        self.snapshot_with(self.songs()?)
    }

    fn songs(&self) -> Result<Vec<Arc<Song>>> {
        let mut songs = self
            .connection
            .prepare(&format!("SELECT {SONG_COLUMNS} FROM songs"))?
            .query_map([], listed::song)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // Sorted here, because SQLite would copy every row with its lyrics to sort them.
        songs.sort_by(|a, b| {
            folded(&a.title)
                .cmp(folded(&b.title))
                .then_with(|| folded(&a.artist).cmp(folded(&b.artist)))
                .then(a.id.cmp(&b.id))
        });
        Ok(songs)
    }

    /// Read everything except songs, which the caller already holds.
    pub(crate) fn snapshot_with(&self, songs: Vec<Arc<Song>>) -> Result<Snapshot> {
        let roots = self
            .connection
            .prepare("SELECT path FROM roots ORDER BY path")?
            .query_map([], |r| Ok(decode_path(&r.get::<_, String>(0)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut playlists = self
            .connection
            .prepare("SELECT id,name FROM playlists ORDER BY name COLLATE NOCASE,id")?
            .query_map([], |r| {
                Ok(Playlist {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    entries: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // Fetch all playlist entries in a single query instead of N+1 queries.
        let mut entries_by_playlist: HashMap<i64, Vec<PlaylistEntry>> = HashMap::new();
        {
            let mut stmt = self.connection.prepare(
                "SELECT playlist_id,id,song_id FROM playlist_entries ORDER BY playlist_id,position,id",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    PlaylistEntry {
                        id: r.get(1)?,
                        song_id: r.get(2)?,
                    },
                ))
            })?;
            for row in rows {
                let (playlist_id, entry) = row?;
                entries_by_playlist
                    .entry(playlist_id)
                    .or_default()
                    .push(entry);
            }
        }
        for pl in &mut playlists {
            if let Some(entries) = entries_by_playlist.remove(&pl.id) {
                pl.entries = entries;
            }
        }
        let preferences = self.preferences()?;
        let mut session: QueueState = read_json_setting(&self.connection, "session")?;
        if let Some(position) = read_json_setting(&self.connection, "session_position")? {
            session.position = position;
        }
        Ok(Snapshot {
            artwork: self
                .connection
                .prepare("SELECT key,cover FROM artwork_overrides")?
                .query_map([], |r| {
                    Ok((r.get::<_, String>(0)?, decode_path(&r.get::<_, String>(1)?)))
                })?
                .collect::<rusqlite::Result<_>>()?,
            songs,
            roots,
            playlists,
            preferences,
            session,
            overview: Default::default(),
        })
    }

    pub fn set_artwork(&mut self, key: &str, cover: Option<&Path>) -> Result<()> {
        if let Some(path) = cover {
            if let Some(playlist_id) = key
                .strip_prefix("playlist:")
                .and_then(|s| s.parse::<i64>().ok())
            {
                let exists: bool = self.connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM playlists WHERE id=?)",
                    [playlist_id],
                    |r| r.get(0),
                )?;
                if !exists {
                    bail!("Playlist no longer exists");
                }
            }
            self.connection.execute(
                "INSERT INTO artwork_overrides(key,cover) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET cover=excluded.cover",
                params![key, encode_path(path)],
            )?;
        } else {
            self.connection
                .execute("DELETE FROM artwork_overrides WHERE key=?", [key])?;
        }
        Ok(())
    }

    /// The music folders and the settings that say how to scan and watch them.
    pub fn scan_config(&self) -> Result<(Vec<PathBuf>, Preferences)> {
        let roots = self
            .connection
            .prepare("SELECT path FROM roots ORDER BY path")?
            .query_map([], |r| Ok(decode_path(&r.get::<_, String>(0)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((roots, self.preferences()?))
    }

    /// How many tracks there are, including those that are too short to be shown.
    pub(crate) fn track_count(&self) -> Result<usize> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM songs", [], |row| row.get(0))?;
        Ok(usize::try_from(count)?)
    }

    pub fn set_favorites(&mut self, ids: &[i64], value: bool) -> Result<()> {
        let tx = self.connection.transaction()?;
        for id in ids {
            tx.execute("UPDATE songs SET favorite=? WHERE id=?", params![value, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn favorite(&mut self, id: i64) -> Result<()> {
        if self
            .connection
            .execute("UPDATE songs SET favorite=NOT favorite WHERE id=?", [id])?
            == 0
        {
            bail!("Song no longer exists");
        }
        Ok(())
    }

    pub fn played(&mut self, id: i64) -> Result<()> {
        self.connection.execute(
            "UPDATE songs SET play_count=play_count+1,last_played=? WHERE id=?",
            params![now(), id],
        )?;
        Ok(())
    }

    pub fn save_preferences(&mut self, prefs: &Preferences) -> Result<()> {
        let sanitized = prefs.clone().sanitized();
        self.connection.execute(
            "INSERT INTO settings(key,value) VALUES('preferences',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(&sanitized)?],
        )?;
        Ok(())
    }

    pub fn save_session(&mut self, session: &QueueState) -> Result<()> {
        let tx = self.connection.transaction()?;
        write_session(&tx, session)?;
        tx.commit()?;
        Ok(())
    }

    /// Remember how far the current track has played without rewriting the whole queue.
    pub fn save_position(&mut self, position: f64) -> Result<()> {
        let position = if position.is_finite() {
            position.max(0.)
        } else {
            0.
        };
        self.connection.execute(
            "INSERT INTO settings(key,value) VALUES('session_position',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(&position)?],
        )?;
        Ok(())
    }

    /// Persist session and preferences atomically during ordered shutdown (CORE-005).
    pub fn save_shutdown_state(&mut self, session: &QueueState, prefs: &Preferences) -> Result<()> {
        let sanitized = prefs.clone().sanitized();
        let tx = self.connection.transaction()?;
        write_session(&tx, session)?;
        tx.execute(
            "INSERT INTO settings(key,value) VALUES('preferences',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(&sanitized)?],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn reset(&mut self, remove_folders: bool) -> Result<()> {
        let tx = self.connection.transaction()?;
        tx.execute_batch("DELETE FROM listens; DELETE FROM playlist_entries; DELETE FROM playlists; DELETE FROM artwork_overrides; DELETE FROM songs; DELETE FROM settings WHERE key IN ('session','session_position');")?;
        if remove_folders {
            tx.execute("DELETE FROM roots", [])?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// Save the queue and drop any newer standalone position, which it now includes.
fn write_session(connection: &Connection, session: &QueueState) -> Result<()> {
    connection.execute(
        "INSERT INTO settings(key,value) VALUES('session',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(session)?],
    )?;
    connection.execute("DELETE FROM settings WHERE key='session_position'", [])?;
    Ok(())
}
