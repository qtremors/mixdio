// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The rows of each page, built without UI state, I/O, or changes to the library.

mod collections;
mod search;

use super::{BrowsePage as Page, BrowseRow as Row};
use crate::{
    model::{Snapshot, Song},
    queue::Queue,
    settings::Preferences,
    smart,
    text::{Words, contains_folded, fold, natural_key},
    views::{PageView, SortKey, ViewKind, sort_songs},
};
use collections::{UNKNOWN_GENRE, album_rows};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

pub use collections::artist_albums;
pub use search::search_rank;

/// Rows of a page that match a query, in the order chosen for that kind of page.
pub fn build_rows(
    snapshot: &Snapshot,
    page: &Page,
    query: &str,
    queue: &Queue,
    preferences: &Preferences,
) -> Vec<Row> {
    let view = ViewKind::of(page).map_or_else(
        || ViewKind::Songs.default_view(),
        |kind| preferences.view(kind),
    );
    let request = Request {
        snapshot,
        songs: &snapshot.songs,
        preferences,
        view,
        folded: fold(query.trim()),
        sought: Sought::new(query),
    };
    match page {
        Page::FolderBrowser => request.roots(),
        Page::Folder(folder) => request.folder(folder),
        Page::Albums => album_rows(&snapshot.songs, &request.folded, view),
        Page::Artists => request.artists(view),
        Page::Genres => request.genres(view),
        Page::Playlists => request.playlists(view),
        Page::Playlist(id) => request.playlist(*id),
        Page::SmartPlaylist(id) => request.mix(id),
        Page::Search => request.search(query),
        Page::Queue => request.queue(queue),
        Page::Issue(issue) => {
            let mut found = issue.find(&snapshot.songs);
            found.retain(|song| request.sought.finds(song));
            reorder(&mut found, view);
            tracks(found)
        }
        Page::Home
        | Page::Listening
        | Page::CheckUp
        | Page::Folders
        | Page::Settings
        | Page::Lyrics
        | Page::Metadata(_)
        | Page::BatchMetadata(_)
        | Page::LyricsEditor(_) => Vec::new(),
        Page::Library | Page::Recent => request.songs(|_| true),
        Page::Favorites => request.songs(|song| song.favorite),
        Page::MostPlayed => request.songs(|song| song.play_count > 0),
        Page::RecentlyPlayed => request.songs(|song| song.last_played.is_some()),
        Page::Album(album, artist) => request.album(album, artist),
        Page::Artist(artist) => request.songs(|song| song.has_artist(artist)),
        Page::Genre(genre) => request.songs(|song| {
            let genres = song.split_genres();
            (genre == UNKNOWN_GENRE && genres.is_empty())
                || genres.iter().any(|g| g.eq_ignore_ascii_case(genre))
        }),
    }
}

fn tracks(songs: Vec<Arc<Song>>) -> Vec<Row> {
    songs.into_iter().map(Row::song).collect()
}

/// What a page is built from.
struct Request<'a> {
    snapshot: &'a Snapshot,
    songs: &'a [Arc<Song>],
    preferences: &'a Preferences,
    view: PageView,
    /// The query, to compare names with.
    folded: String,
    /// The query, to look for in tracks.
    sought: Sought,
}

/// What a filter lets through: tracks with its words, or that follow its rules, such as
/// `genre:jazz`.
struct Sought {
    words: Words,
    rules: Option<smart::Query>,
}

impl Sought {
    fn new(query: &str) -> Self {
        Self {
            words: Words::new(query),
            rules: Some(smart::Query::parse(query)).filter(smart::Query::has_rules),
        }
    }

    fn finds(&self, song: &Song) -> bool {
        song.matches_words(&self.words)
            || self.rules.as_ref().is_some_and(|rules| rules.matches(song))
    }
}

impl<'a> Request<'a> {
    fn by_id(&self) -> HashMap<i64, &'a Arc<Song>> {
        self.songs.iter().map(|song| (song.id, song)).collect()
    }

    fn names(&self, name: &str) -> bool {
        contains_folded(name, &self.folded)
    }

    /// Artwork chosen for a collection, or else what its tracks have.
    fn cover(&self, key: &str, own: Option<PathBuf>) -> Option<PathBuf> {
        self.snapshot.artwork.get(key).cloned().or(own)
    }

    /// Tracks that belong to the page, in its order.
    fn songs(&self, belongs: impl Fn(&Song) -> bool) -> Vec<Row> {
        let mut selected = self.selected(belongs);
        sort_songs(&mut selected, self.view.sort, self.view.descending);
        tracks(selected)
    }

    fn selected(&self, belongs: impl Fn(&Song) -> bool) -> Vec<Arc<Song>> {
        self.songs
            .iter()
            .filter(|song| belongs(song) && self.sought.finds(song))
            .cloned()
            .collect()
    }

    fn album(&self, album: &str, artist: &str) -> Vec<Row> {
        let belongs = |song: &Song| song.album == album && song.album_artist == artist;
        if self.view.sort != SortKey::Default {
            return self.songs(belongs);
        }
        let mut selected = self.selected(belongs);
        selected.sort_by_cached_key(|song| {
            (
                song.disc.unwrap_or(1),
                song.track.unwrap_or(0),
                natural_key(&song.title),
            )
        });
        if self.view.descending {
            selected.reverse();
        }
        tracks(selected)
    }

    fn playlist(&self, id: i64) -> Vec<Row> {
        let by_id = self.by_id();
        let Some(pl) = self.snapshot.playlists.iter().find(|pl| pl.id == id) else {
            return Vec::new();
        };
        let mut entries: Vec<_> = pl
            .entries
            .iter()
            .filter_map(|entry| Some((entry.id, *by_id.get(&entry.song_id)?)))
            .filter(|(_, song)| self.sought.finds(song))
            .collect();
        match self.view.sort {
            SortKey::Default if self.view.descending => entries.reverse(),
            SortKey::Default => {}
            _ => {
                // A playlist can hold a track twice, so sort tracks and match entries up.
                let mut songs: Vec<_> = entries.iter().map(|(_, song)| Arc::clone(song)).collect();
                songs.sort_unstable_by_key(|song| song.id);
                songs.dedup_by_key(|song| song.id);
                sort_songs(&mut songs, self.view.sort, self.view.descending);
                let place: HashMap<i64, usize> = songs
                    .iter()
                    .enumerate()
                    .map(|(place, song)| (song.id, place))
                    .collect();
                entries.sort_by_key(|(_, song)| place[&song.id]);
            }
        }
        entries
            .into_iter()
            .map(|(entry, song)| Row::Song {
                song: Arc::clone(song),
                entry: Some(entry),
                queue_index: None,
            })
            .collect()
    }

    fn mix(&self, id: &str) -> Vec<Row> {
        let all = smart::all_smart_playlists(&self.preferences.smart_playlists);
        let Some(mix) = all.iter().find(|mix| mix.id == id) else {
            return Vec::new();
        };
        let query = smart::Query::parse(&mix.query);
        let mut selected = query.select(self.songs);
        selected.retain(|song| self.sought.finds(song));
        if self.view.sort == SortKey::Default && !query.is_ordered() {
            sort_songs(&mut selected, SortKey::Title, self.view.descending);
        } else {
            reorder(&mut selected, self.view);
        }
        tracks(selected)
    }

    fn queue(&self, queue: &Queue) -> Vec<Row> {
        queue
            .ordered()
            .into_iter()
            .enumerate()
            .filter(|(_, song)| self.sought.finds(song))
            .map(|(index, song)| Row::Song {
                song,
                entry: None,
                queue_index: Some(index),
            })
            .collect()
    }
}

/// Apply a chosen order to tracks that already have one of their own.
fn reorder(songs: &mut [Arc<Song>], view: PageView) {
    match view.sort {
        SortKey::Default if view.descending => songs.reverse(),
        SortKey::Default => {}
        key => sort_songs(songs, key, view.descending),
    }
}
