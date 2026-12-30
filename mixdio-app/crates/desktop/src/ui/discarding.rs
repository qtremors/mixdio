// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Moving music files to the trash, and what the Delete key means on each page.

use super::*;

fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

impl MusicApp {
    /// Whether everything selected stands for files, rather than for a list of them.
    pub(in crate::ui) fn selects_files(&self) -> bool {
        self.listed()
            .iter()
            .filter(|row| self.selection.contains(row))
            .all(|row| {
                matches!(
                    row,
                    Row::Song { .. }
                        | Row::Group {
                            page: Page::Album(..),
                            ..
                        }
                )
            })
    }

    /// Take what is selected out of a playlist or the queue. Elsewhere, ask first, because it is
    /// about the files or a whole playlist.
    pub(in crate::ui) fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.removable_label().is_some() {
            return self.remove_selected();
        }
        if self.selection.len() == 0 {
            return;
        }
        if self.selects_files() {
            self.act(Act::Discard, &Target::Selection, window, cx);
        } else if let Some(page) = self.selected_playlist() {
            self.act(Act::Delete, &Target::Collection(page), window, cx);
        }
    }

    /// The one playlist or mix that is selected, if it is not built in.
    fn selected_playlist(&self) -> Option<Page> {
        if self.selection.len() != 1 {
            return None;
        }
        self.listed().iter().find_map(|row| match row {
            Row::Group {
                page: Page::SmartPlaylist(id),
                ..
            } if id.starts_with("builtin:") => None,
            Row::Group {
                page: page @ (Page::Playlist(_) | Page::SmartPlaylist(_)),
                ..
            } if self.selection.contains(row) => Some(page.clone()),
            _ => None,
        })
    }

    /// Rename the selected playlist, or edit the tags of what is selected.
    pub(in crate::ui) fn edit_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.selected_playlist() {
            Some(page) => {
                let act = match page {
                    Page::Playlist(_) => Act::Rename,
                    _ => Act::EditMix,
                };
                self.act(act, &Target::Collection(page), window, cx);
            }
            None if self.selection.len() > 0 => {
                self.act(Act::EditTags, &Target::Selection, window, cx);
            }
            None => {}
        }
    }

    pub(in crate::ui) fn ask_to_discard(
        &mut self,
        mut songs: Vec<Arc<Song>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.scanning || self.file_work.is_some() {
            self.status = "Wait for the current work on your files to finish.".into();
            return;
        }
        if self.library_ids(&songs).is_none() {
            return;
        }
        let all = songs.len();
        songs.retain(|song| !song.is_outside() && !song.is_cue_track());
        // Playlists and the queue can hold a track twice.
        let mut seen = std::collections::HashSet::new();
        songs.retain(|song| seen.insert(song.id));
        if !songs.is_empty() {
            self.open_overlay(Overlay::Discard(songs), window, cx);
        } else if all > 0 {
            self.status = "Tracks of a CUE sheet share one file, so they stay.".into();
        }
    }

    pub(in crate::ui) fn discard(&mut self, songs: &[Arc<Song>]) {
        if self.scanning || self.file_work.is_some() {
            self.status = "Wait for the current work on your files to finish.".into();
            return;
        }
        let ids: Vec<_> = songs.iter().map(|song| song.id).collect();
        if ids.is_empty() {
            return;
        }
        let paths: Vec<_> = songs.iter().map(|song| song.audio_path()).collect();
        let matches_song = |song: &Song| {
            (!song.is_outside() && ids.contains(&song.id))
                || paths.iter().any(|path| same_file(song.audio_path(), path))
        };
        // Drop any preloaded handle immediately so Windows does not keep a file lock open.
        if self.prepared_next.as_ref().is_some_and(|next| {
            ids.contains(&next.song_id) || paths.iter().any(|path| same_file(&next.path, path))
        }) {
            self.prepared_next = None;
            self.send_audio(AudioCommand::PrepareNext {
                generation: self.generation,
                track: None,
            });
        }
        // Stop playback immediately if the playing track (or an outside copy of it) is being trashed.
        if self.queue.current().is_some_and(|song| matches_song(song)) {
            self.stop();
        }
        // Library-backed queue entries are pruned by the post-trash Snapshot if actually deleted;
        // outside copies are not tracked by the library, so remove matching ones here.
        let outside: Vec<_> = (0..self.queue.len())
            .filter(|index| {
                self.queue
                    .get(*index)
                    .is_some_and(|song| song.is_outside() && matches_song(song))
            })
            .collect();
        if !outside.is_empty() {
            for index in outside.into_iter().rev() {
                self.queue.remove(index);
            }
            self.selection.clear_queued();
            self.persist_queue();
            self.queue_changed();
        }
        self.undo = None;
        self.selection.clear();
        self.library.cancel.store(false, Ordering::Relaxed);
        self.file_work = Some(FileProgress {
            task: Task::Discarding,
            done: 0,
            total: ids.len(),
            current: String::new(),
        });
        self.status = format!(
            "Moving {} to the {}…",
            count_label(ids.len(), "file"),
            mixdio_core::trash::NAME
        );
        self.send_library(LibraryCommand::Discard(ids));
    }
}
