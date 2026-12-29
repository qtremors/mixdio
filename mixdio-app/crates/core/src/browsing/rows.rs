// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The rows of each page, built without UI state, I/O, or changes to the library.

use super::{BrowsePage as Page, BrowseRow as Row, GroupStats};
use crate::{
    model::{Snapshot, Song, count_label},
    queue::Queue,
    settings::Preferences,
    smart,
    text::{Words, contains_folded, fold, natural_key},
    views::{GroupLabel, PageView, SortKey, ViewKind, sort_collections, sort_songs},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

pub fn search_rank(song: &Song, query: &str) -> u8 {
    rank(song, &fold(query.trim()))
}

fn rank(song: &Song, query: &str) -> u8 {
    let title = fold(&song.title);
    if title == query {
        0
    } else if title.starts_with(query) {
        1
    } else if fold(&song.artist) == query || fold(&song.album) == query {
        2
    } else if title.contains(query) {
        3
    } else {
        4
    }
}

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

/// Order collections that accompany tracks, such as search results, by name.
fn sort_by_name(rows: &mut [Row]) {
    let view = PageView {
        sort: SortKey::Title,
        descending: false,
        ..ViewKind::Albums.default_view()
    };
    sort_groups(rows, view);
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

/// Artist credits, split once per distinct pair of tags instead of once per song.
#[derive(Default)]
struct ArtistCredits<'a>(HashMap<(&'a str, &'a str), Vec<String>>);

impl<'a> ArtistCredits<'a> {
    fn of(&mut self, song: &'a Song) -> &[String] {
        self.0
            .entry((&song.artist, &song.album_artist))
            .or_insert_with(|| song.split_artists())
    }
}

/// Rows of a page that match a query, in the order chosen for that kind of page.
pub fn build_rows(
    snapshot: &Snapshot,
    page: &Page,
    query: &str,
    queue: &Queue,
    preferences: &Preferences,
) -> Vec<Row> {
    let view = ViewKind::of(page).map_or_else(
        || ViewKind::Songs.default_view(),
        |kind| preferences.view(kind),
    );
    let request = Request {
        snapshot,
        songs: &snapshot.songs,
        preferences,
        view,
        folded: fold(query.trim()),
        words: Words::new(query),
    };
    match page {
        Page::FolderBrowser => request.roots(),
        Page::Folder(folder) => request.folder(folder),
        Page::Albums => album_rows(&snapshot.songs, &request.folded, view),
        Page::Artists => request.artists(),
        Page::Genres => request.genres(),
        Page::Playlists => request.playlists(),
        Page::Playlist(id) => request.playlist(*id),
        Page::SmartPlaylist(id) => request.mix(id),
        Page::Search => request.search(query),
        Page::Queue => request.queue(queue),
        Page::Issue(issue) => {
            let mut found = issue.find(&snapshot.songs);
            found.retain(|song| song.matches_words(&request.words));
            reorder(&mut found, view);
            tracks(found)
        }
        Page::Home
        | Page::Listening
        | Page::CheckUp
        | Page::Folders
        | Page::Settings
        | Page::Lyrics
        | Page::Metadata(_)
        | Page::BatchMetadata(_)
        | Page::LyricsEditor(_) => Vec::new(),
        Page::Library | Page::Recent => request.songs(|_| true),
        Page::Favorites => request.songs(|song| song.favorite),
        Page::MostPlayed => request.songs(|song| song.play_count > 0),
        Page::RecentlyPlayed => request.songs(|song| song.last_played.is_some()),
        Page::Album(album, artist) => request.album(album, artist),
        Page::Artist(artist) => request.songs(|song| song.has_artist(artist)),
        Page::Genre(genre) => request.songs(|song| {
            let genres = song.split_genres();
            (genre == UNKNOWN_GENRE && genres.is_empty())
                || genres.iter().any(|g| g.eq_ignore_ascii_case(genre))
        }),
    }
}

const UNKNOWN_GENRE: &str = "Unknown genre";

fn tracks(songs: Vec<Arc<Song>>) -> Vec<Row> {
    songs.into_iter().map(Row::song).collect()
}

/// What a page is built from.
struct Request<'a> {
    snapshot: &'a Snapshot,
    songs: &'a [Arc<Song>],
    preferences: &'a Preferences,
    view: PageView,
    /// The query, to compare names with.
    folded: String,
    /// The query, to look for in tracks.
    words: Words,
}

impl<'a> Request<'a> {
    fn by_id(&self) -> HashMap<i64, &'a Arc<Song>> {
        self.songs.iter().map(|song| (song.id, song)).collect()
    }

    fn names(&self, name: &str) -> bool {
        contains_folded(name, &self.folded)
    }

    /// Artwork chosen for a collection, or else what its tracks have.
    fn cover(&self, key: &str, own: Option<PathBuf>) -> Option<PathBuf> {
        self.snapshot.artwork.get(key).cloned().or(own)
    }

    /// Tracks that belong to the page, in its order.
    fn songs(&self, belongs: impl Fn(&Song) -> bool) -> Vec<Row> {
        let mut selected = self.selected(belongs);
        sort_songs(&mut selected, self.view.sort, self.view.descending);
        tracks(selected)
    }

    fn selected(&self, belongs: impl Fn(&Song) -> bool) -> Vec<Arc<Song>> {
        self.songs
            .iter()
            .filter(|song| belongs(song) && song.matches_words(&self.words))
            .cloned()
            .collect()
    }

    fn album(&self, album: &str, artist: &str) -> Vec<Row> {
        let belongs = |song: &Song| song.album == album && song.album_artist == artist;
        if self.view.sort != SortKey::Default {
            return self.songs(belongs);
        }
        let mut selected = self.selected(belongs);
        selected.sort_by_cached_key(|song| {
            (
                song.disc.unwrap_or(1),
                song.track.unwrap_or(0),
                natural_key(&song.title),
            )
        });
        if self.view.descending {
            selected.reverse();
        }
        tracks(selected)
    }

    /// Music folders. Browsing starts at them and never walks other places on the disk.
    fn roots(&self) -> Vec<Row> {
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
            for song in self.songs.iter().filter(|s| s.path.starts_with(root)) {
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

    fn folder(&self, folder: &Path) -> Vec<Row> {
        let mut children = BTreeMap::<PathBuf, Tally>::new();
        let mut direct_songs = Vec::new();
        for song in self.songs {
            if let Ok(relative) = song.path.strip_prefix(folder) {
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

    fn artists(&self) -> Vec<Row> {
        let mut credits = ArtistCredits::default();
        let mut groups: HashMap<String, Tally> = HashMap::new();
        for song in self.songs {
            for artist in credits.of(song) {
                if let Some(tally) = groups.get_mut(artist) {
                    tally.add_with_album(song);
                } else {
                    let tally = groups.entry(artist.clone()).or_default();
                    tally.add_with_album(song);
                }
            }
        }
        let mut rows: Vec<_> = groups
            .into_iter()
            .filter(|(artist, _)| self.names(artist))
            .map(|(artist, tally)| Row::Group {
                title: artist.clone(),
                subtitle: count_label(tally.stats.tracks, "track"),
                cover: self.cover(&format!("artist:{artist}"), tally.cover),
                page: Page::Artist(artist),
                stats: tally.stats,
            })
            .collect();
        sort_groups(&mut rows, self.view);
        rows
    }

    fn genres(&self) -> Vec<Row> {
        let mut groups: BTreeMap<String, Tally> = BTreeMap::new();
        for song in self.songs {
            let genres = song.split_genres();
            if genres.is_empty() {
                groups
                    .entry(UNKNOWN_GENRE.into())
                    .or_default()
                    .add_with_album(song);
            } else {
                for genre in genres {
                    groups.entry(genre).or_default().add_with_album(song);
                }
            }
        }
        let mut rows: Vec<_> = groups
            .into_iter()
            .filter(|(genre, _)| self.names(genre))
            .map(|(genre, tally)| Row::Group {
                title: genre.clone(),
                subtitle: count_label(tally.stats.tracks, "track"),
                cover: tally.cover,
                page: Page::Genre(genre),
                stats: tally.stats,
            })
            .collect();
        sort_groups(&mut rows, self.view);
        rows
    }

    fn playlists(&self) -> Vec<Row> {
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
                cover: self.cover(&format!("playlist:{}", pl.id), tally.cover),
                page: Page::Playlist(pl.id),
                stats: tally.stats,
            });
        }
        if self.view.sort == SortKey::Default {
            // The library lists playlists by name; their ids follow the order of creation.
            rows.sort_by_key(|row| match row {
                Row::Group {
                    page: Page::Playlist(id),
                    ..
                } => *id,
                _ => 0,
            });
            if self.view.descending {
                rows.reverse();
            }
        } else {
            sort_groups(&mut rows, self.view);
        }
        rows
    }

    fn playlist(&self, id: i64) -> Vec<Row> {
        let by_id = self.by_id();
        let Some(pl) = self.snapshot.playlists.iter().find(|pl| pl.id == id) else {
            return Vec::new();
        };
        let mut entries: Vec<_> = pl
            .entries
            .iter()
            .filter_map(|entry| Some((entry.id, *by_id.get(&entry.song_id)?)))
            .filter(|(_, song)| song.matches_words(&self.words))
            .collect();
        match self.view.sort {
            SortKey::Default if self.view.descending => entries.reverse(),
            SortKey::Default => {}
            _ => {
                // A playlist can hold a track twice, so sort tracks and match entries up.
                let mut songs: Vec<_> = entries.iter().map(|(_, song)| Arc::clone(song)).collect();
                songs.sort_unstable_by_key(|song| song.id);
                songs.dedup_by_key(|song| song.id);
                sort_songs(&mut songs, self.view.sort, self.view.descending);
                let place: HashMap<i64, usize> = songs
                    .iter()
                    .enumerate()
                    .map(|(place, song)| (song.id, place))
                    .collect();
                entries.sort_by_key(|(_, song)| place[&song.id]);
            }
        }
        entries
            .into_iter()
            .map(|(entry, song)| Row::Song {
                song: Arc::clone(song),
                entry: Some(entry),
                queue_index: None,
            })
            .collect()
    }

    fn mix(&self, id: &str) -> Vec<Row> {
        let all = smart::all_smart_playlists(&self.preferences.smart_playlists);
        let Some(mix) = all.iter().find(|mix| mix.id == id) else {
            return Vec::new();
        };
        let query = smart::Query::parse(&mix.query);
        let mut selected = query.select(self.songs);
        selected.retain(|song| song.matches_words(&self.words));
        if self.view.sort == SortKey::Default && !query.is_ordered() {
            sort_songs(&mut selected, SortKey::Title, self.view.descending);
        } else {
            reorder(&mut selected, self.view);
        }
        tracks(selected)
    }

    fn queue(&self, queue: &Queue) -> Vec<Row> {
        queue
            .ordered()
            .into_iter()
            .enumerate()
            .filter(|(_, song)| song.matches_words(&self.words))
            .map(|(index, song)| Row::Song {
                song,
                entry: None,
                queue_index: Some(index),
            })
            .collect()
    }

    /// Everything with a matching name, by kind, followed by the matching tracks.
    fn search(&self, query: &str) -> Vec<Row> {
        if self.folded.is_empty() {
            return Vec::new();
        }
        let mut rows = self.found_artists_and_albums();
        rows.extend(named_kind("Playlist", self.playlists()));
        let mut genres = self.genres();
        genres.retain(|row| !matches!(row, Row::Group { title, .. } if title == UNKNOWN_GENRE));
        rows.extend(named_kind("Genre", genres));
        let query = smart::Query::parse(query);
        let mut selected = query.select(self.songs);
        if self.view.sort == SortKey::Default && !query.is_ordered() {
            selected.sort_by_cached_key(|s| (rank(s, &self.folded), natural_key(&s.title)));
        }
        reorder(&mut selected, self.view);
        rows.extend(tracks(selected));
        rows
    }

    fn found_artists_and_albums(&self) -> Vec<Row> {
        let mut credits = ArtistCredits::default();
        // `None` marks names already checked that do not match.
        let mut albums: BTreeMap<(&str, &str), Option<Tally>> = BTreeMap::new();
        let mut artists: BTreeMap<String, Option<PathBuf>> = BTreeMap::new();
        for song in self.songs {
            if let Some(tally) = albums
                .entry((&song.album, &song.album_artist))
                .or_insert_with(|| {
                    contains_folded(
                        &format!("{} {}", song.album, song.album_artist),
                        &self.folded,
                    )
                    .then(Tally::default)
                })
            {
                tally.add(song);
            }
            for artist in credits.of(song) {
                if contains_folded(artist, &self.folded) {
                    let cover = artists
                        .entry(artist.clone())
                        .or_insert_with(|| self.cover(&format!("artist:{artist}"), None));
                    if cover.is_none() {
                        cover.clone_from(&song.cover);
                    }
                }
            }
        }
        let mut rows: Vec<_> = artists
            .into_iter()
            .map(|(artist, cover)| Row::Group {
                title: artist.clone(),
                subtitle: "Artist".into(),
                cover,
                page: Page::Artist(artist),
                stats: GroupStats::default(),
            })
            .collect();
        sort_by_name(&mut rows);
        let mut matching: Vec<_> = albums
            .into_iter()
            .filter_map(|((album, artist), tally)| {
                let tally = tally?;
                Some(Row::Group {
                    title: album.to_owned(),
                    subtitle: format!("Album · {artist}"),
                    cover: tally.cover,
                    page: Page::Album(album.to_owned(), artist.to_owned()),
                    stats: tally.stats,
                })
            })
            .collect();
        sort_by_name(&mut matching);
        rows.extend(matching);
        rows
    }
}

/// Rows of a kind of collection among other search results, which say what they are.
fn named_kind(kind: &str, mut rows: Vec<Row>) -> Vec<Row> {
    for row in &mut rows {
        if let Row::Group { subtitle, .. } = row {
            *subtitle = format!("{kind} · {subtitle}");
        }
    }
    sort_by_name(&mut rows);
    rows
}

/// Apply a chosen order to tracks that already have one of their own.
fn reorder(songs: &mut [Arc<Song>], view: PageView) {
    match view.sort {
        SortKey::Default if view.descending => songs.reverse(),
        SortKey::Default => {}
        key => sort_songs(songs, key, view.descending),
    }
}

fn album_rows<'a>(
    songs: impl IntoIterator<Item = &'a Arc<Song>>,
    folded_query: &str,
    view: PageView,
) -> Vec<Row> {
    let mut groups: HashMap<(&str, &str), Tally> = HashMap::new();
    for song in songs {
        let album = groups.entry((&song.album, &song.album_artist)).or_default();
        album.add(song);
    }
    let mut albums: Vec<_> = groups
        .into_iter()
        .filter(|((title, artist), _)| {
            folded_query.is_empty() || contains_folded(&format!("{title} {artist}"), folded_query)
        })
        .map(|((title, artist), album)| Row::Group {
            title: title.to_owned(),
            subtitle: format!("{artist} · {}", count_label(album.stats.tracks, "track")),
            cover: album.cover,
            page: Page::Album(title.to_owned(), artist.to_owned()),
            stats: album.stats,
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
