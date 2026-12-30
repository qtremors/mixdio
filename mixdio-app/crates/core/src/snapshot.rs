// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Incremental library snapshots. Reading every track back after a favorite or a volume change is
//! far more work than the change itself, so each command names what it touched.

use crate::{
    browsing::Overview,
    library::Library,
    model::{Snapshot, Song},
};
use anyhow::Result;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// The part of the library a command may have changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Listening history or favorites of these tracks.
    Songs(Vec<i64>),
    /// Playlists, artwork overrides, or roots, but no tracks.
    Curation,
    Preferences,
    Everything,
}

/// Read a complete snapshot and prepare its derived data.
pub fn load(library: &Library) -> Result<Snapshot> {
    let mut snapshot = library.snapshot()?;
    snapshot.overview = Overview::new(&snapshot);
    Ok(snapshot)
}

/// Bring a snapshot up to date, sharing every unchanged track with the previous one.
pub fn refresh(library: &Library, previous: &Snapshot, change: &Change) -> Result<Snapshot> {
    match change {
        Change::Songs(ids) => {
            let ids: HashSet<_> = ids.iter().copied().collect();
            let mut next = previous.clone();
            let mut favorites_delta = 0isize;
            let mut plays_changed = false;
            for song in &mut next.songs {
                if ids.contains(&song.id) {
                    let Some(updated) = library.get_listed_song(song.id)? else {
                        return refresh(library, previous, &Change::Everything);
                    };
                    if song.favorite != updated.favorite {
                        favorites_delta += if updated.favorite { 1 } else { -1 };
                    }
                    if song.play_count != updated.play_count
                        || song.last_played != updated.last_played
                    {
                        plays_changed = true;
                    }
                    *song = updated;
                }
            }
            let mut overview = previous.overview.clone();
            overview.refresh_songs(&next, favorites_delta, plays_changed);
            next.overview = overview;
            Ok(next)
        }
        Change::Curation => {
            let mut next = library.snapshot_with(previous.songs.clone())?;
            let roots_changed = next.roots != previous.roots;
            let artwork_changed = next.artwork != previous.artwork;
            let mut overview = previous.overview.clone();
            overview.refresh_curation(&next, roots_changed, artwork_changed);
            next.overview = overview;
            Ok(next)
        }
        Change::Preferences => {
            let preferences = library.preferences()?;
            if !preferences.same_filter(&previous.preferences) {
                return refresh(library, previous, &Change::Everything);
            }
            // Counts and shelves do not depend on preferences.
            Ok(Snapshot {
                preferences,
                ..previous.clone()
            })
        }
        Change::Everything => {
            let mut next = library.snapshot()?;
            let known: HashMap<i64, &Arc<Song>> =
                previous.songs.iter().map(|song| (song.id, song)).collect();
            for song in &mut next.songs {
                if let Some(same) = known.get(&song.id).filter(|old| ***old == *song) {
                    *song = Arc::clone(same);
                }
            }
            next.overview = Overview::new(&next);
            Ok(next)
        }
    }
}
