// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What pages list: tracks, collections, and the headings between them.

mod home;
mod rows;

use crate::{model::Song, views::SortKey};
use std::{path::PathBuf, sync::Arc};

pub use home::{HomeSection, Overview, SHELF, home_sections};
pub use rows::{artist_albums, build_rows, search_rank};

/// Navigation targets shared by browsing state and desktop presentation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BrowsePage {
    Home,
    Library,
    Albums,
    Artists,
    Genres,
    Genre(String),
    Playlists,
    Search,
    Settings,
    Lyrics,
    Favorites,
    Recent,
    MostPlayed,
    RecentlyPlayed,
    Metadata(i64),
    BatchMetadata(Vec<i64>),
    LyricsEditor(i64),
    Playlist(i64),
    SmartPlaylist(String),
    Album(String, String),
    Artist(String),
    Queue,
    Folders,
    FolderBrowser,
    Folder(PathBuf),
    Listening,
    CheckUp,
    Issue(crate::checkup::Issue),
}

#[derive(Clone, Debug)]
pub enum BrowseRow {
    Song {
        song: Arc<Song>,
        entry: Option<i64>,
        queue_index: Option<usize>,
    },
    Group {
        title: String,
        subtitle: String,
        cover: Option<PathBuf>,
        page: BrowsePage,
        stats: GroupStats,
    },
    /// Title of the entries that follow, such as a disc or a kind of search result.
    Heading(String),
}

/// Totals of a collection, for ordering and for the columns of a collection list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupStats {
    pub tracks: usize,
    /// Distinct albums. Counted for artists, genres, and folders only.
    pub albums: usize,
    pub duration: f64,
    pub plays: u64,
    pub size: u64,
    /// Most recent addition and play.
    pub added: i64,
    pub last_played: Option<i64>,
    /// Latest release year, and the first genre found.
    pub year: Option<u32>,
    pub genre: String,
}

impl GroupStats {
    fn add(&mut self, song: &Song) {
        self.tracks += 1;
        self.duration += song.duration;
        self.plays += u64::from(song.play_count);
        self.size += song.details.file_size;
        self.added = self.added.max(song.added_at);
        self.last_played = self.last_played.max(song.last_played);
        self.year = self.year.max(song.year);
        if self.genre.is_empty() && !song.genre.is_empty() {
            self.genre.clone_from(&song.genre);
        }
    }
}

impl BrowseRow {
    fn song(song: Arc<Song>) -> Self {
        Self::Song {
            song,
            entry: None,
            queue_index: None,
        }
    }
}

/// Title the discs of an album in its own order, and the kinds of search results.
pub fn add_headings(rows: Vec<BrowseRow>, page: &BrowsePage, sort: SortKey) -> Vec<BrowseRow> {
    let discs = matches!(page, BrowsePage::Album(..)) && sort == SortKey::Default;
    let heading = |row: &BrowseRow| -> Option<String> {
        match (page, row) {
            (BrowsePage::Search, BrowseRow::Song { .. }) => Some("Songs".into()),
            (BrowsePage::Search, BrowseRow::Group { page, .. }) => Some(
                match page {
                    BrowsePage::Artist(_) => "Artists",
                    BrowsePage::Album(..) => "Albums",
                    BrowsePage::Playlist(_) => "Playlists",
                    _ => "Genres",
                }
                .into(),
            ),
            (_, BrowseRow::Song { song, .. }) if discs => {
                Some(format!("Disc {}", song.disc.unwrap_or(1)))
            }
            _ => None,
        }
    };
    let titles: Vec<_> = rows.iter().map(heading).collect();
    // One disc needs no title.
    if titles.iter().all(Option::is_none) || (discs && titles.windows(2).all(|w| w[0] == w[1])) {
        return rows;
    }
    let mut last = None;
    let mut titled = Vec::with_capacity(rows.len() + 5);
    for (row, title) in rows.into_iter().zip(titles) {
        if title != last {
            titled.extend(title.clone().map(BrowseRow::Heading));
            last = title;
        }
        titled.push(row);
    }
    titled
}

/// Page of the first artist credited on a track. Tags can name several.
pub fn artist_page(song: &Song) -> BrowsePage {
    BrowsePage::Artist(song.split_artists().swap_remove(0))
}

/// Tracks in visible order, preserving duplicate playlist and queue entries.
pub fn visible_songs(rows: &[BrowseRow]) -> Vec<Arc<Song>> {
    rows.iter()
        .filter_map(|row| match row {
            BrowseRow::Song { song, .. } => Some(Arc::clone(song)),
            _ => None,
        })
        .collect()
}

/// Map a mixed result row to its position in the playable tracks.
pub fn song_index(rows: &[BrowseRow], index: usize) -> Option<usize> {
    matches!(rows.get(index), Some(BrowseRow::Song { .. })).then(|| {
        rows[..index]
            .iter()
            .filter(|row| matches!(row, BrowseRow::Song { .. }))
            .count()
    })
}
