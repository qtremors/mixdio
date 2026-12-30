// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Playlists in files of their own.

use super::{Event, Outcome};
use crate::{
    library::Library,
    model::{Snapshot, Song, count_label, warning_suffix},
    playlist_file, scanner,
    settings::{AppPaths, path_starts_with},
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_WARNINGS: usize = 100;

/// Finds the tracks that the entries of a playlist file mean.
struct Finder<'a> {
    snapshot: &'a Snapshot,
    covers: &'a Path,
    by_path: HashMap<&'a Path, &'a Song>,
    /// An album in one file is known by the tracks of its CUE sheet.
    by_album: HashMap<&'a Path, Vec<&'a Arc<Song>>>,
    /// Tracks that are not in the library yet.
    read: HashMap<PathBuf, Song>,
}

impl<'a> Finder<'a> {
    fn new(snapshot: &'a Snapshot, covers: &'a Path) -> Self {
        let songs = &snapshot.songs;
        let mut by_album: HashMap<&Path, Vec<&Arc<Song>>> = HashMap::new();
        for song in songs {
            if let Some(audio) = &song.details.cue_audio_path {
                by_album.entry(audio).or_default().push(song);
            }
        }
        for tracks in by_album.values_mut() {
            tracks.sort_by_key(|song| song.track);
        }
        Self {
            snapshot,
            covers,
            by_path: songs
                .iter()
                .map(|song| (song.path.as_path(), song.as_ref()))
                .collect(),
            by_album,
            read: HashMap::new(),
        }
    }

    fn find(&mut self, entry: playlist_file::PlaylistEntry) -> Result<Vec<Song>, String> {
        let path = entry.path;
        if let Some(tracks) = self.by_album.get(path.as_path()) {
            let track = entry
                .start
                .and_then(|at| playlist_file::track_at(tracks, at));
            return Ok(match track {
                Some(song) => vec![song.as_ref().clone()],
                None => tracks.iter().map(|song| song.as_ref().clone()).collect(),
            });
        }
        if let Some(song) = self.by_path.get(path.as_path()) {
            return Ok(vec![(*song).clone()]);
        }
        let shown = path.display();
        if !scanner::supported(&path) {
            return Err(format!("Unsupported audio format: {shown}"));
        }
        if self.snapshot.preferences.is_path_excluded(&path) {
            return Err(format!("Excluded folder skipped: {shown}"));
        }
        let roots = &self.snapshot.roots;
        if !roots.is_empty() && !roots.iter().any(|root| path_starts_with(&path, root)) {
            return Err(format!("Outside music folders: {shown}"));
        }
        if let Some(song) = self.read.get(&path) {
            return Ok(vec![song.clone()]);
        }
        let song = scanner::read_song(&path, self.covers)
            .map_err(|error| format!("{shown}: {error:#}"))?;
        self.read.insert(path, song.clone());
        Ok(vec![song])
    }
}

pub(super) fn import(path: &Path, library: &mut Library, paths: &AppPaths) -> Result<Outcome> {
    let imported = playlist_file::read(path)?;
    let snapshot = library.full_snapshot()?;
    let mut finder = Finder::new(&snapshot, &paths.covers);
    let mut warnings = imported.warnings;
    let mut suppressed = 0usize;
    let mut songs = Vec::new();
    for entry in imported.entries {
        match finder.find(entry) {
            Ok(found) => songs.extend(found),
            Err(warning) if warnings.len() < MAX_WARNINGS => warnings.push(warning),
            Err(_) => suppressed += 1,
        }
    }
    if suppressed > 0 {
        warnings.push(format!("... and {suppressed} more import warnings"));
    }
    ensure!(
        !songs.is_empty(),
        "No supported music files could be imported"
    );
    library.import_playlist(&imported.name, &songs)?;
    Ok(Outcome::changed(Event::OperationFinished {
        message: format!(
            "Imported {} into {}{}.",
            count_label(songs.len(), "track"),
            imported.name,
            warning_suffix(warnings.len())
        ),
        warnings,
    }))
}

pub(super) fn export(id: i64, path: &Path, relative: bool, library: &Library) -> Result<Outcome> {
    let snapshot = library.full_snapshot()?;
    let playlist = snapshot
        .playlists
        .iter()
        .find(|p| p.id == id)
        .context("Playlist no longer exists")?;
    let by_id: HashMap<_, _> = snapshot.songs.iter().map(|s| (s.id, s.as_ref())).collect();
    let songs: Vec<_> = playlist
        .entries
        .iter()
        .filter_map(|e| by_id.get(&e.song_id).map(|s| (*s).clone()))
        .collect();
    let warnings = playlist_file::write(path, &songs, relative)?;
    Ok(Outcome::answer(Event::OperationFinished {
        message: format!(
            "Exported {} to {}{}.",
            count_label(songs.len(), "track"),
            path.display(),
            warning_suffix(warnings.len())
        ),
        warnings,
    }))
}
