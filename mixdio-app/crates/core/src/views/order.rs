// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Everything a page can be ordered by.

use serde::{Deserialize, Serialize};

/// Everything a page can be ordered by. Each kind of page offers the keys that make sense for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortKey {
    /// The page's own order, such as a playlist's or an album's.
    #[default]
    Default,
    Title,
    Artist,
    AlbumArtist,
    Album,
    Genre,
    Composer,
    Year,
    Duration,
    Added,
    LastPlayed,
    Plays,
    Favorite,
    Quality,
    Bitrate,
    Format,
    Size,
    Path,
    Tracks,
    Albums,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default order",
            Self::Title => "Title",
            Self::Artist => "Artist",
            Self::AlbumArtist => "Album artist",
            Self::Album => "Album",
            Self::Genre => "Genre",
            Self::Composer => "Composer",
            Self::Year => "Year",
            Self::Duration => "Length",
            Self::Added => "Date added",
            Self::LastPlayed => "Last played",
            Self::Plays => "Play count",
            Self::Favorite => "Favorites",
            Self::Quality => "Sound quality",
            Self::Bitrate => "Bitrate",
            Self::Format => "File format",
            Self::Size => "File size",
            Self::Path => "File location",
            Self::Tracks => "Number of tracks",
            Self::Albums => "Number of albums",
        }
    }

    fn is_text(self) -> bool {
        matches!(
            self,
            Self::Title
                | Self::Artist
                | Self::AlbumArtist
                | Self::Album
                | Self::Genre
                | Self::Composer
                | Self::Format
                | Self::Path
        )
    }

    /// The direction people usually want first: names from A, everything else from the top.
    pub fn starts_descending(self) -> bool {
        !self.is_text() && self != Self::Default
    }

    /// What ascending and descending mean for this key, in that order.
    pub fn directions(self) -> (&'static str, &'static str) {
        match self {
            Self::Default => ("Normal", "Reversed"),
            Self::Year | Self::Added => ("Oldest first", "Newest first"),
            Self::LastPlayed => ("Longest ago first", "Most recent first"),
            Self::Duration => ("Shortest first", "Longest first"),
            Self::Size => ("Smallest first", "Largest first"),
            Self::Plays => ("Least played first", "Most played first"),
            Self::Tracks | Self::Albums => ("Fewest first", "Most first"),
            Self::Quality | Self::Bitrate => ("Lowest first", "Highest first"),
            Self::Favorite => ("Favorites last", "Favorites first"),
            _ => ("A to Z", "Z to A"),
        }
    }
}
