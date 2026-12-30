// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What can be done with a track, a collection, or everything selected. Menus, the selection bar,
//! the keyboard, and dragging all name a [`Target`] and carry out the same [`Act`]s.

use super::*;

/// Where a track is shown, for actions on that place rather than on the track.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Place {
    pub queue_index: Option<usize>,
    /// Playlist and entry.
    pub playlist: Option<(i64, i64)>,
}

#[derive(Clone, Debug)]
pub(super) enum Target {
    Track(Arc<Song>, Place),
    Collection(Page),
    /// Whatever is selected when the action runs.
    Selection,
}

#[derive(Clone, Debug)]
pub(super) enum Act {
    Play,
    Shuffle,
    PlayNext,
    Enqueue,
    Radio,
    StopAfter,
    Favorite(bool),
    AddToPlaylist,
    Move(isize),
    Remove,
    Go(Page),
    Reveal,
    /// Copy the artist and title as text.
    Copy,
    /// Add the folder of a track opened from outside the library.
    AddFolder(PathBuf),
    EditTags,
    EditLyrics,
    ReplayGain,
    Details,
    Rename,
    Duplicate,
    Export,
    SaveAsPlaylist,
    EditMix,
    Delete,
    Artwork,
    ResetArtwork,
    /// Move the music files to the trash, after a question.
    Discard,
}

impl MusicApp {
    /// Every track of a page, in the order the page shows them. A folder includes its subfolders.
    pub(in crate::ui) fn songs_of(&self, page: &Page) -> Vec<Arc<Song>> {
        if let Page::Folder(folder) = page {
            let mut songs: Vec<_> = self
                .snapshot
                .songs
                .iter()
                .filter(|song| song.path.starts_with(folder))
                .cloned()
                .collect();
            songs.sort_by_cached_key(|song| {
                mixdio_core::text::natural_key(&song.path.to_string_lossy())
            });
            return songs;
        }
        visible_songs(&build_rows(
            &self.snapshot,
            page,
            "",
            &self.queue,
            &self.preferences,
        ))
    }

    pub(in crate::ui) fn target_songs(&self, target: &Target) -> Vec<Arc<Song>> {
        match target {
            Target::Track(song, _) => vec![Arc::clone(song)],
            Target::Collection(page) if *page == self.page => self.page_songs(),
            Target::Collection(page) => self.songs_of(page),
            Target::Selection => self.selected_songs(),
        }
    }

    /// Every track the current page stands for, with its filter applied.
    pub(in crate::ui) fn page_songs(&self) -> Vec<Arc<Song>> {
        if self.page == Page::Search {
            return self.visible_songs();
        }
        let mut songs = Vec::new();
        for row in &self.rows {
            match row {
                Row::Song { song, .. } => songs.push(Arc::clone(song)),
                Row::Group { page, .. } => songs.extend(self.songs_of(page)),
                Row::Heading(_) => {}
            }
        }
        songs
    }

    pub(in crate::ui) fn act(
        &mut self,
        act: Act,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match act {
            Act::Play => match target {
                Target::Track(song, place) => self.play_track(song, *place),
                _ => self.play_songs(self.target_songs(target), false, cx),
            },
            Act::Shuffle => self.play_songs(self.target_songs(target), true, cx),
            Act::PlayNext => self.play_next(self.target_songs(target)),
            Act::Enqueue => self.enqueue(None, self.target_songs(target)),
            Act::Radio => match target {
                Target::Track(song, _) => self.start_radio(Arc::clone(song), None),
                Target::Collection(page) => {
                    let songs = self.target_songs(target);
                    if let Some(seed) = mixdio_core::radio::seed_of(&songs) {
                        let title = self.page_title(page);
                        self.start_radio(Arc::clone(seed), Some(title));
                    }
                }
                Target::Selection => {}
            },
            Act::Copy => {
                if let Target::Track(song, _) = target {
                    let text = if song.artist.is_empty() || song.artist == "Unknown Artist" {
                        song.title.clone()
                    } else {
                        format!("{} - {}", song.artist, song.title)
                    };
                    self.status = format!("Copied {text}.");
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            Act::StopAfter => self.stop_after_track(),
            Act::Favorite(on) => {
                let songs = self.target_songs(target);
                let Some(ids) = self.library_ids(&songs) else {
                    return cx.notify();
                };
                if ids.len() > 1 {
                    let count = count_label(ids.len(), "track");
                    self.status = if on {
                        format!("Added {count} to favorites.")
                    } else {
                        format!("Removed {count} from favorites.")
                    };
                }
                self.send_library(LibraryCommand::SetFavorites(ids, on));
            }
            Act::AddToPlaylist => {
                let songs = self.target_songs(target);
                if let Some(ids) = self.library_ids(&songs) {
                    self.choose_playlist(ids, window, cx);
                }
            }
            Act::Move(by) => {
                if let Target::Track(_, place) = target {
                    self.move_row(*place, by, cx);
                }
            }
            Act::Remove => match target {
                Target::Track(_, place) => self.remove_place(*place),
                Target::Selection => self.remove_selected(),
                Target::Collection(_) => {}
            },
            Act::Go(page) => self.navigate(page, window, cx),
            Act::Reveal => match target {
                Target::Collection(Page::Folder(folder)) => cx.reveal_path(folder),
                _ => {
                    if let Some(song) = self.target_songs(target).first() {
                        cx.reveal_path(song.audio_path());
                    }
                }
            },
            Act::AddFolder(folder) => self.add_folder(folder),
            Act::EditTags => self.edit_tags(target, window, cx),
            Act::EditLyrics => {
                if let Target::Track(song, _) = target
                    && self.library_ids(std::slice::from_ref(song)).is_some()
                {
                    self.navigate(Page::LyricsEditor(song.id), window, cx);
                }
            }
            Act::ReplayGain => {
                let songs = self.target_songs(target);
                let Some(song_ids) = self.library_ids(&songs) else {
                    return cx.notify();
                };
                if song_ids.is_empty() {
                    self.status = "There are no tracks here to measure.".into();
                } else if self.scanning || self.file_work.is_some() {
                    self.status = "Wait for the current work on your files to finish.".into();
                } else {
                    self.library.cancel.store(false, Ordering::Relaxed);
                    self.file_work = Some(FileProgress {
                        task: Task::Loudness,
                        done: 0,
                        total: song_ids.len(),
                        current: String::new(),
                    });
                    self.status = format!(
                        "Measuring the loudness of {}…",
                        count_label(song_ids.len(), "track")
                    );
                    self.send_library(LibraryCommand::ScanReplayGain {
                        album_mode: !matches!(target, Target::Track(..)),
                        song_ids,
                    });
                }
            }
            Act::Discard => {
                let songs = self.target_songs(target);
                self.ask_to_discard(songs, window, cx);
            }
            Act::Details => {
                if let Target::Track(song, _) = target {
                    // Its remaining tags follow in a moment.
                    self.send_library(LibraryCommand::ReadSong(song.id));
                    self.open_overlay(Overlay::Details(Box::new((**song).clone())), window, cx);
                }
            }
            Act::Rename
            | Act::Duplicate
            | Act::Export
            | Act::SaveAsPlaylist
            | Act::EditMix
            | Act::Delete
            | Act::Artwork
            | Act::ResetArtwork => {
                if let Target::Collection(page) = target {
                    self.manage_collection(&act, page, window, cx);
                }
            }
        }
        cx.notify();
    }

    fn manage_collection(
        &mut self,
        act: &Act,
        page: &Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (act, page) {
            (Act::Rename, Page::Playlist(id)) => {
                let name = self.playlist_label(*id);
                self.playlist_name
                    .update(cx, |input, cx| input.set_value(name, window, cx));
                self.open_overlay(Overlay::RenamePlaylist(*id), window, cx);
            }
            (Act::Duplicate, Page::Playlist(id)) => {
                let name = format!("{} copy", self.playlist_label(*id));
                let songs = self
                    .snapshot
                    .playlists
                    .iter()
                    .find(|playlist| playlist.id == *id)
                    .map(|playlist| playlist.entries.iter().map(|e| e.song_id).collect())
                    .unwrap_or_default();
                self.status = format!("Created {name}.");
                self.send_library(LibraryCommand::CreatePlaylistWith {
                    name,
                    songs,
                    cover: self
                        .snapshot
                        .artwork
                        .get(&format!("playlist:{id}"))
                        .cloned(),
                });
            }
            (Act::SaveAsPlaylist, page) => {
                let songs = self.songs_of(page).iter().map(|song| song.id).collect();
                let name = self.page_title(page);
                self.status = format!("Saved {name} as a playlist.");
                self.send_library(LibraryCommand::CreatePlaylistWith {
                    name,
                    songs,
                    cover: None,
                });
            }
            (Act::Export, Page::Playlist(id)) => {
                self.pick_file(file_tasks::FileTask::ExportPlaylist(*id, true));
            }
            (Act::EditMix, Page::SmartPlaylist(id)) => {
                self.edit_smart_mix(Some(id.clone()), String::new(), window, cx);
            }
            (Act::Delete, Page::Playlist(id)) => {
                self.open_overlay(Overlay::DeletePlaylist(*id), window, cx);
            }
            (Act::Delete, Page::SmartPlaylist(id)) => {
                self.delete_smart_mix(id);
                if self.page == *page {
                    self.navigate(Page::Home, window, cx);
                }
            }
            (Act::Artwork, page) => {
                let choices = self.first_covers(page);
                self.open_overlay(Overlay::Cover(page.clone(), choices), window, cx);
            }
            (Act::ResetArtwork, page) => {
                if let Some(key) = artwork_key(page) {
                    self.send_library(LibraryCommand::SetArtwork(key, None));
                }
            }
            _ => {}
        }
    }

    fn playlist_label(&self, id: i64) -> String {
        self.page_title(&Page::Playlist(id))
    }

    fn edit_tags(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) {
        let mut songs = self.target_songs(target);
        if self.library_ids(&songs).is_none() {
            return;
        }
        songs.retain(|song| !song.is_outside());
        // Sheets define their tracks, so there is no file of their own to write to.
        let ids: Vec<_> = songs
            .iter()
            .filter(|song| !song.is_cue_track())
            .map(|song| song.id)
            .collect();
        match ids[..] {
            [] if songs.is_empty() => {}
            [] => {
                self.status =
                    "CUE tracks are defined by their .cue sheet and cannot be edited.".into();
            }
            [id] => self.open_metadata(id, window, cx),
            _ => self.navigate(Page::BatchMetadata(ids), window, cx),
        }
    }

    /// Play a track where it is: from its list, from its place in the queue, or by itself.
    fn play_track(&mut self, song: &Arc<Song>, place: Place) {
        if let Some(index) = place.queue_index {
            if self.queue.select(index).is_none() {
                return;
            }
        } else {
            let songs = self.visible_songs();
            let index = match place.playlist {
                Some((_, entry)) => self
                    .rows
                    .iter()
                    .filter(|row| matches!(row, Row::Song { .. }))
                    .position(|row| matches!(row, Row::Song { entry: Some(e), .. } if *e == entry)),
                None => songs.iter().position(|other| other.id == song.id),
            };
            match index {
                Some(index) => self.queue.replace(songs, index),
                None => self.queue.replace(vec![Arc::clone(song)], 0),
            }
            self.selection.clear_queued();
            self.clear_undo_queue();
        }
        self.load_current();
        self.queue_changed();
    }

    pub(in crate::ui) fn play_next(&mut self, songs: Vec<Arc<Song>>) {
        self.status = match &songs[..] {
            [] => "There is nothing to play here.".into(),
            [song] => format!("{} plays next.", song.title),
            _ => format!("{} play next.", count_label(songs.len(), "track")),
        };
        if !songs.is_empty() {
            self.queue.play_all_next(songs);
            self.selection.clear_queued();
            self.clear_undo_queue();
            self.persist_queue();
            self.queue_changed();
        }
    }

    /// Add to the end of the queue, or at a place in it.
    pub(in crate::ui) fn enqueue(&mut self, at: Option<usize>, songs: Vec<Arc<Song>>) {
        self.status = match &songs[..] {
            [] => "There is nothing to add here.".into(),
            [song] => format!("Added {} to the queue.", song.title),
            _ => format!("Added {} to the queue.", count_label(songs.len(), "track")),
        };
        if !songs.is_empty() {
            let at = at.unwrap_or(self.queue.len());
            self.queue.insert_at(at, songs);
            self.selection.clear_queued();
            self.clear_undo_queue();
            self.persist_queue();
            self.queue_changed();
        }
    }

    /// Add tracks to a playlist and say so.
    pub(in crate::ui) fn add_to_playlist(&mut self, playlist: i64, songs: Vec<i64>) {
        if songs.is_empty() {
            self.status = "There is nothing to add here.".into();
            return;
        }
        self.clear_undo_playlist(Some(playlist));
        self.status = format!(
            "Added {} to {}.",
            count_label(songs.len(), "track"),
            self.playlist_label(playlist)
        );
        self.send_library(LibraryCommand::AddManyToPlaylist(playlist, songs));
    }

    fn choose_playlist(&mut self, songs: Vec<i64>, window: &mut Window, cx: &mut Context<Self>) {
        if songs.is_empty() {
            self.status = "There is nothing to add here.".into();
            return;
        }
        self.playlist_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.open_overlay(Overlay::AddToPlaylist(songs), window, cx);
    }

    pub(in crate::ui) fn remove_place(&mut self, place: Place) {
        if let Some((playlist, entry)) = place.playlist {
            self.remove_playlist_entries(playlist, &[entry]);
        } else if let Some(index) = place.queue_index {
            self.remove_from_queue(&[index]);
        }
    }

    pub(in crate::ui) fn move_row(&mut self, place: Place, by: isize, cx: &mut Context<Self>) {
        if let Some(position) = place.queue_index {
            self.queue
                .move_to(position, position.saturating_add_signed(by));
            self.selection.clear_queued();
            self.clear_undo_queue();
            self.persist_queue();
            self.queue_changed();
        } else if let Some((playlist, entry)) = place.playlist {
            self.clear_undo_playlist(Some(playlist));
            self.send_library(LibraryCommand::MoveEntry(playlist, entry, by));
        }
        cx.notify();
    }
}

/// Key of artwork chosen for a page instead of its first cover.
pub(super) fn artwork_key(page: &Page) -> Option<String> {
    match page {
        Page::Artist(name) => Some(format!("artist:{name}")),
        Page::Playlist(id) => Some(format!("playlist:{id}")),
        Page::SmartPlaylist(id) => Some(format!("mix:{id}")),
        _ => None,
    }
}
