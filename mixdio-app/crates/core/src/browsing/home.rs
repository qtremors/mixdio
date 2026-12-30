// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The shelves of the home page, and figures about the whole library.

use super::{BrowsePage, BrowseRow, GroupStats, build_rows};
use crate::{
    collage::MOST,
    drawing::Drawing,
    model::{Snapshot, Song, count_label},
    queue::Queue,
    settings::{Preferences, path_starts_with},
    text::{StableHasher, natural_key},
};
use std::{
    cmp::Reverse,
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
            .filter_map(|(key, album)| Some((Reverse(value(key, album)?), *key)))
            .collect();
        let cmp = |a: &(Reverse<T>, Key<'a>), b: &(Reverse<T>, Key<'a>)| {
            a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1))
        };
        if found.len() > SHELF {
            found.select_nth_unstable_by(SHELF - 1, cmp);
            found.truncate(SHELF);
        }
        found.sort_by(cmp);
        found.into_iter().map(|(_, key)| key).collect()
    }
    let played = first(&albums, |_, album| album.played);
    let recent = first(&albums, |_, album| Some(album.added));
    let rotation = first(&albums, |_, album| (album.plays > 0).then_some(album.plays));
    // Something else than what the other shelves already show.
    let picks = first(&albums, |key, _| {
        (!recent.contains(key) && !played.contains(key)).then(|| {
            let mut hasher = StableHasher::new();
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
        ("Most played", BrowsePage::MostPlayed, rotation),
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
                cover: albums
                    .get(key)
                    .and_then(|album| album.cover.clone())
                    .or_else(|| Some(Drawing::for_album(key.1, key.0).path())),
                page: BrowsePage::Album(key.0.to_owned(), key.1.to_owned()),
                stats: GroupStats::default(),
            })
            .collect();
        sections.push(HomeSection { title, page, rows });
    }
    let artists = top_artists(snapshot);
    if !artists.is_empty() {
        sections.push(HomeSection {
            title: "Top artists",
            page: BrowsePage::Artists,
            rows: artists,
        });
    }
    let playlists = playlist_shelf(snapshot);
    if !playlists.is_empty() {
        sections.push(HomeSection {
            title: "Playlists",
            page: BrowsePage::Playlists,
            rows: playlists,
        });
    }
    sections
}

fn top_artists(snapshot: &Snapshot) -> Vec<BrowseRow> {
    if snapshot.songs.is_empty() {
        return Vec::new();
    }
    struct Tally {
        name: String,
        plays: u64,
        tracks: usize,
        cover: Option<PathBuf>,
    }
    let mut artists: Vec<Tally> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut tags: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for song in &snapshot.songs {
        let tag = (song.artist.as_str(), song.album_artist.as_str());
        let indices = tags.entry(tag).or_insert_with(|| {
            song.split_artists()
                .into_iter()
                .map(|name| {
                    *places.entry(name).or_insert_with_key(|name| {
                        artists.push(Tally {
                            name: name.clone(),
                            plays: 0,
                            tracks: 0,
                            cover: None,
                        });
                        artists.len() - 1
                    })
                })
                .collect()
        });
        let plays = u64::from(song.play_count);
        for &index in indices.iter() {
            let entry = &mut artists[index];
            entry.plays += plays;
            entry.tracks += 1;
            if entry.cover.is_none() {
                entry.cover.clone_from(&song.cover);
            }
        }
    }
    let mut ranked: Vec<_> = artists
        .into_iter()
        .map(|tally| {
            (
                Reverse((tally.plays, tally.tracks)),
                natural_key(&tally.name),
                tally,
            )
        })
        .collect();
    let cmp = |a: &(Reverse<(u64, usize)>, String, Tally),
               b: &(Reverse<(u64, usize)>, String, Tally)| {
        a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1))
    };
    if ranked.len() > SHELF {
        ranked.select_nth_unstable_by(SHELF - 1, cmp);
        ranked.truncate(SHELF);
    }
    ranked.sort_by(cmp);
    ranked
        .into_iter()
        .map(|(_, _, tally)| {
            let cover = snapshot
                .artwork
                .get(&format!("artist:{}", tally.name))
                .cloned()
                .or(tally.cover);
            BrowseRow::Group {
                subtitle: count_label(tally.tracks, "track"),
                cover,
                page: BrowsePage::Artist(tally.name.clone()),
                title: tally.name,
                stats: GroupStats {
                    tracks: tally.tracks,
                    plays: tally.plays,
                    ..GroupStats::default()
                },
            }
        })
        .collect()
}

fn playlist_shelf(snapshot: &Snapshot) -> Vec<BrowseRow> {
    if snapshot.playlists.is_empty() {
        return Vec::new();
    }
    let mut rows = build_rows(
        snapshot,
        &BrowsePage::Playlists,
        "",
        &Queue::default(),
        &Preferences::default(),
    );
    rows.truncate(SHELF);
    rows
}

fn compute_playlist_covers(snapshot: &Snapshot) -> HashMap<i64, Vec<PathBuf>> {
    if snapshot.playlists.is_empty() {
        return HashMap::new();
    }
    let has_entries = snapshot.playlists.iter().any(|p| !p.entries.is_empty());
    let by_id: HashMap<i64, &Arc<Song>> = if has_entries {
        snapshot.songs.iter().map(|s| (s.id, s)).collect()
    } else {
        HashMap::new()
    };
    snapshot
        .playlists
        .iter()
        .map(|playlist| {
            let mut covers: Vec<&PathBuf> = Vec::new();
            for entry in &playlist.entries {
                if let Some(cover) = by_id
                    .get(&entry.song_id)
                    .and_then(|song| song.cover.as_ref())
                    && !covers.contains(&cover)
                {
                    covers.push(cover);
                    if covers.len() == MOST {
                        break;
                    }
                }
            }
            (playlist.id, covers.into_iter().cloned().collect())
        })
        .collect()
}

fn compute_folders(snapshot: &Snapshot) -> Vec<(usize, f64)> {
    if snapshot.roots.is_empty() {
        return Vec::new();
    }
    let mut folders = vec![(0usize, 0.0f64); snapshot.roots.len()];
    for song in &snapshot.songs {
        for (slot, root) in folders.iter_mut().zip(&snapshot.roots) {
            if path_starts_with(&song.path, root) {
                slot.0 += 1;
                slot.1 += song.duration;
            }
        }
    }
    folders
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
    pub artists: usize,
    /// Seconds of music, and bytes of its files.
    pub duration: f64,
    pub size: u64,
    pub lossless: usize,
    pub hires: usize,
    pub favorites: usize,
    /// The different covers in each playlist, as far as a collage may need them.
    pub playlist_covers: HashMap<i64, Vec<PathBuf>>,
    /// Tracks and seconds of music in each music folder, in the order of the folders.
    pub folders: Vec<(usize, f64)>,
    pub home: Vec<HomeSection>,
}

impl Overview {
    pub fn new(snapshot: &Snapshot) -> Self {
        let mut albums = HashSet::new();
        let mut credits = HashSet::new();
        let mut duration = 0.;
        let mut size = 0;
        let mut lossless = 0usize;
        let mut hires = 0usize;
        let mut favorites = 0usize;
        let mut folders = vec![(0usize, 0.0f64); snapshot.roots.len()];
        for song in &snapshot.songs {
            albums.insert((&song.album, &song.album_artist));
            credits.insert((&song.artist, &song.album_artist));
            duration += song.duration;
            size += song.details.file_size;
            if song.is_lossless() {
                lossless += 1;
            }
            if song.is_hires() {
                hires += 1;
            }
            if song.favorite {
                favorites += 1;
            }
            for (slot, root) in folders.iter_mut().zip(&snapshot.roots) {
                if path_starts_with(&song.path, root) {
                    slot.0 += 1;
                    slot.1 += song.duration;
                }
            }
        }
        // Many tracks share their credits, so names are taken apart only once.
        let artists: HashSet<_> = credits
            .into_iter()
            .flat_map(|(artist, album_artist)| crate::model::credited(artist, album_artist))
            .map(|name| name.to_ascii_lowercase())
            .collect();
        Self {
            albums: albums.len(),
            artists: artists.len(),
            duration,
            size,
            lossless,
            hires,
            favorites,
            playlist_covers: compute_playlist_covers(snapshot),
            folders,
            home: home_sections(snapshot, today()),
        }
    }

    /// Incrementally update overview fields after favorite or play-count updates on a few tracks.
    pub(crate) fn refresh_songs(
        &mut self,
        snapshot: &Snapshot,
        favorites_delta: isize,
        plays_changed: bool,
    ) {
        self.favorites = self.favorites.saturating_add_signed(favorites_delta);
        if plays_changed {
            self.home = home_sections(snapshot, today());
        }
    }

    /// Incrementally update overview fields after playlist, artwork, or root curation changes.
    pub(crate) fn refresh_curation(
        &mut self,
        snapshot: &Snapshot,
        roots_changed: bool,
        artwork_changed: bool,
    ) {
        self.playlist_covers = compute_playlist_covers(snapshot);
        if roots_changed {
            self.folders = compute_folders(snapshot);
        }
        if artwork_changed {
            self.home = home_sections(snapshot, today());
            return;
        }
        self.home
            .retain(|section| section.page != BrowsePage::Playlists);
        let rows = playlist_shelf(snapshot);
        if !rows.is_empty() {
            self.home.push(HomeSection {
                title: "Playlists",
                page: BrowsePage::Playlists,
                rows,
            });
        }
    }
}
