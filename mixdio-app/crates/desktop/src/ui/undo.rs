// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Take back the most recent removal from a playlist, the queue, or smart mixes, or a reset of the sound.

use super::*;
use mixdio_core::{playback::effects::Effects, smart::SmartPlaylist};

enum Action {
    Playlist {
        name: String,
        songs: Vec<i64>,
        cover: Option<PathBuf>,
    },
    /// Tracks and the places they had, first to last.
    Entries {
        playlist: i64,
        songs: Vec<(i64, usize)>,
    },
    /// The queue and the position within its current track.
    Queue(Box<Queue>, f64),
    SmartMix(usize, SmartPlaylist),
    /// The effects and the playback speed.
    Sound(Box<Effects>, f32),
}

/// The last change that can be taken back.
pub(super) struct Undo {
    action: Action,
    /// Shown when the change was made. The Undo button accompanies this notice.
    message: String,
}

impl MusicApp {
    fn remember(&mut self, action: Action, message: String) {
        self.status.clone_from(&message);
        self.undo = Some(Undo { action, message });
    }

    /// Whether the visible notice describes a change that can still be taken back.
    pub(in crate::ui) fn can_undo_notice(&self) -> bool {
        self.undo
            .as_ref()
            .is_some_and(|undo| undo.message == self.status)
    }

    pub(in crate::ui) fn delete_playlist(&mut self, id: i64) {
        let Some(playlist) = self.snapshot.playlists.iter().find(|p| p.id == id) else {
            return;
        };
        let action = Action::Playlist {
            name: playlist.name.clone(),
            songs: playlist.entries.iter().map(|entry| entry.song_id).collect(),
            cover: self
                .snapshot
                .artwork
                .get(&format!("playlist:{id}"))
                .cloned(),
        };
        let message = format!("Deleted playlist {}.", playlist.name);
        self.send_library(LibraryCommand::DeletePlaylist(id));
        self.remember(action, message);
    }

    pub(in crate::ui) fn remove_playlist_entries(&mut self, playlist_id: i64, entries: &[i64]) {
        let Some(playlist) = self.snapshot.playlists.iter().find(|p| p.id == playlist_id) else {
            return;
        };
        let songs: Vec<_> = playlist
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entries.contains(&entry.id))
            .map(|(index, entry)| (entry.song_id, index))
            .collect();
        let what = match songs[..] {
            [] => return,
            [(id, _)] => self
                .snapshot
                .songs
                .iter()
                .find(|song| song.id == id)
                .map_or_else(|| "a track".into(), |song| song.title.clone()),
            _ => count_label(songs.len(), "track"),
        };
        let message = format!("Removed {what} from {}.", playlist.name);
        for entry in entries {
            self.send_library(LibraryCommand::RemoveEntry(*entry));
        }
        self.remember(
            Action::Entries {
                playlist: playlist_id,
                songs,
            },
            message,
        );
    }

    pub(in crate::ui) fn delete_smart_mix(&mut self, id: &str) {
        let mixes = &mut self.preferences.smart_playlists;
        let Some(index) = mixes.iter().position(|mix| mix.id == id) else {
            return;
        };
        let mix = mixes.remove(index);
        let message = format!("Deleted smart mix {}.", mix.name);
        self.persist_modes();
        self.remember(Action::SmartMix(index, mix), message);
    }

    /// Everything on the sound pages as it is out of the box.
    pub(in crate::ui) fn reset_sound(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let action = Action::Sound(
            Box::new(self.preferences.audio_effects.clone()),
            self.preferences.playback_speed,
        );
        self.set_sound(
            |preferences| {
                preferences.audio_effects = Effects::default();
                preferences.playback_speed = 1.;
            },
            window,
            cx,
        );
        self.remember(action, "Sound settings reset.".into());
    }

    /// Keep the queue as it is now, before a change described by `message`.
    pub(in crate::ui) fn remember_queue(&mut self, message: String) {
        if self.queue.is_empty() {
            self.status = message;
        } else {
            self.remember(
                Action::Queue(Box::new(self.queue.clone()), self.position),
                message,
            );
        }
    }

    pub(in crate::ui) fn clear_undo_queue(&mut self) {
        if matches!(
            self.undo.as_ref().map(|undo| &undo.action),
            Some(Action::Queue(..))
        ) {
            self.undo = None;
        }
    }

    pub(in crate::ui) fn clear_undo_sound(&mut self) {
        if matches!(
            self.undo.as_ref().map(|undo| &undo.action),
            Some(Action::Sound(..))
        ) {
            self.undo = None;
        }
    }

    pub(in crate::ui) fn clear_undo_smart_mix(&mut self) {
        if matches!(
            self.undo.as_ref().map(|undo| &undo.action),
            Some(Action::SmartMix(..))
        ) {
            self.undo = None;
        }
    }

    pub(in crate::ui) fn clear_undo_playlist(&mut self, playlist_id: Option<i64>) {
        let stale = match self.undo.as_ref().map(|undo| &undo.action) {
            Some(Action::Entries { playlist, .. }) => playlist_id.is_none_or(|id| id == *playlist),
            Some(Action::Playlist { .. }) => playlist_id.is_none(),
            _ => false,
        };
        if stale {
            self.undo = None;
        }
    }

    /// Forget the remembered undo action if the library no longer holds what it refers to.
    pub(in crate::ui) fn prune_undo(&mut self) {
        let Some(undo) = &self.undo else {
            return;
        };
        if !undo_still_valid(&undo.action, &self.snapshot) {
            self.undo = None;
        }
    }

    pub(in crate::ui) fn undo_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(undo) = self.undo.take() else {
            self.status = "Nothing to undo.".into();
            return;
        };
        let present: std::collections::HashSet<i64> =
            self.snapshot.songs.iter().map(|song| song.id).collect();
        match undo.action {
            Action::Playlist { name, songs, cover } => {
                let had_songs = !songs.is_empty();
                let songs: Vec<i64> = songs
                    .into_iter()
                    .filter(|id| present.contains(id))
                    .collect();
                if had_songs && songs.is_empty() {
                    self.status = "Those tracks are no longer in your library.".into();
                    return;
                }
                self.status = format!("Restored playlist {name}.");
                self.send_library(LibraryCommand::CreatePlaylistWith { name, songs, cover });
            }
            Action::Entries { playlist, songs } => {
                if !self.snapshot.playlists.iter().any(|p| p.id == playlist) {
                    self.status = "That playlist no longer exists.".into();
                    return;
                }
                let valid: Vec<_> = songs
                    .into_iter()
                    .filter(|(song, _)| present.contains(song))
                    .collect();
                if valid.is_empty() {
                    self.status = "Those tracks are no longer in your library.".into();
                    return;
                }
                self.status = format!("Put {} back.", count_label(valid.len(), "track"));
                for (song, index) in valid {
                    self.send_library(LibraryCommand::InsertEntry {
                        playlist,
                        song,
                        index,
                    });
                }
            }
            Action::Queue(queue, position) => {
                let had_tracks = !queue.is_empty();
                let mut saved = *queue;
                let same_track = !saved.reconcile(&self.snapshot.songs);
                if had_tracks && saved.is_empty() {
                    self.status = "Those tracks are no longer in your library.".into();
                    return;
                }
                self.restore_queue(saved, position, same_track);
                self.status = "Restored the queue.".into();
            }
            Action::Sound(effects, speed) => {
                self.set_sound(
                    |preferences| {
                        preferences.audio_effects = *effects;
                        preferences.playback_speed = speed;
                    },
                    window,
                    cx,
                );
                self.status = "Restored the sound settings.".into();
            }
            Action::SmartMix(index, mix) => {
                self.status = format!("Restored smart mix {}.", mix.name);
                let mixes = &mut self.preferences.smart_playlists;
                mixes.insert(index.min(mixes.len()), mix);
                self.persist_modes();
            }
        }
    }

    /// Bring back a queue without interrupting the track that plays now.
    fn restore_queue(&mut self, mut saved: Queue, position: f64, same_track: bool) {
        saved.repeat = self.queue.repeat;
        let playing = self
            .queue
            .current()
            .filter(|_| self.is_playing || self.loading)
            .map(|song| song.id);
        match playing {
            Some(id) => {
                let same_place = saved
                    .current_index()
                    .filter(|index| saved.get(*index).is_some_and(|song| song.id == id));
                let index = same_place.or_else(|| {
                    (0..saved.len()).find(|index| saved.get(*index).is_some_and(|s| s.id == id))
                });
                if let Some(index) = index {
                    saved.select(index);
                    self.queue = saved;
                } else {
                    for song in saved.ordered() {
                        self.queue.append(song);
                    }
                }
            }
            None => {
                self.queue = saved;
                self.stop();
                if same_track {
                    self.position = position;
                }
            }
        }
        self.selection.clear_queued();
        self.persist_modes();
        self.queue_changed();
    }
}

fn undo_still_valid(action: &Action, snapshot: &Snapshot) -> bool {
    let has_song = |id: i64| snapshot.songs.iter().any(|song| song.id == id);
    match action {
        Action::Playlist { songs, .. } => songs.is_empty() || songs.iter().any(|id| has_song(*id)),
        Action::Entries { playlist, songs } => {
            snapshot.playlists.iter().any(|p| p.id == *playlist)
                && songs.iter().any(|(id, _)| has_song(*id))
        }
        Action::Queue(queue, _) => {
            queue.is_empty()
                || queue
                    .ordered()
                    .iter()
                    .any(|song| song.is_outside() || has_song(song.id))
        }
        Action::SmartMix(..) | Action::Sound(..) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The interface toolkit exports a `test` attribute of its own.
    use core::prelude::v1::test;
    use mixdio_core::model::Playlist;

    fn snapshot_with(song_ids: &[i64], playlist_ids: &[i64]) -> Snapshot {
        Snapshot {
            songs: song_ids
                .iter()
                .map(|&id| {
                    Arc::new(Song {
                        id,
                        ..Default::default()
                    })
                })
                .collect(),
            playlists: playlist_ids
                .iter()
                .map(|&id| Playlist {
                    id,
                    name: format!("List {id}"),
                    entries: Vec::new(),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn undo_validation_rejects_missing_playlists_and_tracks() {
        let entries = Action::Entries {
            playlist: 5,
            songs: vec![(1, 0), (2, 1)],
        };
        assert!(undo_still_valid(&entries, &snapshot_with(&[1], &[5])));
        assert!(!undo_still_valid(&entries, &snapshot_with(&[1], &[9])));
        assert!(!undo_still_valid(&entries, &snapshot_with(&[3], &[5])));

        let playlist = Action::Playlist {
            name: "Mix".into(),
            songs: vec![10, 20],
            cover: None,
        };
        assert!(undo_still_valid(&playlist, &snapshot_with(&[20], &[])));
        assert!(!undo_still_valid(&playlist, &snapshot_with(&[99], &[])));

        let empty_playlist = Action::Playlist {
            name: "Empty".into(),
            songs: Vec::new(),
            cover: None,
        };
        assert!(undo_still_valid(&empty_playlist, &snapshot_with(&[], &[])));
    }
}
