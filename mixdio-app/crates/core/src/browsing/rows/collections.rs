// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Pages that list collections: folders, artists, albums, genres, and playlists.

use super::{Request, tracks};
use crate::{
    browsing::{BrowsePage as Page, BrowseRow as Row, GroupStats},
    drawing::Drawing,
    model::{Snapshot, Song, count_label},
    text::contains_folded,
    views::{GroupLabel, PageView, SortKey, sort_collections, sort_songs},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

pub const UNKNOWN_GENRE: &str = "Unknown genre";

/// Order collections as a page asks. The artist of an album is in its page, not its subtitle.
fn sort_groups(rows: &mut [Row], view: PageView) {
    sort_collections(rows, view.sort, view.descending, |row| match row {
        Row::Group {
            title,
            subtitle,
            page,
            stats,
            ..
        } => {
            let artist = match page {
                Page::Album(_, artist) => artist,
                _ => subtitle,
            };
            Some((GroupLabel { title, artist }, stats))
        }
        Row::Song { .. } | Row::Heading(_) => None,
    });
}

/// Totals and first available cover of a collection.
#[derive(Default)]
struct Tally<'a> {
    stats: GroupStats,
    cover: Option<PathBuf>,
    albums: HashSet<(&'a str, &'a str)>,
}

impl<'a> Tally<'a> {
    fn add(&mut self, song: &'a Song) {
        self.stats.add(song);
        if self.cover.is_none() {
            self.cover.clone_from(&song.cover);
        }
    }

    fn add_with_album(&mut self, song: &'a Song) {
        self.add(song);
        if self.albums.insert((&song.album, &song.album_artist)) {
            self.stats.albums += 1;
        }
    }
}

/// Tracks gathered under the names in their tags, such as artists or genres. Many tracks share the
/// same tags, so each distinct one is taken apart once.
struct Gathered<'a, W> {
    /// Names that are not wanted have no tally.
    groups: Vec<(String, Option<Tally<'a>>)>,
    places: HashMap<String, usize>,
    tags: HashMap<(&'a str, &'a str), Vec<usize>>,
    wanted: W,
}

impl<'a, W: Fn(&str) -> bool> Gathered<'a, W> {
    fn new(wanted: W) -> Self {
        Self {
            groups: Vec::new(),
            places: HashMap::new(),
            tags: HashMap::new(),
            wanted,
        }
    }

    fn add(
        &mut self,
        song: &'a Song,
        tag: (&'a str, &'a str),
        names: impl FnOnce() -> Vec<String>,
    ) {
        let Self {
            groups,
            places,
            tags,
            wanted,
        } = self;
        let place = |name: String| {
            *places.entry(name).or_insert_with_key(|name| {
                let tally = wanted(name).then(Tally::default);
                groups.push((name.clone(), tally));
                groups.len() - 1
            })
        };
        let under = tags
            .entry(tag)
            .or_insert_with(|| names().into_iter().map(place).collect());
        for &mut index in under {
            if let Some(tally) = &mut groups[index].1 {
                tally.add_with_album(song);
            }
        }
    }

    fn rows(self, view: PageView, row: impl Fn(String, Tally) -> Row) -> Vec<Row> {
        let mut rows: Vec<_> = self
            .groups
            .into_iter()
            .filter_map(|(name, tally)| Some(row(name, tally?)))
            .collect();
        sort_groups(&mut rows, view);
        rows
    }
}

impl Request<'_> {
    /// Music folders. Browsing starts at them and never walks other places on the disk.
    pub fn roots(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for root in &self.snapshot.roots {
            let title = root
                .file_name()
                .unwrap_or(root.as_os_str())
                .to_string_lossy()
                .into_owned();
            if !self.names(&title) && !self.names(&root.to_string_lossy()) {
                continue;
            }
            let mut tally = Tally::default();
            for song in self
                .songs
                .iter()
                .filter(|s| crate::settings::path_starts_with(&s.path, root))
            {
                tally.add_with_album(song);
            }
            rows.push(Row::Group {
                title,
                subtitle: format!(
                    "{} · {}",
                    count_label(tally.stats.tracks, "track"),
                    root.display()
                ),
                cover: tally.cover,
                page: Page::Folder(root.clone()),
                stats: tally.stats,
            });
        }
        sort_groups(&mut rows, self.view);
        rows
    }

    pub fn folder(&self, folder: &Path) -> Vec<Row> {
        let mut children = BTreeMap::<PathBuf, Tally>::new();
        let mut direct_songs = Vec::new();
        for song in self.songs {
            if let Some(relative) = crate::settings::strip_path_prefix(&song.path, folder) {
                let parts: Vec<_> = relative.components().collect();
                if parts.len() > 1 {
                    children
                        .entry(folder.join(parts[0]))
                        .or_default()
                        .add_with_album(song);
                } else if song.matches_words(&self.words) {
                    direct_songs.push(Arc::clone(song));
                }
            }
        }
        sort_songs(&mut direct_songs, self.view.sort, self.view.descending);
        let mut folders: Vec<_> = children
            .into_iter()
            .filter(|(path, _)| {
                self.folded.is_empty()
                    || path
                        .file_name()
                        .is_some_and(|name| contains_folded(&name.to_string_lossy(), &self.folded))
            })
            .map(|(path, tally)| Row::Group {
                title: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                subtitle: count_label(tally.stats.tracks, "track"),
                cover: tally.cover,
                page: Page::Folder(path),
                stats: tally.stats,
            })
            .collect();
        sort_groups(&mut folders, self.view);
        folders.extend(tracks(direct_songs));
        folders
    }

    pub fn artists(&self, view: PageView) -> Vec<Row> {
        let mut found = Gathered::new(|name| self.names(name));
        for song in self.songs {
            let tag = (song.artist.as_str(), song.album_artist.as_str());
            found.add(song, tag, || song.split_artists());
        }
        found.rows(view, |artist, tally| Row::Group {
            title: artist.clone(),
            subtitle: count_label(tally.stats.tracks, "track"),
            cover: self.cover(&format!("artist:{artist}"), tally.cover),
            page: Page::Artist(artist),
            stats: tally.stats,
        })
    }

    pub fn genres(&self, view: PageView) -> Vec<Row> {
        let mut found = Gathered::new(|name| self.names(name));
        for song in self.songs {
            found.add(song, (&song.genre, ""), || {
                let genres = song.split_genres();
                if genres.is_empty() {
                    vec![UNKNOWN_GENRE.into()]
                } else {
                    genres
                }
            });
        }
        found.rows(view, |genre, tally| Row::Group {
            title: genre.clone(),
            subtitle: count_label(tally.stats.tracks, "track"),
            cover: tally
                .cover
                .or_else(|| Some(Drawing::for_name(&format!("genre:{genre}")).path())),
            page: Page::Genre(genre),
            stats: tally.stats,
        })
    }

    pub fn playlists(&self, view: PageView) -> Vec<Row> {
        let mut rows = Vec::new();
        let by_id = self.by_id();
        for pl in &self.snapshot.playlists {
            if !self.names(&pl.name) {
                continue;
            }
            let mut tally = Tally::default();
            for song in pl.entries.iter().filter_map(|e| by_id.get(&e.song_id)) {
                tally.add(song);
            }
            rows.push(Row::Group {
                title: pl.name.clone(),
                subtitle: count_label(tally.stats.tracks, "track"),
                cover: Some(self.snapshot.list_cover(&format!("playlist:{}", pl.id))),
                page: Page::Playlist(pl.id),
                stats: tally.stats,
            });
        }
        if view.sort == SortKey::Default {
            // The library lists playlists by name; their ids follow the order of creation.
            rows.sort_by_key(|row| match row {
                Row::Group {
                    page: Page::Playlist(id),
                    ..
                } => *id,
                _ => 0,
            });
            if view.descending {
                rows.reverse();
            }
        } else {
            sort_groups(&mut rows, view);
        }
        rows
    }
}

pub fn album_rows<'a>(
    songs: impl IntoIterator<Item = &'a Arc<Song>>,
    folded_query: &str,
    view: PageView,
) -> Vec<Row> {
    let wanted = |title: &str, artist: &str| {
        folded_query.is_empty() || contains_folded(&format!("{title} {artist}"), folded_query)
    };
    // Albums that are not wanted have no tally.
    let mut groups: HashMap<(&str, &str), Option<Tally>> = HashMap::new();
    for song in songs {
        let (title, artist) = (&song.album, &song.album_artist);
        let album = groups
            .entry((title, artist))
            .or_insert_with(|| wanted(title, artist).then(Tally::default));
        if let Some(tally) = album {
            tally.add(song);
        }
    }
    let mut albums: Vec<_> = groups
        .into_iter()
        .filter_map(|((title, artist), tally)| {
            let tally = tally?;
            Some(Row::Group {
                title: title.to_owned(),
                subtitle: format!("{artist} · {}", count_label(tally.stats.tracks, "track")),
                cover: tally
                    .cover
                    .or_else(|| Some(Drawing::for_album(artist, title).path())),
                page: Page::Album(title.to_owned(), artist.to_owned()),
                stats: tally.stats,
            })
        })
        .collect();
    sort_groups(&mut albums, view);
    albums
}

/// Include albums containing the selected performer, including compilation records.
pub fn artist_albums(snapshot: &Snapshot, artist: &str, view: PageView) -> Vec<Row> {
    let albums: HashSet<_> = snapshot
        .songs
        .iter()
        .filter(|song| {
            crate::model::split_multi_value(&song.artist)
                .iter()
                .any(|a| a.eq_ignore_ascii_case(artist))
        })
        .map(|song| (&song.album, &song.album_artist))
        .collect();
    album_rows(
        snapshot
            .songs
            .iter()
            .filter(|song| albums.contains(&(&song.album, &song.album_artist))),
        "",
        view,
    )
}
