// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The files beside a track that belong to it: a picture for its folder and its lyrics.

use crate::{picture, text::StableHasher};
use std::{
    cmp::Reverse,
    collections::HashSet,
    ffi::OsString,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

/// Names of folder pictures, best first, in lowercase.
const ART_NAMES: &[&str] = &[
    "cover.jpg",
    "cover.png",
    "folder.jpg",
    "folder.png",
    "cover.jpeg",
    "folder.jpeg",
    "cover.webp",
    "folder.webp",
    "front.jpg",
    "front.jpeg",
    "front.png",
    "front.webp",
    "album.jpg",
    "album.jpeg",
    "album.png",
    "album.webp",
    "albumart.jpg",
    "albumart.jpeg",
    "albumart.png",
    "albumart.webp",
];

/// What one folder has beside its music.
#[derive(Debug, Default)]
pub(super) struct Surroundings {
    /// The best picture and its place in [`ART_NAMES`].
    art: Option<(usize, OsString)>,
    /// Names of lyric files without their extension.
    lyrics: HashSet<OsString>,
}

impl Surroundings {
    /// List the folder a file is in.
    pub fn of(path: &Path) -> Self {
        let mut found = Self::default();
        let Some(entries) = path.parent().and_then(|folder| folder.read_dir().ok()) else {
            return found;
        };
        for entry in entries.flatten() {
            found.add(Path::new(&entry.file_name()));
        }
        found
    }

    /// Take note of a file in this folder if it is one of these.
    pub fn add(&mut self, path: &Path) {
        let Some(name) = path.file_name() else {
            return;
        };
        let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
            return;
        };
        let is = |known: &[&str]| known.iter().any(|e| extension.eq_ignore_ascii_case(e));
        if is(&["lrc", "ttml", "txt"]) {
            self.lyrics.extend(path.file_stem().map(OsString::from));
        } else if is(picture::EXTENSIONS)
            && let Some(name) = name.to_str()
            && let Some(rank) = ART_NAMES
                .iter()
                .position(|known| name.eq_ignore_ascii_case(known))
        {
            let candidate = (rank, OsString::from(name));
            // Names that differ only in case need an order too.
            let key = |(rank, name): &(usize, OsString)| (*rank, Reverse(name.clone()));
            if self
                .art
                .as_ref()
                .is_none_or(|best| key(&candidate) < key(best))
            {
                self.art = Some(candidate);
            }
        }
    }

    /// The picture for the folder of `path`.
    pub fn art(&self, path: &Path) -> Option<PathBuf> {
        let art = path.parent()?.join(&self.art.as_ref()?.1);
        std::fs::metadata(&art)
            .is_ok_and(|file| file.is_file() && file.len() <= picture::MAX_BYTES)
            .then_some(art)
    }

    /// Changes whenever the picture does.
    pub fn art_stamp(&self, path: &Path) -> u64 {
        let Some(art) = self.art(path) else {
            return 0;
        };
        let (size, modified) = size_and_time(&art);
        let mut hash = StableHasher::new();
        art.hash(&mut hash);
        (size, modified).hash(&mut hash);
        hash.finish()
    }

    /// Whether `path` may have lyrics beside it.
    pub fn has_lyrics(&self, path: &Path) -> bool {
        path.file_stem()
            .is_some_and(|stem| self.lyrics.contains(stem))
    }

    /// Like [`fingerprint`], without looking for lyrics that are not there.
    pub fn fingerprint(&self, path: &Path) -> (u64, u64, u64) {
        let (size, modified) = size_and_time(path);
        (
            size,
            modified,
            lyrics_stamp(path, |_| self.has_lyrics(path)),
        )
    }
}

fn size_and_time(path: &Path) -> (u64, u64) {
    let Ok(file) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let modified = file
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_nanos().min(u64::MAX as u128) as u64);
    (file.len(), modified)
}

fn lyrics_stamp(path: &Path, may_exist: impl Fn(&Path) -> bool) -> u64 {
    let mut hash = StableHasher::new();
    for extension in crate::lyrics::file::EXTENSIONS {
        let lyrics = path.with_extension(extension);
        let modified = if may_exist(&lyrics) {
            size_and_time(&lyrics).1
        } else {
            0
        };
        modified.hash(&mut hash);
    }
    hash.finish()
}

/// Size and time of a track, and a stamp for the lyrics beside it.
pub fn fingerprint(path: &Path) -> (u64, u64, u64) {
    let (size, modified) = size_and_time(path);
    (size, modified, lyrics_stamp(path, |_| true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_pictures_are_found_in_any_case_and_the_best_one_wins() {
        let temp = tempfile::tempdir().unwrap();
        let song = temp.path().join("song.flac");
        let art = || Surroundings::of(&song).art(&song);
        assert_eq!(art(), None);
        for name in ["Front.PNG", "AlbumArt.jpg", "FOLDER.JPG", "back.jpg"] {
            std::fs::write(temp.path().join(name), "picture").unwrap();
        }
        assert_eq!(art(), Some(temp.path().join("FOLDER.JPG")));
        std::fs::remove_file(temp.path().join("FOLDER.JPG")).unwrap();
        assert_eq!(art(), Some(temp.path().join("Front.PNG")));
    }

    #[test]
    fn a_listing_gives_the_same_fingerprint_as_looking() {
        let temp = tempfile::tempdir().unwrap();
        for name in ["a.flac", "a.lrc", "a.TXT", "b.flac"] {
            std::fs::write(temp.path().join(name), name).unwrap();
        }
        for name in ["a.flac", "b.flac"] {
            let song = temp.path().join(name);
            let known = Surroundings::of(&song);
            assert_eq!(known.fingerprint(&song), fingerprint(&song));
            assert_eq!(known.has_lyrics(&song), name == "a.flac");
        }
    }
}
