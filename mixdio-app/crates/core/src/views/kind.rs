// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Pages that share a layout and order, and the orders each of them offers.

use super::{Layout, PageView, SortKey};
use crate::browsing::BrowsePage;
use serde::{Deserialize, Serialize};

const SONG_KEYS: [SortKey; 18] = [
    SortKey::Default,
    SortKey::Title,
    SortKey::Artist,
    SortKey::Album,
    SortKey::AlbumArtist,
    SortKey::Genre,
    SortKey::Composer,
    SortKey::Year,
    SortKey::Duration,
    SortKey::Added,
    SortKey::LastPlayed,
    SortKey::Plays,
    SortKey::Favorite,
    SortKey::Quality,
    SortKey::Bitrate,
    SortKey::Format,
    SortKey::Size,
    SortKey::Path,
];

const ALBUM_KEYS: [SortKey; 10] = [
    SortKey::Title,
    SortKey::Artist,
    SortKey::Genre,
    SortKey::Year,
    SortKey::Added,
    SortKey::LastPlayed,
    SortKey::Plays,
    SortKey::Tracks,
    SortKey::Duration,
    SortKey::Size,
];

const GROUP_KEYS: [SortKey; 8] = [
    SortKey::Title,
    SortKey::Albums,
    SortKey::Tracks,
    SortKey::Duration,
    SortKey::Plays,
    SortKey::LastPlayed,
    SortKey::Added,
    SortKey::Size,
];

const PLAYLIST_KEYS: [SortKey; 8] = [
    SortKey::Default,
    SortKey::Title,
    SortKey::Tracks,
    SortKey::Duration,
    SortKey::Plays,
    SortKey::LastPlayed,
    SortKey::Added,
    SortKey::Size,
];

/// Pages that share a layout and order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ViewKind {
    Songs,
    Favorites,
    Recent,
    MostPlayed,
    RecentlyPlayed,
    Albums,
    Album,
    Artists,
    ArtistAlbums,
    ArtistSongs,
    Genres,
    Genre,
    Playlists,
    Playlist,
    SmartMix,
    Queue,
    Search,
    Folders,
    Folder,
    CheckUp,
}

impl ViewKind {
    pub const ALL: [Self; 20] = [
        Self::Songs,
        Self::Favorites,
        Self::Recent,
        Self::MostPlayed,
        Self::RecentlyPlayed,
        Self::Albums,
        Self::Album,
        Self::Artists,
        Self::ArtistAlbums,
        Self::ArtistSongs,
        Self::Genres,
        Self::Genre,
        Self::Playlists,
        Self::Playlist,
        Self::SmartMix,
        Self::Queue,
        Self::Search,
        Self::Folders,
        Self::Folder,
        Self::CheckUp,
    ];

    /// The kind of a page, or `None` when it does not list music. An artist's page has two:
    /// this returns the songs, and [`ViewKind::ArtistAlbums`] covers the albums tab.
    pub fn of(page: &BrowsePage) -> Option<Self> {
        Some(match page {
            BrowsePage::Library => Self::Songs,
            BrowsePage::Favorites => Self::Favorites,
            BrowsePage::Recent => Self::Recent,
            BrowsePage::MostPlayed => Self::MostPlayed,
            BrowsePage::RecentlyPlayed => Self::RecentlyPlayed,
            BrowsePage::Albums => Self::Albums,
            BrowsePage::Album(..) => Self::Album,
            BrowsePage::Artists => Self::Artists,
            BrowsePage::Artist(_) => Self::ArtistSongs,
            BrowsePage::Genres => Self::Genres,
            BrowsePage::Genre(_) => Self::Genre,
            BrowsePage::Playlists => Self::Playlists,
            BrowsePage::Playlist(_) => Self::Playlist,
            BrowsePage::SmartPlaylist(_) => Self::SmartMix,
            BrowsePage::Queue => Self::Queue,
            BrowsePage::Search => Self::Search,
            BrowsePage::FolderBrowser => Self::Folders,
            BrowsePage::Folder(_) => Self::Folder,
            BrowsePage::Issue(_) => Self::CheckUp,
            _ => return None,
        })
    }

    /// Whether every entry is a collection rather than a track.
    pub fn lists_collections(self) -> bool {
        matches!(
            self,
            Self::Albums
                | Self::Artists
                | Self::ArtistAlbums
                | Self::Genres
                | Self::Playlists
                | Self::Folders
        )
    }

    pub fn sorts(self) -> &'static [SortKey] {
        match self {
            Self::Albums | Self::ArtistAlbums => &ALBUM_KEYS,
            Self::Artists | Self::Genres | Self::Folders => &GROUP_KEYS,
            Self::Playlists => &PLAYLIST_KEYS,
            // The queue plays in the order it is shown.
            Self::Queue => &[],
            Self::Album | Self::Playlist | Self::SmartMix | Self::Search | Self::CheckUp => {
                &SONG_KEYS
            }
            _ => &SONG_KEYS[1..],
        }
    }

    /// What the two directions of an order are called on this page.
    pub fn directions(self, key: SortKey) -> (&'static str, &'static str) {
        match (self, key) {
            (Self::Playlists, SortKey::Default) => SortKey::Added.directions(),
            _ => key.directions(),
        }
    }

    /// A page's own order has a name people recognise.
    pub fn sort_label(self, key: SortKey) -> &'static str {
        match (self, key) {
            (Self::Album, SortKey::Default) => "Album order",
            (Self::Playlist, SortKey::Default) => "Playlist order",
            (Self::SmartMix, SortKey::Default) => "Mix order",
            (Self::Search, SortKey::Default) => "Best match",
            (Self::CheckUp, SortKey::Default) => "Grouped",
            (Self::Playlists, SortKey::Default) => "Date created",
            (Self::Artists | Self::Genres | Self::Playlists | Self::Folders, SortKey::Title) => {
                "Name"
            }
            _ => key.label(),
        }
    }

    pub fn default_view(self) -> PageView {
        let (layout, sort) = match self {
            Self::Albums | Self::Artists | Self::ArtistAlbums | Self::Genres => {
                (Layout::Grid, SortKey::Title)
            }
            Self::Playlists => (Layout::Grid, SortKey::Default),
            Self::Recent => (Layout::List, SortKey::Added),
            Self::MostPlayed => (Layout::List, SortKey::Plays),
            Self::RecentlyPlayed => (Layout::List, SortKey::LastPlayed),
            Self::Album
            | Self::Playlist
            | Self::SmartMix
            | Self::Search
            | Self::Queue
            | Self::CheckUp => (Layout::List, SortKey::Default),
            _ => (Layout::List, SortKey::Title),
        };
        PageView {
            layout,
            sort,
            descending: sort.starts_descending(),
        }
    }
}
