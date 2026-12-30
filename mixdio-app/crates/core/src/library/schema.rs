// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Creates the tables, and upgrades libraries from earlier versions.

use anyhow::Result;
use rusqlite::Connection;

pub(super) const VERSION: i32 = 7;

pub(super) fn migrate(connection: &mut Connection) -> Result<()> {
    // PRAGMA foreign_keys cannot be changed inside a transaction, so disable it around the
    // transactional migration and restore it unconditionally afterwards.
    connection.execute_batch("PRAGMA foreign_keys=OFF;")?;
    let migrate_result = (|| -> Result<()> {
        let tx = connection.transaction()?;
        // Ensure all base tables and indexes exist first.
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS songs (
                id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE, title TEXT NOT NULL,
                artist TEXT NOT NULL, album TEXT NOT NULL, album_artist TEXT NOT NULL,
                genre TEXT NOT NULL, year INTEGER, track INTEGER, disc INTEGER,
                duration REAL NOT NULL, cover TEXT, favorite INTEGER NOT NULL DEFAULT 0,
                play_count INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL, last_played INTEGER,
                metadata TEXT NOT NULL DEFAULT '{}'
            );
            CREATE INDEX IF NOT EXISTS songs_artist ON songs(artist);
            CREATE INDEX IF NOT EXISTS songs_album ON songs(album_artist, album);
            CREATE TABLE IF NOT EXISTS roots(path TEXT PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS playlists(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS playlist_entries(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
                position INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS playlist_order ON playlist_entries(playlist_id,position);
            CREATE INDEX IF NOT EXISTS idx_playlist_entries_song_id ON playlist_entries(song_id);
            CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS artwork_overrides(key TEXT PRIMARY KEY,cover TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS listens(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                song_id INTEGER REFERENCES songs(id) ON DELETE SET NULL,
                title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, album_artist TEXT NOT NULL,
                started_at INTEGER NOT NULL, seconds REAL NOT NULL, counted INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS listens_song ON listens(song_id);
            CREATE INDEX IF NOT EXISTS listens_started ON listens(started_at);",
        )?;
        let columns = tx
            .prepare("PRAGMA table_info(songs)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !columns.iter().any(|name| name == "metadata") {
            tx.execute(
                "ALTER TABLE songs ADD COLUMN metadata TEXT NOT NULL DEFAULT '{}'",
                [],
            )?;
        }
        // Upgrade legacy tables created without AUTOINCREMENT so deleted song/playlist IDs are
        // never recycled into saved queue sessions or artwork overrides (CORE-001).
        let songs_sql: String = tx
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='songs'",
                [],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let playlists_sql: String = tx
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='playlists'",
                [],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let needs_songs = !songs_sql.to_ascii_uppercase().contains("AUTOINCREMENT");
        let needs_playlists = !playlists_sql.to_ascii_uppercase().contains("AUTOINCREMENT");
        if needs_songs {
            tx.execute_batch(
                "CREATE TABLE songs_new (
                    id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE, title TEXT NOT NULL,
                    artist TEXT NOT NULL, album TEXT NOT NULL, album_artist TEXT NOT NULL,
                    genre TEXT NOT NULL, year INTEGER, track INTEGER, disc INTEGER,
                    duration REAL NOT NULL, cover TEXT, favorite INTEGER NOT NULL DEFAULT 0,
                    play_count INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL, last_played INTEGER,
                    metadata TEXT NOT NULL DEFAULT '{}'
                );
                INSERT INTO songs_new(id,path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,favorite,play_count,added_at,last_played,metadata)
                SELECT id,path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,favorite,play_count,added_at,last_played,metadata FROM songs;
                DROP TABLE songs;
                ALTER TABLE songs_new RENAME TO songs;
                CREATE INDEX IF NOT EXISTS songs_artist ON songs(artist);
                CREATE INDEX IF NOT EXISTS songs_album ON songs(album_artist, album);",
            )?;
        }
        if needs_playlists {
            tx.execute_batch(
                "CREATE TABLE playlists_new (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL);
                INSERT INTO playlists_new(id, name) SELECT id, name FROM playlists;
                DROP TABLE playlists;
                ALTER TABLE playlists_new RENAME TO playlists;",
            )?;
        }
        tx.execute_batch(&format!("PRAGMA user_version={VERSION};"))?;
        tx.commit()?;
        Ok(())
    })();
    let _ = connection.execute_batch("PRAGMA foreign_keys=ON;");
    migrate_result
}
