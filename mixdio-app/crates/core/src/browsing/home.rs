// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The shelves of the home page, and figures about the whole library.

use super::{BrowsePage, BrowseRow, GroupStats, build_rows};
use crate::{
    model::{Snapshot, Song},
    queue::Queue,
    settings::Preferences,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    hash::{Hash as _, Hasher as _},
    path::PathBuf,
    sync::Arc,
};

/// A bounded shelf of local collections for the library home page.
#[derive(Clone, Debug)]
pub struct HomeSection {
    pub title: &'static str,
    pub page: BrowsePage,
    pub rows: Vec<BrowseRow>,
}

/// Collections on each shelf of the home page.
pub const SHELF: usize = 20;

/// Shelves for the home page, most personal first. `day` chooses the daily picks, which stay the
/// same until it changes.
pub fn home_sections(snapshot: &Snapshot, day: u64) -> Vec<HomeSection> {
    #[derive(Default)]
    struct Album {
        cover: Option<PathBuf>,
        added: (i64, i64),
        played: Option<i64>,
        plays: u64,
    }
    type Key<'a> = (&'a str, &'a str);
    let mut albums: BTreeMap<Key, Album> = BTreeMap::new();
    for song in &snapshot.songs {
        let album = albums.entry((&song.album, &song.album_artist)).or_default();
        if album.cover.is_none() {
            album.cover.clone_from(&song.cover);
        }
        album.added = album.added.max((song.added_at, song.id));
        album.played = album.played.max(song.last_played);
        album.plays += u64::from(song.play_count);
    }
    /// The first albums by a value, leaving out those without one.
    fn first<'a, T: Ord>(
        albums: &BTreeMap<Key<'a>, Album>,
        value: impl Fn(&Key<'a>, &Album) -> Option<T>,
    ) -> Vec<Key<'a>> {
        let mut found: Vec<_> = albums
            .iter()
            .filter_map(|(key, album)| Some((std::cmp::Reverse(value(key, album)?), *key)))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found.truncate(SHELF);
        found.into_iter().map(|(_, key)| key).collect()
    }
    let played = first(&albums, |_, album| album.played);
    let recent = first(&albums, |_, album| Some(album.added));
    let rotation = first(&albums, |_, album| (album.plays > 0).then_some(album.plays));
    // Something else than what the other shelves already show.
    let picks = first(&albums, |key, _| {
        (!recent.contains(key) && !played.contains(key)).then(|| {
            let mut hasher = std::hash::DefaultHasher::new();
            (day, key).hash(&mut hasher);
            hasher.finish()
        })
    });
    let mut sections: Vec<HomeSection> = Vec::new();
    let mut shown: Vec<Vec<Key>> = Vec::new();
    for (title, page, keys) in [
        ("Jump back in", BrowsePage::RecentlyPlayed, played),
        ("Recently added", BrowsePage::Recent, recent),
        ("Picked for today", BrowsePage::Albums, picks),
        ("In your rotation", BrowsePage::MostPlayed, rotation),
    ] {
        // In a small collection, shelves would repeat each other.
        let mut same = keys.clone();
        same.sort_unstable();
        if keys.is_empty() || shown.contains(&same) {
            continue;
        }
        shown.push(same);
        let rows = keys
            .iter()
            .map(|key| BrowseRow::Group {
                title: key.0.to_owned(),
                subtitle: key.1.to_owned(),
                cover: albums.get(key).and_then(|album| album.cover.clone()),
                page: BrowsePage::Album(key.0.to_owned(), key.1.to_owned()),
                stats: GroupStats::default(),
            })
            .collect();
        sections.push(HomeSection { title, page, rows });
    }
    let build = |page: &BrowsePage| {
        build_rows(
            snapshot,
            page,
            "",
            &Queue::default(),
            &Preferences::default(),
        )
    };
    let mut artists = build(&BrowsePage::Artists);
    artists.sort_by_cached_key(|row| match row {
        BrowseRow::Group { stats, .. } => std::cmp::Reverse((stats.plays, stats.tracks)),
        _ => std::cmp::Reverse((0, 0)),
    });
    for (title, page, mut rows) in [
        ("Your artists", BrowsePage::Artists, artists),
        (
            "Made by you",
            BrowsePage::Playlists,
            build(&BrowsePage::Playlists),
        ),
    ] {
        rows.truncate(SHELF);
        if !rows.is_empty() {
            sections.push(HomeSection { title, page, rows });
        }
    }
    sections
}

/// Days since 1970, to change the daily picks.
fn today() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() / (24 * 60 * 60))
}

/// Library-wide counts and shelves, computed once per snapshot instead of on every frame.
#[derive(Clone, Debug, Default)]
pub struct Overview {
    pub albums: usize,
    pub lossless: usize,
    pub hires: usize,
    pub favorites: usize,
    /// Up to four different covers per playlist, for its collage.
    pub playlist_covers: HashMap<i64, Vec<PathBuf>>,
    /// Tracks and seconds of music in each music folder, in the order of the folders.
    pub folders: Vec<(usize, f64)>,
    pub home: Vec<HomeSection>,
}

impl Overview {
    pub fn new(snapshot: &Snapshot) -> Self {
        let by_id: HashMap<i64, &Arc<Song>> = snapshot.songs.iter().map(|s| (s.id, s)).collect();
        let count = |test: fn(&Song) -> bool| snapshot.songs.iter().filter(|s| test(s)).count();
        Self {
            albums: snapshot
                .songs
                .iter()
                .map(|s| (&s.album, &s.album_artist))
                .collect::<HashSet<_>>()
                .len(),
            lossless: count(Song::is_lossless),
            hires: count(Song::is_hires),
            favorites: count(|song| song.favorite),
            playlist_covers: snapshot
                .playlists
                .iter()
                .map(|playlist| {
                    let mut covers: Vec<&PathBuf> = Vec::with_capacity(4);
                    for entry in &playlist.entries {
                        if let Some(cover) = by_id
                            .get(&entry.song_id)
                            .and_then(|song| song.cover.as_ref())
                            && !covers.contains(&cover)
                        {
                            covers.push(cover);
                            if covers.len() == 4 {
                                break;
                            }
                        }
                    }
                    (playlist.id, covers.into_iter().cloned().collect())
                })
                .collect(),
            folders: snapshot
                .roots
                .iter()
                .map(|root| {
                    let inside = snapshot.songs.iter().filter(|s| s.path.starts_with(root));
                    inside.fold((0, 0.), |(tracks, seconds), song| {
                        (tracks + 1, seconds + song.duration)
                    })
                })
                .collect(),
            home: home_sections(snapshot, today()),
        }
    }
}
