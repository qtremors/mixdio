// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Merging an archive into a library.

use super::{Backup, Mapping, SavedArtwork, validate};
use crate::{
    file_io,
    library::Library,
    picture,
    settings::{AppPaths, Preferences},
};
use anyhow::{Context, Result, ensure};
use rusqlite::params;
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
};

const MAX_WARNINGS: usize = 100;
/// Pictures wait in memory until all of them were checked.
const MAX_ARTWORK_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Restore {
    pub backup: Backup,
    /// Where the folders of the archive are now.
    pub mapping: Mapping,
    pub preferences: bool,
}

impl Restore {
    pub fn restored_preferences(&self) -> Preferences {
        let mut preferences = self.backup.preferences.clone();
        preferences.excluded_folders = preferences
            .excluded_folders
            .iter()
            .filter(|folder| !folder.as_os_str().is_empty())
            .map(|folder| self.mapping.path(folder))
            .collect();
        preferences.lyric_offsets = preferences
            .lyric_offsets
            .into_iter()
            .map(|(path, offset)| (self.mapping.path(&path), offset.clamp(-10_000, 10_000)))
            .collect();
        preferences.sanitized()
    }
}

pub fn restore(library: &mut Library, paths: &AppPaths, restore: &Restore) -> Result<Vec<String>> {
    validate(&restore.backup)?;
    let snapshot = library.full_snapshot()?;
    let by_path: HashMap<_, _> = snapshot
        .songs
        .iter()
        .map(|s| (crate::settings::path_key(&s.path), s.id))
        .collect();
    let mut warnings = Vec::new();
    let mut suppressed_warnings = 0usize;
    let matched = restore
        .backup
        .songs
        .iter()
        .filter(|s| {
            by_path.contains_key(&crate::settings::path_key(&restore.mapping.path(&s.path)))
        })
        .count();
    ensure!(
        matched > 0 || restore.backup.songs.is_empty(),
        "No backup tracks match this library. Scan your music folders first, or say where they are now."
    );
    // Validate every image before changing either files or the database.
    let artwork = &restore.backup.artwork;
    let images = pictures(artwork, MAX_ARTWORK_BYTES)?;
    if images.len() < artwork.len() {
        warnings.push(format!(
            "Artwork left out, because there is too much of it: {} of {}",
            artwork.len() - images.len(),
            artwork.len()
        ));
    }
    // Never use archive filenames.
    let images: Vec<_> = images
        .into_iter()
        .map(|(art, png)| {
            let mut hash = crate::text::StableHasher::new();
            png.hash(&mut hash);
            let path = paths.covers.join(format!("{:016x}.png", hash.finish()));
            (art, path, png)
        })
        .collect();
    if !images.is_empty() {
        std::fs::create_dir_all(&paths.covers)?;
        for (_, path, bytes) in &images {
            file_io::atomic_write(path, bytes)?;
        }
    }
    let tx = library.connection.transaction()?;
    for song in &restore.backup.songs {
        let mapped = restore.mapping.path(&song.path);
        if let Some(id) = by_path.get(&crate::settings::path_key(&mapped)) {
            let last_played = song
                .last_played
                .filter(|ts| crate::listening::is_valid_timestamp(*ts));
            // Merging twice never doubles play counts or erases existing favorites.
            tx.execute(
                "UPDATE songs SET favorite=MAX(favorite,?),play_count=MAX(play_count,?),last_played=CASE WHEN last_played IS NULL THEN ? WHEN ? IS NULL THEN last_played ELSE MAX(last_played,?) END WHERE id=?",
                params![
                    song.favorite,
                    song.play_count,
                    last_played,
                    last_played,
                    last_played,
                    id
                ],
            )?;
        } else if warnings.len() < MAX_WARNINGS {
            warnings.push(format!("Not in library: {}", mapped.display()));
        } else {
            suppressed_warnings += 1;
        }
    }
    let mut skipped_listens = 0usize;
    for listen in &restore.backup.listens {
        if !crate::listening::is_valid_timestamp(listen.at) {
            skipped_listens += 1;
            continue;
        }
        let mapped = restore
            .mapping
            .path(&restore.backup.songs[listen.track].path);
        if let Some(id) = by_path.get(&crate::settings::path_key(&mapped)) {
            // The same moment is never recorded twice, so repeated restores change nothing.
            tx.execute(
                "INSERT INTO listens(song_id,title,artist,album,album_artist,started_at,seconds,counted)
                 SELECT id,title,artist,album,album_artist,?2,?3,?4 FROM songs WHERE id=?1
                 AND NOT EXISTS(SELECT 1 FROM listens WHERE song_id=?1 AND started_at=?2)",
                params![id, listen.at, listen.seconds, listen.counted],
            )?;
        }
    }
    if skipped_listens > 0 {
        warnings.push(format!(
            "Skipped {} listening {} with invalid timestamps",
            skipped_listens,
            if skipped_listens == 1 {
                "entry"
            } else {
                "entries"
            }
        ));
    }
    if suppressed_warnings > 0 {
        warnings.push(format!(
            "... and {suppressed_warnings} more tracks not in this library"
        ));
    }
    let mut playlists = Vec::new();
    for pl in &restore.backup.playlists {
        let songs: Vec<i64> = pl
            .tracks
            .iter()
            .filter_map(|path| {
                let mapped = restore.mapping.path(path);
                by_path.get(&crate::settings::path_key(&mapped)).copied()
            })
            .collect();
        // Restoring again, or beside playlists that are still there, adds no copies.
        let present = snapshot.playlists.iter().find(|present| {
            present.name == pl.name.trim()
                && present
                    .entries
                    .iter()
                    .map(|entry| entry.song_id)
                    .eq(songs.iter().copied())
        });
        if let Some(present) = present {
            playlists.push(present.id);
            continue;
        }
        tx.execute("INSERT INTO playlists(name) VALUES(?)", [pl.name.trim()])?;
        let id = tx.last_insert_rowid();
        playlists.push(id);
        for (position, song) in songs.iter().enumerate() {
            tx.execute(
                "INSERT INTO playlist_entries(playlist_id,song_id,position) VALUES(?,?,?)",
                params![id, song, position as i64],
            )?;
        }
    }
    let pictures = images
        .iter()
        .map(|(art, path, _)| (&art.artist, art.playlist, &art.mix, path));
    let drawings = &restore.backup.drawings;
    let drawings = drawings
        .iter()
        .map(|art| (&art.artist, art.playlist, &art.mix, &art.drawing));
    for (artist, playlist, mix, path) in pictures.chain(drawings) {
        let key = match (artist, playlist, mix) {
            (Some(artist), ..) => format!("artist:{artist}"),
            (_, Some(index), _) => format!("playlist:{}", playlists[index]),
            (.., Some(mix)) => format!("mix:{mix}"),
            _ => continue,
        };
        tx.execute(
            "INSERT INTO artwork_overrides(key,cover) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET cover=excluded.cover",
            params![key, crate::library::encode_path(path)],
        )?;
    }
    if restore.preferences {
        tx.execute(
            "INSERT INTO settings(key,value) VALUES('preferences',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(&restore.restored_preferences())?],
        )?;
    }
    tx.commit()?;
    Ok(warnings)
}

/// Artwork in the size it is shown, as much of it as fits. Everything else in a backup is worth
/// more than the last pictures, so too many do not stop it from being restored.
fn pictures(artwork: &[SavedArtwork], limit: usize) -> Result<Vec<(&SavedArtwork, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut total = 0;
    for art in artwork {
        let image = picture::decode(&art.bytes).context("Invalid backup artwork")?;
        let png = picture::encode_png(&image.thumbnail(512, 512))?;
        total += png.len();
        if total > limit {
            break;
        }
        found.push((art, png));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_much_artwork_is_cut_short_instead_of_refused() {
        let image = image::DynamicImage::new_rgb8(8, 8);
        let bytes = picture::encode_png(&image).unwrap();
        let art = |name: &str| SavedArtwork {
            artist: Some(name.into()),
            playlist: None,
            mix: None,
            bytes: bytes.clone(),
        };
        let artwork = [art("A"), art("B"), art("C")];
        let size = pictures(&artwork, usize::MAX).unwrap()[0].1.len();
        assert_eq!(pictures(&artwork, size * 3).unwrap().len(), 3);
        let some = pictures(&artwork, size * 2).unwrap();
        assert_eq!(some.len(), 2);
        assert_eq!(some[1].0.artist.as_deref(), Some("B"));
        let broken = SavedArtwork {
            bytes: b"no picture".to_vec(),
            ..art("D")
        };
        assert!(pictures(&[broken], usize::MAX).is_err());
    }
}
