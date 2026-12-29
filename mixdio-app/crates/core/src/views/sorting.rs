// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Orders tracks and collections by what a page asks for.

use super::SortKey;
use crate::{browsing::GroupStats, model::Song, text::natural_key};
use std::{cmp::Ordering, sync::Arc};

/// A comparable value. Entries without one, such as tracks never played, always come last.
enum Value {
    Missing,
    Number(f64),
    Text(String),
}

impl Value {
    fn text(text: &str) -> Self {
        if text.trim().is_empty() {
            Self::Missing
        } else {
            Self::Text(natural_key(text))
        }
    }

    fn number(number: Option<f64>) -> Self {
        number.map_or(Self::Missing, Self::Number)
    }

    fn compare(&self, other: &Self, descending: bool) -> Ordering {
        let order = match (self, other) {
            (Self::Missing, Self::Missing) => return Ordering::Equal,
            (Self::Missing, _) => return Ordering::Greater,
            (_, Self::Missing) => return Ordering::Less,
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
        };
        if descending { order.reverse() } else { order }
    }
}

fn song_value(song: &Song, key: SortKey) -> Value {
    let details = &song.details;
    match key {
        SortKey::Artist => Value::text(&song.artist),
        SortKey::AlbumArtist => Value::text(&song.album_artist),
        SortKey::Album => Value::text(&song.album),
        SortKey::Genre => Value::text(&song.genre),
        SortKey::Composer => Value::text(&details.composer),
        SortKey::Year => Value::number(song.year.map(f64::from)),
        SortKey::Duration => Value::Number(song.duration),
        SortKey::Added => Value::Number(song.added_at as f64),
        SortKey::LastPlayed => Value::number(song.last_played.map(|time| time as f64)),
        SortKey::Plays => Value::Number(f64::from(song.play_count)),
        SortKey::Favorite => Value::Number(f64::from(u8::from(song.favorite))),
        SortKey::Quality => Value::Number(quality(song)),
        SortKey::Bitrate => Value::number(details.bitrate.map(f64::from)),
        SortKey::Format => Value::text(&details.format),
        SortKey::Size => Value::Number(details.file_size as f64),
        SortKey::Path => Value::Text(natural_key(&song.path.to_string_lossy())),
        _ => Value::text(&song.title),
    }
}

/// Rank sound quality: lossless above lossy, then resolution, then bitrate.
fn quality(song: &Song) -> f64 {
    let details = &song.details;
    let resolution = f64::from(details.sample_rate.unwrap_or(0))
        * f64::from(
            details
                .bit_depth
                .unwrap_or(if details.is_dsd { 1 } else { 0 }),
        );
    let bitrate = f64::from(details.bitrate.unwrap_or(0));
    if song.is_lossless() {
        1e12 + resolution * 1e3 + bitrate
    } else {
        bitrate
    }
}

/// Sort shared songs in place. Text ignores case and orders embedded numbers by value. Tracks
/// that share an artist, album, or similar stay in album order whichever way the list runs.
pub fn sort_songs(songs: &mut [Arc<Song>], key: SortKey, descending: bool) {
    let by_album = matches!(
        key,
        SortKey::Artist
            | SortKey::AlbumArtist
            | SortKey::Album
            | SortKey::Genre
            | SortKey::Composer
            | SortKey::Year
    );
    let mut keyed: Vec<_> = songs
        .iter()
        .map(|song| {
            let album = by_album.then(|| {
                (
                    natural_key(&song.album),
                    song.disc.unwrap_or(1),
                    song.track.unwrap_or(0),
                )
            });
            let value = song_value(song, key);
            (value, album, natural_key(&song.title), Arc::clone(song))
        })
        .collect();
    keyed.sort_unstable_by(|(a, album_a, title_a, x), (b, album_b, title_b, y)| {
        a.compare(b, descending)
            .then_with(|| album_a.cmp(album_b))
            .then_with(|| title_a.cmp(title_b))
            .then(x.id.cmp(&y.id))
    });
    for (slot, (.., song)) in songs.iter_mut().zip(keyed) {
        *slot = song;
    }
}

/// What a collection is compared by, besides its totals.
pub(crate) struct GroupLabel<'a> {
    pub title: &'a str,
    pub artist: &'a str,
}

/// Sort collections in place. `label` returns `None` for rows that are not collections, which
/// keep their place after the others.
pub(crate) fn sort_collections<T>(
    items: &mut [T],
    key: SortKey,
    descending: bool,
    label: impl for<'a> Fn(&'a T) -> Option<(GroupLabel<'a>, &'a GroupStats)>,
) {
    items.sort_by_cached_key(|item| {
        let Some((label, stats)) = label(item) else {
            return Entry {
                value: Value::Missing,
                descending,
                ties: Default::default(),
            };
        };
        let value = match key {
            SortKey::Artist | SortKey::AlbumArtist => Value::text(label.artist),
            SortKey::Genre => Value::text(&stats.genre),
            SortKey::Year => Value::number(stats.year.map(f64::from)),
            SortKey::Duration => Value::Number(stats.duration),
            SortKey::Added => Value::number((stats.added > 0).then_some(stats.added as f64)),
            SortKey::LastPlayed => Value::number(stats.last_played.map(|time| time as f64)),
            SortKey::Plays => Value::Number(stats.plays as f64),
            SortKey::Size => Value::Number(stats.size as f64),
            SortKey::Tracks => Value::Number(stats.tracks as f64),
            SortKey::Albums => Value::Number(stats.albums as f64),
            _ => Value::text(label.title),
        };
        Entry {
            value,
            descending,
            ties: (
                // An artist's records read best in the order they came out.
                if key == SortKey::Artist {
                    stats.year
                } else {
                    None
                },
                natural_key(label.title),
                natural_key(label.artist),
                label.title.to_owned(),
                label.artist.to_owned(),
            ),
        }
    });
}

struct Entry {
    value: Value,
    descending: bool,
    /// Names that differ only by case still need a stable order.
    ties: (Option<u32>, String, String, String, String),
}

impl Ord for Entry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.value
            .compare(&other.value, self.descending)
            .then_with(|| self.ties.cmp(&other.ties))
    }
}
impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Entry {}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: i64, edit: impl FnOnce(&mut Song)) -> Arc<Song> {
        let mut song = Song {
            id,
            title: format!("Song {id}"),
            artist: "Artist".into(),
            album: "Album".into(),
            ..Default::default()
        };
        edit(&mut song);
        Arc::new(song)
    }

    fn order(songs: &[Arc<Song>], key: SortKey, descending: bool) -> Vec<i64> {
        let mut songs = songs.to_vec();
        sort_songs(&mut songs, key, descending);
        songs.iter().map(|song| song.id).collect()
    }

    #[test]
    fn unknown_values_come_last_in_both_directions() {
        let songs = [
            song(1, |s| s.last_played = None),
            song(2, |s| s.last_played = Some(50)),
            song(3, |s| s.last_played = Some(90)),
        ];
        assert_eq!(order(&songs, SortKey::LastPlayed, true), [3, 2, 1]);
        assert_eq!(order(&songs, SortKey::LastPlayed, false), [2, 3, 1]);
        let songs = [
            song(1, |s| s.genre = " ".into()),
            song(2, |s| s.genre = "Jazz".into()),
            song(3, |s| s.genre = "ambient".into()),
        ];
        assert_eq!(order(&songs, SortKey::Genre, false), [3, 2, 1]);
        assert_eq!(order(&songs, SortKey::Genre, true), [2, 3, 1]);
    }

    #[test]
    fn albums_keep_their_track_order_when_the_list_is_reversed() {
        let track = |id, album: &str, track| {
            let album = album.to_owned();
            song(id, |s| {
                s.album = album;
                s.track = Some(track);
            })
        };
        let songs = [
            track(1, "B", 2),
            track(2, "A", 2),
            track(3, "B", 1),
            track(4, "A", 1),
        ];
        assert_eq!(order(&songs, SortKey::Album, false), [4, 2, 3, 1]);
        assert_eq!(order(&songs, SortKey::Album, true), [3, 1, 4, 2]);
        assert_eq!(order(&songs, SortKey::Artist, true), [4, 2, 3, 1]);
    }

    #[test]
    fn quality_puts_lossless_above_any_lossy_bitrate() {
        let format = |id, format: &str, rate, depth, bitrate| {
            let format = format.to_owned();
            song(id, |s| {
                s.details.format = format;
                s.details.sample_rate = Some(rate);
                s.details.bit_depth = depth;
                s.details.bitrate = Some(bitrate);
            })
        };
        let songs = [
            format(1, "MP3", 48_000, None, 320),
            format(2, "FLAC", 44_100, Some(16), 250),
            format(3, "FLAC", 96_000, Some(24), 2800),
            format(4, "MP3", 44_100, None, 128),
        ];
        assert_eq!(order(&songs, SortKey::Quality, true), [3, 2, 1, 4]);
    }
}
