// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The menus of tracks, collections, and the selection.

use super::*;
use mixdio_core::trash;

pub(super) type Entry = (SharedString, Act);

fn entry(label: impl Into<SharedString>, act: Act) -> Entry {
    (label.into(), act)
}

/// Groups of menu entries for one track.
fn track_entries(song: &Song, place: Place, movable: bool, current: bool) -> Vec<Vec<Entry>> {
    let mut play = vec![
        entry("Play next", Act::PlayNext),
        entry("Add to queue", Act::Enqueue),
        entry("Start radio", Act::Radio),
    ];
    if current {
        play.push(entry("Stop after this track", Act::StopAfter));
    } else {
        play.insert(0, entry("Play", Act::Play));
    }
    let mut keep = vec![
        if song.favorite {
            entry("Remove from favorites", Act::Favorite(false))
        } else {
            entry("Add to favorites", Act::Favorite(true))
        },
        entry("Add to playlist…", Act::AddToPlaylist),
    ];
    if movable {
        keep.push(entry("Move up", Act::Move(-1)));
        keep.push(entry("Move down", Act::Move(1)));
    }
    if place.playlist.is_some() {
        keep.push(entry("Remove from playlist", Act::Remove));
    } else if place.queue_index.is_some() {
        keep.push(entry("Remove from queue", Act::Remove));
    }
    let mut go = vec![entry(
        "Go to album",
        Act::Go(Page::Album(song.album.clone(), song.album_artist.clone())),
    )];
    let artists = song.split_artists();
    let several = artists.len() > 1;
    // Compilations can credit dozens of people.
    go.extend(artists.into_iter().take(5).map(|artist| {
        let label = if several {
            format!("Go to {artist}")
        } else {
            "Go to artist".into()
        };
        entry(label, Act::Go(Page::Artist(artist)))
    }));
    go.push(entry("Show in folder", Act::Reveal));
    go.push(entry("Copy artist and title", Act::Copy));
    let mut groups = vec![
        play,
        keep,
        go,
        vec![
            entry("Edit tags", Act::EditTags),
            entry("Edit lyrics", Act::EditLyrics),
            entry("Measure loudness", Act::ReplayGain),
            entry("Track details", Act::Details),
        ],
    ];
    // Tracks of a sheet share one file.
    if !song.is_cue_track() {
        groups.push(vec![discard_entry()]);
    }
    groups
}

fn discard_entry() -> Entry {
    entry(format!("Move to {}…", trash::NAME), Act::Discard)
}

/// Groups of menu entries for a track the library does not have.
fn outside_entries(song: &Song, place: Place, current: bool) -> Vec<Vec<Entry>> {
    let mut groups = track_entries(song, place, place.queue_index.is_some(), current);
    for group in &mut groups {
        group.retain(|(_, act)| {
            !matches!(
                act,
                Act::Favorite(_)
                    | Act::AddToPlaylist
                    | Act::Go(_)
                    | Act::EditTags
                    | Act::EditLyrics
                    | Act::ReplayGain
                    | Act::Discard
            )
        });
    }
    if let Some(folder) = song.audio_path().parent() {
        let name = folder
            .file_name()
            .unwrap_or(folder.as_os_str())
            .to_string_lossy();
        groups[2].insert(
            0,
            entry(
                format!("Add folder {name} to library"),
                Act::AddFolder(folder.to_path_buf()),
            ),
        );
    }
    groups.retain(|group| !group.is_empty());
    groups
}

/// Groups of menu entries for a page that holds tracks.
fn collection_entries(page: &Page, custom_artwork: bool) -> Vec<Vec<Entry>> {
    let mut groups = vec![
        vec![
            entry("Play", Act::Play),
            entry("Shuffle", Act::Shuffle),
            entry("Play next", Act::PlayNext),
            entry("Add to queue", Act::Enqueue),
        ],
        vec![entry("Add to playlist…", Act::AddToPlaylist)],
    ];
    if matches!(
        page,
        Page::Album(..) | Page::Artist(_) | Page::Genre(_) | Page::Playlist(_) | Page::Folder(_)
    ) {
        groups[0].push(entry("Start radio", Act::Radio));
        groups[1].push(entry("Add tracks to favorites", Act::Favorite(true)));
    }
    let artwork = |group: &mut Vec<Entry>| {
        group.push(entry("Choose a cover…", Act::Artwork));
        if custom_artwork {
            group.push(entry("Reset the cover", Act::ResetArtwork));
        }
    };
    match page {
        Page::Album(_, artist) => {
            let artist = mixdio_core::model::split_multi_value(artist)
                .into_iter()
                .next();
            let mut go = Vec::new();
            if let Some(artist) = artist {
                go.push(entry("Go to artist", Act::Go(Page::Artist(artist))));
            }
            go.push(entry("Show in folder", Act::Reveal));
            groups.push(go);
            groups.push(vec![
                entry("Edit album tags", Act::EditTags),
                entry("Measure loudness", Act::ReplayGain),
            ]);
            groups.push(vec![discard_entry()]);
        }
        Page::Artist(_) => {
            let mut group = Vec::new();
            artwork(&mut group);
            groups.push(vec![
                entry("Edit tags together", Act::EditTags),
                entry("Measure loudness", Act::ReplayGain),
            ]);
            groups.push(group);
        }
        Page::Genre(_) => groups.push(vec![
            entry("Edit tags together", Act::EditTags),
            entry("Measure loudness", Act::ReplayGain),
        ]),
        Page::Playlist(_) => {
            let mut group = vec![
                entry("Rename…", Act::Rename),
                entry("Duplicate", Act::Duplicate),
                entry("Export M3U…", Act::Export),
            ];
            artwork(&mut group);
            groups.push(group);
            groups.push(vec![entry("Delete playlist…", Act::Delete)]);
        }
        Page::SmartPlaylist(id) => {
            groups[1].push(entry("Save as playlist", Act::SaveAsPlaylist));
            let mut group = Vec::new();
            artwork(&mut group);
            groups.push(group);
            if !id.starts_with("builtin:") {
                groups.push(vec![
                    entry("Edit mix…", Act::EditMix),
                    entry("Delete mix", Act::Delete),
                ]);
            }
        }
        Page::Folder(_) => groups.push(vec![
            entry("Open in file manager", Act::Reveal),
            entry("Measure loudness", Act::ReplayGain),
        ]),
        _ => {}
    }
    groups
}

/// Groups of menu entries for several things at once.
fn selection_entries(removable: Option<&'static str>, discardable: bool) -> Vec<Vec<Entry>> {
    let mut keep = vec![
        entry("Add to playlist…", Act::AddToPlaylist),
        entry("Add to favorites", Act::Favorite(true)),
        entry("Remove from favorites", Act::Favorite(false)),
    ];
    keep.extend(removable.map(|label| entry(label, Act::Remove)));
    let mut groups = vec![
        vec![
            entry("Play", Act::Play),
            entry("Shuffle", Act::Shuffle),
            entry("Play next", Act::PlayNext),
            entry("Add to queue", Act::Enqueue),
        ],
        keep,
        vec![
            entry("Edit tags together", Act::EditTags),
            entry("Measure loudness", Act::ReplayGain),
        ],
    ];
    if discardable {
        groups.push(vec![discard_entry()]);
    }
    groups
}

/// What a menu is about. Its entries are worked out when it opens, because every visible row has a
/// menu and hardly any are used. An entry that is part of a larger selection speaks for all of it.
#[derive(Clone)]
pub(super) enum MenuOf {
    Track {
        song: Arc<Song>,
        place: Place,
        selected: bool,
    },
    Collection {
        page: Page,
        selected: bool,
    },
    Selection,
}

impl MenuOf {
    pub fn track(song: &Arc<Song>, place: Place, selected: bool) -> Self {
        Self::Track {
            song: Arc::clone(song),
            place,
            selected,
        }
    }

    pub fn collection(page: &Page, selected: bool) -> Self {
        Self::Collection {
            page: page.clone(),
            selected,
        }
    }

    /// The same menu, or that of everything selected if this is only one of several.
    pub fn resolved(&self, app: &MusicApp) -> Self {
        match self {
            Self::Track { selected: true, .. } | Self::Collection { selected: true, .. }
                if app.selection.len() > 1 =>
            {
                Self::Selection
            }
            menu => menu.clone(),
        }
    }

    pub fn target(self) -> Target {
        match self {
            Self::Track { song, place, .. } => Target::Track(song, place),
            Self::Collection { page, .. } => Target::Collection(page),
            Self::Selection => Target::Selection,
        }
    }

    pub fn entries(&self, app: &MusicApp) -> Vec<Vec<Entry>> {
        match self {
            Self::Track { song, place, .. } => {
                // The queue always has its own order, wherever its tracks are shown.
                let movable =
                    place.queue_index.is_some() || (place.playlist.is_some() && app.can_reorder());
                let current = match place.queue_index {
                    Some(index) => app.queue.current_index() == Some(index),
                    None => app.queue.current().is_some_and(|other| other.id == song.id),
                };
                let current = current && app.is_playing;
                if song.is_outside() {
                    outside_entries(song, *place, current)
                } else {
                    track_entries(song, *place, movable, current)
                }
            }
            Self::Collection { page, .. } => {
                let artwork = &app.snapshot.artwork;
                let custom =
                    actions::artwork_key(page).is_some_and(|key| artwork.contains_key(&key));
                collection_entries(page, custom)
            }
            Self::Selection => selection_entries(app.removable_label(), app.selects_files()),
        }
    }
}

/// Fill a menu with entries that apply to a target.
pub(super) fn fill(
    mut menu: PopupMenu,
    groups: Vec<Vec<Entry>>,
    target: &Target,
    view: &WeakEntity<MusicApp>,
) -> PopupMenu {
    for (index, group) in groups.into_iter().enumerate() {
        if index > 0 {
            menu = menu.separator();
        }
        for (label, act) in group {
            let (view, target) = (view.clone(), target.clone());
            menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.act(act.clone(), &target, window, cx);
                });
            }));
        }
    }
    menu
}

impl MusicApp {
    /// The menu of an entry of the current list.
    pub(super) fn menu_of_entry(&self, index: usize) -> Option<MenuOf> {
        let row = self.listed().get(index)?;
        let selected = self.selection.contains(row);
        match row {
            Row::Song {
                song,
                entry,
                queue_index,
            } => Some(MenuOf::track(
                song,
                self.place_of(*entry, *queue_index),
                selected,
            )),
            Row::Group { page, .. } => Some(MenuOf::collection(page, selected)),
            Row::Heading(_) => None,
        }
    }

    /// What removing means on this page, if anything.
    pub(in crate::ui) fn removable_label(&self) -> Option<&'static str> {
        match self.page {
            Page::Playlist(_) => Some("Remove from playlist"),
            Page::Queue => Some("Remove from queue"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The interface toolkit exports a `test` attribute of its own.
    use core::prelude::v1::test;

    fn labels(groups: Vec<Vec<Entry>>) -> Vec<String> {
        assert!(groups.iter().all(|group| !group.is_empty()));
        groups
            .into_iter()
            .flatten()
            .map(|(label, _)| label.to_string())
            .collect()
    }

    #[test]
    fn every_collection_can_be_played_queued_and_kept() {
        for page in [
            Page::Album("Album".into(), "Artist".into()),
            Page::Artist("Artist".into()),
            Page::Genre("Genre".into()),
            Page::Playlist(1),
            Page::SmartPlaylist("builtin:daily".into()),
            Page::SmartPlaylist("mine".into()),
            Page::Folder("/music".into()),
            Page::Library,
        ] {
            let labels = labels(collection_entries(&page, true));
            for action in [
                "Play",
                "Shuffle",
                "Play next",
                "Add to queue",
                "Add to playlist…",
            ] {
                assert!(
                    labels.iter().any(|label| label == action),
                    "{page:?}: {action}"
                );
            }
        }
    }

    #[test]
    fn built_in_mixes_cannot_be_deleted() {
        let builtin = labels(collection_entries(
            &Page::SmartPlaylist("builtin:daily".into()),
            false,
        ));
        assert!(!builtin.iter().any(|label| label.contains("Delete")));
        let custom = labels(collection_entries(
            &Page::SmartPlaylist("mine".into()),
            false,
        ));
        assert!(custom.iter().any(|label| label == "Delete mix"));
    }

    #[test]
    fn only_files_can_go_to_the_trash() {
        let discards = |groups: Vec<Vec<Entry>>| {
            let mut entries = groups.into_iter().flatten();
            entries.any(|(_, act)| matches!(act, Act::Discard))
        };
        let mut sheet = Song::default();
        sheet.details.cue_audio_path = Some("album.flac".into());
        assert!(!discards(track_entries(
            &sheet,
            Place::default(),
            false,
            false
        )));
        assert!(!discards(collection_entries(&Page::Playlist(1), false)));
        assert!(!discards(outside_entries(
            &Song::default(),
            Place::default(),
            false
        )));
        assert!(!discards(selection_entries(None, false)));
        assert!(discards(selection_entries(None, true)));
    }

    #[test]
    fn track_menus_offer_what_their_place_allows() {
        let song = Song {
            artist: "First; Second".into(),
            ..Default::default()
        };
        let library = labels(track_entries(&song, Place::default(), false, false));
        assert!(
            !library
                .iter()
                .any(|label| label.starts_with("Remove") || label == "Move up")
        );
        assert!(
            library.contains(&"Go to First".into()) && library.contains(&"Go to Second".into())
        );
        assert_eq!(library.last(), Some(&discard_entry().0.to_string()));
        let queued = Place {
            queue_index: Some(0),
            playlist: None,
        };
        let queued = labels(track_entries(&song, queued, true, true));
        for action in ["Remove from queue", "Move up", "Stop after this track"] {
            assert!(queued.iter().any(|label| label == action), "{action}");
        }
    }
}
