// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Versioned curation archives. Track paths are portable identities; database IDs stay local.
mod base64_bytes;
mod mapping;
mod restore;

pub use mapping::Mapping;
pub use restore::{Restore, restore};

use crate::{file_io, library::Library, settings::Preferences};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Enough for a library of 200,000 tracks with all of its history.
const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ARTWORK_ITEMS: usize = 2_000;
const MAX_TOTAL_PLAYLIST_TRACKS: usize = 500_000;
/// Most recent listens kept in an archive, bounding its size.
const MAX_LISTENS: usize = 100_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub version: u32,
    pub created_at: i64,
    pub roots: Vec<PathBuf>,
    pub preferences: Preferences,
    pub songs: Vec<TrackCuration>,
    pub playlists: Vec<SavedPlaylist>,
    pub artwork: Vec<SavedArtwork>,
    /// Absent from archives written before listening history existed.
    #[serde(default)]
    pub listens: Vec<SavedListen>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedListen {
    /// Index into `songs`.
    pub track: usize,
    pub at: i64,
    pub seconds: f64,
    pub counted: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrackCuration {
    pub path: PathBuf,
    pub favorite: bool,
    pub play_count: u32,
    pub last_played: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedPlaylist {
    pub name: String,
    pub tracks: Vec<PathBuf>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedArtwork {
    pub artist: Option<String>,
    pub playlist: Option<usize>,
    #[serde(with = "base64_bytes")]
    pub bytes: Vec<u8>,
}
pub fn write(library: &Library, destination: &Path) -> Result<()> {
    ensure!(
        destination
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mixdio-backup")),
        "Choose a .mixdio-backup file; music files cannot be overwritten."
    );
    let snapshot = library.full_snapshot()?;
    let by_id: HashMap<_, _> = snapshot.songs.iter().map(|s| (s.id, &s.path)).collect();
    let mut artwork = Vec::new();
    for (key, path) in &snapshot.artwork {
        let (artist, playlist) = if let Some(artist) = key.strip_prefix("artist:") {
            (Some(artist.to_owned()), None)
        } else if let Some(id) = key
            .strip_prefix("playlist:")
            .and_then(|id| id.parse::<i64>().ok())
        {
            // Skip orphaned playlist:<id> artwork overrides whose playlist no longer exists.
            let Some(index) = snapshot.playlists.iter().position(|p| p.id == id) else {
                continue;
            };
            (None, Some(index))
        } else {
            continue;
        };
        // Skip cover files missing from disk instead of aborting the entire backup.
        let Ok(meta) = std::fs::metadata(path) else {
            continue;
        };
        ensure!(
            meta.len() <= 8 * 1024 * 1024,
            "Custom artwork exceeds the backup size limit"
        );
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        artwork.push(SavedArtwork {
            artist,
            playlist,
            bytes,
        });
    }
    let index_by_id: HashMap<i64, usize> = snapshot
        .songs
        .iter()
        .enumerate()
        .map(|(index, song)| (song.id, index))
        .collect();
    let mut listens = library
        .connection
        .prepare(
            "SELECT song_id,started_at,seconds,counted FROM listens WHERE song_id IS NOT NULL ORDER BY started_at DESC LIMIT ?",
        )?
        .query_map([MAX_LISTENS as i64], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                SavedListen {
                    track: 0,
                    at: row.get(1)?,
                    seconds: (row.get::<_, f64>(2)? * 10.).round() / 10.,
                    counted: row.get(3)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter_map(|(song, listen)| {
            let track = *index_by_id.get(&song)?;
            Some(SavedListen { track, ..listen })
        })
        .collect::<Vec<_>>();
    listens.reverse();
    let archive = Backup {
        version: 1,
        created_at: crate::model::now(),
        roots: snapshot.roots,
        preferences: snapshot.preferences.sanitized(),
        songs: snapshot
            .songs
            .iter()
            .map(|s| TrackCuration {
                path: s.path.clone(),
                favorite: s.favorite,
                play_count: s.play_count,
                last_played: s.last_played,
            })
            .collect(),
        playlists: snapshot
            .playlists
            .iter()
            .map(|pl| SavedPlaylist {
                name: pl.name.clone(),
                tracks: pl
                    .entries
                    .iter()
                    .filter_map(|e| by_id.get(&e.song_id).map(|p| (*p).clone()))
                    .collect(),
            })
            .collect(),
        artwork,
        listens,
    };
    let bytes = serde_json::to_vec(&archive)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "Backup exceeds the 128 MiB limit"
    );
    file_io::atomic_write(destination, &bytes)
}

pub fn read(path: &Path) -> Result<Backup> {
    use std::io::Read;
    ensure!(
        std::fs::metadata(path)?.len() <= MAX_BYTES,
        "Backup exceeds the 128 MiB limit"
    );
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "Backup exceeds the 128 MiB limit"
    );
    let backup: Backup = serde_json::from_slice(&bytes).context("Invalid curation backup")?;
    validate(&backup)?;
    Ok(backup)
}
fn validate(backup: &Backup) -> Result<()> {
    ensure!(
        backup.version == 1,
        "Unsupported backup version {}",
        backup.version
    );
    ensure!(
        backup.songs.len() <= 200_000
            && backup.playlists.len() <= 10_000
            && backup.artwork.len() <= MAX_ARTWORK_ITEMS
            && backup.listens.len() <= MAX_LISTENS,
        "Backup contains too many records"
    );
    ensure!(
        backup
            .listens
            .iter()
            .all(|l| l.track < backup.songs.len() && l.seconds.is_finite() && l.seconds >= 0.),
        "Invalid listening history in backup"
    );
    let mut total_tracks = 0usize;
    for pl in &backup.playlists {
        ensure!(
            !pl.name.trim().is_empty() && pl.name.chars().count() <= 120,
            "Invalid playlist name in backup"
        );
        total_tracks = total_tracks.saturating_add(pl.tracks.len());
        ensure!(
            total_tracks <= MAX_TOTAL_PLAYLIST_TRACKS,
            "Backup contains too many playlist entries"
        );
    }
    for art in &backup.artwork {
        ensure!(
            art.bytes.len() <= 8 * 1024 * 1024 && art.artist.is_some() != art.playlist.is_some(),
            "Invalid artwork in backup"
        );
        if let Some(index) = art.playlist {
            ensure!(
                index < backup.playlists.len(),
                "Invalid artwork playlist reference"
            );
        }
    }
    Ok(())
}
