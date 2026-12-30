// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Finding the tracks of an archive in a library whose folders are somewhere else, or on another
//! computer.

use super::Backup;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Tracks of a folder that are looked up to find out where it is now.
const SAMPLE: usize = 500;

#[derive(Clone, Debug)]
struct Moved {
    old: PathBuf,
    /// Names of the folders leading to `old`, whichever system it is from.
    names: Vec<String>,
    new: PathBuf,
}

/// Where folders of an archive are now. Paths outside of them stay as they are.
#[derive(Clone, Debug, Default)]
pub struct Mapping(Vec<Moved>);

/// The names in a path from any system. Paths of another one are a single name to this one.
fn names(path: &Path) -> Vec<String> {
    path.to_string_lossy()
        .split(['/', '\\'])
        .filter(|name| !name.is_empty() && *name != ".")
        .map(str::to_owned)
        .collect()
}

impl Moved {
    fn new(old: PathBuf, new: PathBuf) -> Self {
        Self {
            names: names(&old),
            old,
            new,
        }
    }

    fn path(&self, path: &Path) -> Option<PathBuf> {
        if let Ok(rest) = path.strip_prefix(&self.old) {
            return Some(self.new.join(rest));
        }
        let names = names(path);
        let (parents, rest) = names.split_at_checked(self.names.len())?;
        let inside = !parents.is_empty()
            && parents
                .iter()
                .zip(&self.names)
                .all(|(name, own)| name.eq_ignore_ascii_case(own));
        inside.then(|| {
            let mut path = self.new.clone();
            path.extend(rest);
            path
        })
    }
}

impl Mapping {
    /// Map old folders to new ones.
    pub fn new(folders: impl IntoIterator<Item = (PathBuf, PathBuf)>) -> Self {
        let mut folders: Vec<_> = folders
            .into_iter()
            .map(|(old, new)| Moved::new(old, new))
            .collect();
        // A folder inside another one has the last word on what it holds.
        folders.sort_by_key(|folder| std::cmp::Reverse(folder.names.len()));
        Self(folders)
    }

    pub fn path(&self, path: &Path) -> PathBuf {
        self.0
            .iter()
            .find_map(|folder| folder.path(path))
            .unwrap_or_else(|| path.to_path_buf())
    }
}

impl Backup {
    /// The tracks inside one of the folders of this archive.
    fn tracks_in(&self, folder: &Path) -> impl Iterator<Item = &Path> {
        // Only what lies inside is mapped to anywhere.
        let inside = Moved::new(folder.to_path_buf(), PathBuf::new());
        self.songs
            .iter()
            .map(|song| song.path.as_path())
            .filter(move |path| inside.path(path).is_some())
    }

    /// How many tracks of one of its folders are among `known`, and how many it has.
    pub fn found_in(
        &self,
        folder: &Path,
        mapping: &Mapping,
        known: &HashSet<&Path>,
    ) -> (usize, usize) {
        self.tracks_in(folder).fold((0, 0), |(found, all), path| {
            let here = known.contains(mapping.path(path).as_path());
            (found + usize::from(here), all + 1)
        })
    }

    /// Where one of its folders seems to be now: the folder among `roots` that holds the most of
    /// its tracks at the same places. Nothing is suggested for a folder that is still there.
    pub fn suggest(
        &self,
        folder: &Path,
        roots: &[PathBuf],
        known: &HashSet<&Path>,
    ) -> Option<PathBuf> {
        let mut tracks: Vec<_> = self.tracks_in(folder).collect();
        // Look at tracks from all over the folder.
        let step = tracks.len().div_ceil(SAMPLE).max(1);
        tracks = tracks.into_iter().step_by(step).collect();
        let found = |new: &Path| {
            let moved = Moved::new(folder.to_path_buf(), new.to_path_buf());
            let paths = tracks.iter().filter_map(|path| moved.path(path));
            paths.filter(|path| known.contains(path.as_path())).count()
        };
        let here = tracks.iter().filter(|path| known.contains(**path)).count();
        roots
            .iter()
            .map(|root| (found(root), root))
            .filter(|(count, _)| *count > here)
            .max_by_key(|(count, _)| *count)
            .map(|(_, root)| root.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(roots: &[&str], tracks: &[&str]) -> Backup {
        Backup {
            version: 1,
            created_at: 0,
            roots: roots.iter().map(PathBuf::from).collect(),
            preferences: Default::default(),
            songs: tracks
                .iter()
                .map(|path| super::super::TrackCuration {
                    path: PathBuf::from(path),
                    favorite: false,
                    play_count: 0,
                    last_played: None,
                })
                .collect(),
            playlists: Vec::new(),
            artwork: Vec::new(),
            drawings: Vec::new(),
            listens: Vec::new(),
        }
    }

    #[test]
    fn folders_of_another_system_are_found_by_their_tracks() {
        let old = "D:\\Music";
        let backup = archive(
            &[old],
            &["D:\\Music\\Rock\\a.flac", "D:\\Music\\b.flac", "E:\\c.flac"],
        );
        let root = Path::new("music");
        let paths = [
            root.join("Rock").join("a.flac"),
            root.join("b.flac"),
            PathBuf::from("other/b.flac"),
        ];
        let known: HashSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let roots = [PathBuf::from("other"), root.to_path_buf()];
        let old = Path::new(old);
        assert_eq!(backup.found_in(old, &Mapping::default(), &known), (0, 2));
        let new = backup.suggest(old, &roots, &known).unwrap();
        assert_eq!(new, root);
        let mapping = Mapping::new([(old.to_path_buf(), new)]);
        assert_eq!(backup.found_in(old, &mapping, &known), (2, 2));
    }

    #[test]
    fn nothing_is_suggested_for_folders_that_are_where_they_were() {
        let backup = archive(&["/music"], &["/music/a.flac"]);
        let known = HashSet::from([Path::new("/music/a.flac"), Path::new("/copy/a.flac")]);
        let roots = [PathBuf::from("/copy"), PathBuf::from("/music")];
        assert_eq!(backup.suggest(Path::new("/music"), &roots, &known), None);
    }

    #[test]
    fn each_folder_goes_its_own_way() {
        let mapping = Mapping::new([
            (PathBuf::from("/music"), PathBuf::from("/a")),
            (PathBuf::from("/music/live"), PathBuf::from("/b")),
        ]);
        let path = |path: &str| mapping.path(Path::new(path));
        assert_eq!(path("/music/x.flac"), Path::new("/a/x.flac"));
        assert_eq!(path("/music/live/x.flac"), Path::new("/b/x.flac"));
        assert_eq!(path("/musical/x.flac"), Path::new("/musical/x.flac"));
    }
}
