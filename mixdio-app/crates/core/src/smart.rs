// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Offline Smart Playlists and structured audiophile query evaluation.

mod query;

use crate::model::Song;
use serde::{Deserialize, Serialize};

pub use query::Query;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartPlaylist {
    pub id: String,
    pub name: String,
    pub query: String,
    pub builtin: bool,
}

/// Curated offline audiophile smart mixes available out of the box.
pub fn builtin_smart_playlists() -> Vec<SmartPlaylist> {
    vec![
        SmartPlaylist {
            id: "builtin:daily".into(),
            name: "Daily Mix".into(),
            query: "duration>=60 duration<15m sort:random limit:50".into(),
            builtin: true,
        },
        SmartPlaylist {
            id: "builtin:forgotten".into(),
            name: "Forgotten Favorites".into(),
            query: "favorite:true OR plays>=5 lastplayed>60d sort:lastplayed".into(),
            builtin: true,
        },
        SmartPlaylist {
            id: "builtin:hires".into(),
            name: "Hi-Res Audio".into(),
            query: "hires:true".into(),
            builtin: true,
        },
        SmartPlaylist {
            id: "builtin:lossless".into(),
            name: "Lossless Archive".into(),
            query: "lossless:true".into(),
            builtin: true,
        },
        SmartPlaylist {
            id: "builtin:unplayed".into(),
            name: "Unplayed".into(),
            query: "unplayed:true".into(),
            builtin: true,
        },
        SmartPlaylist {
            id: "builtin:missing-rg".into(),
            name: "Needs ReplayGain".into(),
            query: "rg:missing".into(),
            builtin: true,
        },
    ]
}

/// What a built-in mix holds, in plain words. Mixes made by hand are described by their query.
pub fn builtin_description(id: &str) -> Option<&'static str> {
    Some(match id {
        "builtin:daily" => "50 tracks chosen at random",
        "builtin:forgotten" => "Liked or often played, but not for two months",
        "builtin:hires" => "More than CD quality",
        "builtin:lossless" => "FLAC, ALAC, WAV, DSD, and others",
        "builtin:unplayed" => "Not played yet",
        "builtin:missing-rg" => "Not measured for even loudness yet",
        _ => return None,
    })
}

pub fn all_smart_playlists(custom: &[SmartPlaylist]) -> Vec<SmartPlaylist> {
    let mut all = builtin_smart_playlists();
    all.extend(custom.iter().cloned());
    all
}

/// Evaluate an audiophile query string against a single song.
///
/// Terms are separated by spaces and must all match:
/// - `lossless:true|false`, `hires:true|false`, `dsd:true|false`, `cue:true|false`
/// - `favorite:true|false`, `unplayed:true|false`, `rg:present|missing`, `cover:missing`
/// - `format:flac`, `codec:opus`, `artist:...`, `album:...`, `genre:...`, `composer:...`,
///   `title:...`, `folder:...`
/// - `rate>=96000`, `bits>=24`, `bitrate<192`, `year>=2020`, `plays>=3`, `duration>10m`
/// - `added<30d` is less than 30 days ago and `lastplayed>6m` more than six months ago, or never.
///   Units are `d`, `w`, `m`, and `y`.
/// - Bare text words match title, artist, album, genre, composer, or format.
///
/// `OR` between two terms accepts either, and binds tighter than a space, so
/// `genre:jazz OR genre:blues year<1970` finds old jazz and old blues. A leading `-` excludes, as in
/// `-genre:live`. Quotes keep spaces, and make `-` and `OR` ordinary text.
///
/// `sort:` with `title`, `artist`, `album`, `year`, `added`, `lastplayed`, `plays`, `duration`, or
/// `random` orders the result, and `sort:-plays` reverses it. `limit:50` keeps the first 50 tracks.
pub fn matches_query(song: &Song, query: &str) -> bool {
    Query::parse(query).matches(song)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_mix_is_described() {
        for mix in builtin_smart_playlists() {
            assert!(builtin_description(&mix.id).is_some(), "{}", mix.name);
        }
        assert_eq!(builtin_description("custom:1"), None);
    }
}
