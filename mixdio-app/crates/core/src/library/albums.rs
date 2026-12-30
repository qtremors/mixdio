// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Keeps albums together whose files do not say who made the album.
//!
//! Without that tag the artist of each track stands in for it, so an album fell apart as soon as one
//! track named a guest. Its tracks lie in one folder, though, and together they tell more.

use super::{Library, decode_path};
use crate::model::{AlbumArtist, split_multi_value};
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// For albums without a main artist, by the name that most taggers use.
const VARIOUS: &str = "Various Artists";

struct Track {
    id: i64,
    artist: String,
    album_artist: String,
    /// Disc and number.
    place: Option<(u32, u32)>,
    source: AlbumArtist,
}

impl Track {
    /// Whether its file leaves the artist of the album open.
    fn is_open(&self) -> bool {
        match self.source {
            AlbumArtist::Tagged => false,
            AlbumArtist::Guessed => true,
            AlbumArtist::Unsure => self.album_artist == self.artist,
        }
    }
}

/// Who a track is by, without guests.
fn main_artist(artist: &str) -> String {
    let first = split_multi_value(artist).into_iter().next();
    let first = first.unwrap_or_else(|| artist.to_owned());
    let lower = first.to_ascii_lowercase();
    let guests = [
        " feat. ",
        " feat ",
        " ft. ",
        " ft ",
        " featuring ",
        " (feat",
    ]
    .iter()
    .filter_map(|word| lower.find(word))
    .min();
    match guests {
        Some(end) if end > 0 => first[..end].trim_end().to_owned(),
        _ => first,
    }
}

/// The folder of a whole album, also if each of its discs has one inside.
fn album_folder(path: &Path) -> Option<&Path> {
    let folder = path.parent()?;
    let name = folder.file_name()?.to_str()?.to_ascii_lowercase();
    let number = ["cd", "disc", "disk"]
        .iter()
        .find_map(|word| name.strip_prefix(word));
    let is_disc = number.is_some_and(|number| {
        let number = number.trim_matches([' ', '-', '_', '.']);
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    });
    if is_disc {
        folder.parent()
    } else {
        Some(folder)
    }
}

/// The artist of the album for each track, in their order. They share a folder and a title.
fn album_artists(tracks: &[Track]) -> Vec<String> {
    let known: HashSet<&str> = tracks
        .iter()
        .filter(|track| !track.is_open())
        .map(|track| track.album_artist.as_str())
        .collect();
    let open = |choose: &dyn Fn(&Track) -> String| {
        tracks
            .iter()
            .map(|track| {
                if track.is_open() {
                    choose(track)
                } else {
                    track.album_artist.clone()
                }
            })
            .collect()
    };
    if known.len() == 1 {
        let artist = known.iter().next().copied().unwrap_or_default();
        return open(&|_| artist.to_owned());
    }
    if tracks.iter().all(|track| track.artist == tracks[0].artist) {
        // A name for two is one artist when it is on every track.
        return open(&|track| track.artist.clone());
    }
    let mut by_artist: HashMap<String, usize> = HashMap::new();
    for track in tracks {
        *by_artist.entry(main_artist(&track.artist)).or_default() += 1;
    }
    let mut places = HashSet::new();
    let numbered = tracks
        .iter()
        .all(|track| track.place.is_some_and(|place| places.insert(place)));
    // Two albums with the same title in one folder have most numbers twice.
    if by_artist.len() == 1 || !known.is_empty() || !numbered {
        return open(&|track| main_artist(&track.artist));
    }
    let main = by_artist
        .into_iter()
        .find(|(_, count)| count * 2 > tracks.len());
    let artist = main.map_or_else(|| VARIOUS.to_owned(), |(artist, _)| artist);
    open(&|_| artist.clone())
}

impl Library {
    /// Work out the artist of every album that does not name one. Needed after tracks were stored
    /// or left, because each of them can change the answer. Returns for how many tracks it did.
    pub(crate) fn settle_albums(&mut self) -> Result<usize> {
        let mut albums: HashMap<(PathBuf, String), Vec<Track>> = HashMap::new();
        {
            let mut statement = self.connection.prepare(
                "SELECT id,path,artist,album,album_artist,track,disc,
                    CASE WHEN json_valid(metadata) THEN json_extract(metadata,'$.album_artist') END
                FROM songs WHERE album NOT IN ('','Unknown Album')",
            )?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let path = decode_path(&row.get::<_, String>(1)?);
                let Some(folder) = album_folder(&path) else {
                    continue;
                };
                let title = row.get::<_, String>(3)?.trim().to_lowercase();
                let number: Option<u32> = row.get(5)?;
                let disc: Option<u32> = row.get(6)?;
                albums
                    .entry((folder.to_path_buf(), title))
                    .or_default()
                    .push(Track {
                        id: row.get(0)?,
                        artist: row.get(2)?,
                        album_artist: row.get(4)?,
                        place: number.map(|number| (disc.unwrap_or(1), number)),
                        source: match row.get::<_, Option<String>>(7)?.as_deref() {
                            Some("Tagged") => AlbumArtist::Tagged,
                            Some("Guessed") => AlbumArtist::Guessed,
                            _ => AlbumArtist::Unsure,
                        },
                    });
            }
        }
        let mut settled = 0;
        let tx = self.connection.transaction()?;
        {
            let mut update = tx.prepare(
                "UPDATE songs SET album_artist=?2,
                    metadata=json_set(CASE WHEN json_valid(metadata) THEN metadata ELSE '{}' END,
                        '$.album_artist','Guessed')
                WHERE id=?1",
            )?;
            for tracks in albums.values() {
                for (track, artist) in tracks.iter().zip(album_artists(tracks)) {
                    if track.album_artist != artist {
                        settled += update.execute(rusqlite::params![track.id, artist])?;
                    }
                }
            }
        }
        tx.commit()?;
        Ok(settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(tracks: &[(&str, Option<u32>)]) -> Vec<String> {
        let tracks: Vec<_> = tracks
            .iter()
            .zip(1..)
            .map(|((artist, number), id)| Track {
                id,
                artist: (*artist).into(),
                album_artist: (*artist).into(),
                place: number.map(|number| (1, number)),
                source: AlbumArtist::Unsure,
            })
            .collect();
        album_artists(&tracks)
    }

    #[test]
    fn guests_do_not_take_a_track_off_its_album() {
        for guest in [
            "Ana; Ben",
            "Ana / Ben",
            "Ana feat. Ben",
            "Ana ft. Ben",
            "Ben",
        ] {
            let artists = album(&[("Ana", Some(1)), (guest, Some(2)), ("Ana", Some(3))]);
            assert_eq!(artists, ["Ana"; 3], "{guest}");
        }
        // Numbers are not needed as long as the main artist is the same.
        assert_eq!(album(&[("Ana", None), ("Ana; Ben", None)]), ["Ana"; 2]);
        assert_eq!(album(&[("Ana & Ben", None); 2]), ["Ana & Ben"; 2]);
        assert_eq!(album(&[("Ana; Ben", None); 2]), ["Ana; Ben"; 2]);
    }

    #[test]
    fn compilations_and_albums_of_the_same_name_are_told_apart() {
        let mixed = [("Ana", Some(1)), ("Ben", Some(2)), ("Cy", Some(3))];
        assert_eq!(album(&mixed), [VARIOUS; 3]);
        let two = [
            ("Ana", Some(1)),
            ("Ana", Some(2)),
            ("Ben", Some(1)),
            ("Ben; Ana", Some(2)),
        ];
        assert_eq!(album(&two), ["Ana", "Ana", "Ben", "Ben"]);
    }

    #[test]
    fn the_tag_of_other_tracks_counts_for_those_without() {
        let track = |artist: &str, album_artist: &str, source| Track {
            id: 1,
            artist: artist.into(),
            album_artist: album_artist.into(),
            place: None,
            source,
        };
        let artists = album_artists(&[
            track("Ana; Ben", "Ana; Ben", AlbumArtist::Guessed),
            track("Cy", "Cy", AlbumArtist::Unsure),
            track("Ana", "The Anas", AlbumArtist::Tagged),
        ]);
        assert_eq!(artists, ["The Anas"; 3]);
        // What a file says is never changed.
        let own = [
            track("Ana", "Ana", AlbumArtist::Tagged),
            track("Ben", "Ben", AlbumArtist::Tagged),
        ];
        assert_eq!(album_artists(&own), ["Ana", "Ben"]);
    }

    #[test]
    fn discs_in_folders_of_their_own_belong_together() {
        let folder = |path: &str| album_folder(Path::new(path)).unwrap().to_path_buf();
        assert_eq!(folder("/a/b/CD 2/1.mp3"), Path::new("/a/b"));
        assert_eq!(folder("/a/b/disc_1/1.mp3"), Path::new("/a/b"));
        assert_eq!(folder("/a/Discovery/1.mp3"), Path::new("/a/Discovery"));
    }
}
