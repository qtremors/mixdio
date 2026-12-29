// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Orders that a query can ask for with `sort:`.

use super::DAY;
use crate::{model::Song, text::natural_key};
use std::{cmp::Reverse, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Title,
    Artist,
    Album,
    Year,
    Added,
    LastPlayed,
    Plays,
    Duration,
    Random,
}

impl Order {
    /// The order called this after `sort:`.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "title" => Self::Title,
            "artist" => Self::Artist,
            "album" => Self::Album,
            "year" => Self::Year,
            "added" => Self::Added,
            "lastplayed" => Self::LastPlayed,
            "plays" => Self::Plays,
            "duration" => Self::Duration,
            "random" => Self::Random,
            _ => return None,
        })
    }

    /// Newest, longest, and most played come first; names run from A to Z.
    pub fn sort(self, songs: &mut [Arc<Song>], now: i64) {
        match self {
            Self::Title => songs.sort_by_cached_key(|s| natural_key(&s.title)),
            Self::Artist => songs.sort_by_cached_key(|s| {
                (
                    natural_key(&s.artist),
                    natural_key(&s.album),
                    s.disc,
                    s.track,
                )
            }),
            Self::Album => songs.sort_by_cached_key(|s| {
                (
                    natural_key(&s.album),
                    natural_key(&s.album_artist),
                    s.disc,
                    s.track,
                )
            }),
            Self::Year => songs.sort_by_key(|s| Reverse(s.year)),
            Self::Added => songs.sort_by_key(|s| Reverse((s.added_at, s.id))),
            Self::LastPlayed => songs.sort_by_key(|s| Reverse(s.last_played)),
            Self::Plays => songs.sort_by_key(|s| Reverse(s.play_count)),
            Self::Duration => songs.sort_by(|a, b| b.duration.total_cmp(&a.duration)),
            // Pages rebuild often, so the order holds for a day instead of changing under the
            // listener.
            Self::Random => songs.sort_by_cached_key(|s| scramble(s.id, now.div_euclid(DAY))),
        }
    }
}

/// Mix a song and a day into an evenly spread number (the SplitMix64 finalizer).
fn scramble(id: i64, day: i64) -> u64 {
    let mut value = (id as u64)
        .wrapping_add((day as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15))
        .wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}
