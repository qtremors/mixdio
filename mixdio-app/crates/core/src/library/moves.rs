// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Recognizing files that moved or were renamed, so that they keep their history.

use super::{Library, decode_path};
use crate::settings::path_starts_with;
use anyhow::Result;
use rusqlite::Connection;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// What a file keeps when it moves. The numbers stay text, because some are too large for the
/// database.
#[derive(PartialEq, Eq, Hash)]
struct Contents {
    track: Option<u32>,
    size: Option<String>,
    time: Option<String>,
}

struct Stored {
    id: i64,
    path: PathBuf,
    title: String,
    contents: Contents,
    /// Whether it is a favorite, how many playlists it is in, and how often it was played.
    history: (bool, u32, u32),
}

impl Stored {
    fn is_known(&self) -> bool {
        let known = |number: &Option<String>| number.as_ref().is_some_and(|number| number != "0");
        known(&self.contents.size) && known(&self.contents.time)
    }

    fn has_name_of(&self, other: &Self) -> bool {
        self.path.file_name() == other.path.file_name()
    }

    fn has_title_of(&self, other: &Self) -> bool {
        self.title == other.title
    }
}

/// What became of the tracks whose files are no longer where they were.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Departures {
    /// The old and the new path of each file that moved or was renamed.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// How many tracks are gone for good.
    pub forgotten: usize,
}

impl Library {
    /// Forget tracks of the folders in `scanned` that are gone, and recognize those that only
    /// moved or were renamed, so that they keep their history and their places in playlists.
    ///
    /// `known` holds the tracks from before the scan.
    pub fn finish_scan(
        &mut self,
        scanned: &[PathBuf],
        seen: &HashSet<PathBuf>,
        known: &HashSet<PathBuf>,
    ) -> Result<Departures> {
        let is_gone = |path: &Path| {
            !seen.contains(path) && scanned.iter().any(|root| path_starts_with(path, root))
        };
        // Most scans find every file where it was.
        if !known.iter().any(|path| is_gone(path)) {
            return Ok(Departures::default());
        }
        let tracks = stored(&self.connection)?;
        let gone: Vec<_> = tracks.iter().filter(|track| is_gone(&track.path)).collect();
        let arrived = tracks
            .iter()
            .filter(|track| seen.contains(&track.path) && !known.contains(&track.path))
            .collect();
        let tx = self.connection.transaction()?;
        let pairs = pair(&gone, arrived);
        for (old, new) in &pairs {
            replace(&tx, old.id, new.id)?;
        }
        let kept: HashSet<_> = pairs.iter().map(|(old, _)| old.id).collect();
        for track in gone.iter().filter(|track| !kept.contains(&track.id)) {
            tx.execute("DELETE FROM songs WHERE id=?", [track.id])?;
        }
        tx.commit()?;
        Ok(Departures {
            forgotten: gone.len() - pairs.len(),
            moved: pairs
                .into_iter()
                .map(|(old, new)| (old.path.clone(), new.path.clone()))
                .collect(),
        })
    }
}

fn stored(connection: &Connection) -> Result<Vec<Stored>> {
    let mut entries: HashMap<i64, u32> = connection
        .prepare("SELECT song_id,COUNT(*) FROM playlist_entries GROUP BY song_id")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let tracks = connection
        .prepare(
            "SELECT id,path,title,track,CAST(json_extract(metadata,'$.file_size') AS TEXT),
            CAST(json_extract(metadata,'$.modified_ns') AS TEXT),favorite,play_count FROM songs",
        )?
        .query_map([], |row| {
            let id = row.get(0)?;
            Ok(Stored {
                id,
                path: decode_path(&row.get::<_, String>(1)?),
                title: row.get(2)?,
                contents: Contents {
                    track: row.get(3)?,
                    size: row.get(4)?,
                    time: row.get(5)?,
                },
                history: (
                    row.get(6)?,
                    entries.remove(&id).unwrap_or_default(),
                    row.get(7)?,
                ),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(tracks)
}

/// Find the new place of tracks that are gone. Copies made together, or by a program that keeps
/// the time of files, look the same, so names and titles decide between them.
fn pair<'a>(gone: &[&'a Stored], arrived: Vec<&'a Stored>) -> Vec<(&'a Stored, &'a Stored)> {
    let mut groups: HashMap<&Contents, (Vec<&Stored>, Vec<&Stored>)> = HashMap::new();
    for new in arrived.into_iter().filter(|track| track.is_known()) {
        groups.entry(&new.contents).or_default().1.push(new);
    }
    for old in gone {
        if let Some((group, _)) = groups.get_mut(&old.contents) {
            group.push(old);
        }
    }
    let alike: [fn(&Stored, &Stored) -> bool; 3] = [
        |old, new| old.has_name_of(new) && old.has_title_of(new),
        Stored::has_name_of,
        Stored::has_title_of,
    ];
    let mut pairs = Vec::new();
    for (mut old, mut new) in groups.into_values() {
        // When fewer copies are left than there were, the one that means most goes on.
        old.sort_by_key(|track| (Reverse(track.history), track.id));
        new.sort_by_key(|track| track.id);
        for alike in alike {
            old.retain(|old| {
                let place = new.iter().position(|new| alike(old, new));
                pairs.extend(place.map(|place| (*old, new.remove(place))));
                place.is_none()
            });
        }
        // Without tags, a new name changes the title as well. Then only the last one left is sure.
        if let ([old], [new]) = (&old[..], &new[..]) {
            pairs.push((*old, *new));
        }
    }
    pairs
}

/// Let the track `old` take over everything read for `new`, which is the same file elsewhere.
fn replace(connection: &Connection, old: i64, new: i64) -> Result<()> {
    connection.execute(
        "UPDATE songs SET (favorite,play_count,last_played)=(
            SELECT songs.favorite OR other.favorite, songs.play_count+other.play_count,
                NULLIF(MAX(IFNULL(songs.last_played,0),IFNULL(other.last_played,0)),0)
            FROM songs AS other WHERE other.id=?2
        ) WHERE id=?1",
        [old, new],
    )?;
    connection.execute(
        "UPDATE playlist_entries SET song_id=?1 WHERE song_id=?2",
        [old, new],
    )?;
    connection.execute("UPDATE listens SET song_id=?1 WHERE song_id=?2", [old, new])?;
    // Paths are unique, so the new track has to go before its path can be used.
    connection.execute(
        "CREATE TEMP TABLE IF NOT EXISTS arriving AS SELECT * FROM songs WHERE 0",
        [],
    )?;
    connection.execute("DELETE FROM arriving", [])?;
    connection.execute("INSERT INTO arriving SELECT * FROM songs WHERE id=?", [new])?;
    connection.execute("DELETE FROM songs WHERE id=?", [new])?;
    connection.execute(
        "UPDATE songs SET (path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,metadata)=(
            SELECT path,title,artist,album,album_artist,genre,year,track,disc,duration,cover,metadata
            FROM arriving
        ) WHERE id=?",
        [old],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, path: &str, title: &str, history: (bool, u32, u32)) -> Stored {
        Stored {
            id,
            path: path.into(),
            title: title.into(),
            contents: Contents {
                track: None,
                size: Some("100".into()),
                time: Some("7".into()),
            },
            history,
        }
    }

    fn pairs(gone: &[Stored], arrived: &[Stored]) -> Vec<(i64, i64)> {
        let mut found: Vec<_> = pair(&gone.iter().collect::<Vec<_>>(), arrived.iter().collect())
            .into_iter()
            .map(|(old, new)| (old.id, new.id))
            .collect();
        found.sort_unstable();
        found
    }

    const NEW: (bool, u32, u32) = (false, 0, 0);

    #[test]
    fn the_copy_with_the_most_history_goes_on() {
        let gone = [
            track(1, "/m/copy.flac", "Song", NEW),
            track(2, "/m/song.flac", "Song", (true, 1, 9)),
        ];
        assert_eq!(
            pairs(&gone, &[track(3, "/m/a/1.flac", "Song", NEW)]),
            [(2, 3)]
        );
        // Its own name says more than its history.
        let kept = [track(3, "/m/a/copy.flac", "Song", NEW)];
        assert_eq!(pairs(&gone, &kept), [(1, 3)]);
    }

    #[test]
    fn different_songs_that_look_alike_are_told_apart_or_left() {
        let gone = [
            track(1, "/m/a.wav", "a", NEW),
            track(2, "/m/b.wav", "b", (true, 0, 0)),
        ];
        let same = [
            track(3, "/n/b.wav", "b", NEW),
            track(4, "/n/a.wav", "a", NEW),
        ];
        assert_eq!(pairs(&gone, &same), [(1, 4), (2, 3)]);
        // One kept its name, so the other can only be the one that is left.
        let one = [
            track(3, "/n/b.wav", "b", NEW),
            track(4, "/n/c.wav", "c", NEW),
        ];
        assert_eq!(pairs(&gone, &one), [(1, 4), (2, 3)]);
        let none = [
            track(3, "/n/c.wav", "c", NEW),
            track(4, "/n/d.wav", "d", NEW),
        ];
        assert!(pairs(&gone, &none).is_empty());
        assert!(pairs(&gone, &none[..1]).is_empty());
        assert_eq!(pairs(&gone[..1], &none[..1]), [(1, 3)]);
    }

    #[test]
    fn files_without_a_size_or_time_are_never_matched() {
        let mut gone = track(1, "/m/a.wav", "a", NEW);
        let mut new = track(2, "/n/a.wav", "a", NEW);
        gone.contents.time = Some("0".into());
        new.contents.time = Some("0".into());
        assert!(pairs(&[gone], &[new]).is_empty());
    }
}
