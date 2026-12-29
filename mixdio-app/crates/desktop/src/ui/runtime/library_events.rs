// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What the library's thread reports.

use super::super::*;

impl MusicApp {
    /// Take note of what the library did. Returns whether the window looks different now.
    pub(super) fn receive_library(
        &mut self,
        event: LibraryEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match event {
            LibraryEvent::Relocated(moved) => {
                let mut changed = false;
                for (from, to) in &moved {
                    changed |= self.preferences.relocate(from, to);
                }
                if changed {
                    self.save_preferences();
                }
            }
            LibraryEvent::BackupLoaded(document) => self.review_backup(*document, window, cx),
            LibraryEvent::BackupRestored {
                preferences,
                warnings,
            } => {
                self.status = "Backup restored.".into();
                self.warnings.replace(warnings);
                if let Some(preferences) = preferences {
                    self.preferences = *preferences;
                    self.initialize_sound(window, cx);
                    self.show_minimum_duration(window, cx);
                    self.queue.set_shuffle(self.preferences.shuffle);
                    self.queue.repeat = self.preferences.repeat;
                    self.apply_theme(window, cx);
                    self.set_volume(self.preferences.volume, window, cx);
                }
            }
            LibraryEvent::Snapshot(snapshot) => {
                let first = !self.initialized;
                if first {
                    self.preferences = snapshot.preferences.clone();
                    self.initialize_sound(window, cx);
                    self.show_minimum_duration(window, cx);
                    self.queue.repeat = snapshot.preferences.repeat;
                    self.queue.shuffle = snapshot.preferences.shuffle;
                    self.position = self.queue.restore(&snapshot.session, &snapshot.songs);
                    self.duration = self.queue.current().map_or(0., |s| s.duration);
                    self.ended = self.duration > 0. && self.position >= self.duration;
                    self.cache_lyrics();
                    self.apply_theme(window, cx);
                    self.sync_output_config();
                    let volume = snapshot.preferences.volume.clamp(0., 1.);
                    self.send_audio(AudioCommand::Volume(volume));
                    self.volume
                        .update(cx, |slider, cx| slider.set_value(volume * 100., window, cx));
                    self.status = if snapshot.roots.is_empty() {
                        "Add a music folder to get started.".into()
                    } else {
                        "Your library is ready.".into()
                    };
                    self.initialized = true;
                }
                // Settings saves and unchanged rescans return the same music. Keep the view.
                let previous = &self.snapshot.preferences;
                let next = &snapshot.preferences;
                if self.snapshot_revision > 0
                    && snapshot.same_library(&self.snapshot)
                    && previous.smart_playlists == next.smart_playlists
                {
                    self.snapshot = snapshot;
                    // Settings and the queue have been saved, which changes nothing on screen.
                    return first;
                }
                let removed = self.queue.reconcile(&snapshot.songs);
                if removed {
                    self.stop();
                }
                self.cache_lyrics();
                self.snapshot = snapshot;
                self.snapshot_revision = self.snapshot_revision.wrapping_add(1);
                if let Page::Playlist(id) = self.page
                    && !self.snapshot.playlists.iter().any(|pl| pl.id == id)
                {
                    self.page = Page::Library;
                    self.selection.clear();
                    self.filter.clear();
                    self.page_revision += 1;
                }
                self.rebuild();
                self.refresh_page_facts();
            }
            LibraryEvent::ListeningReport(report) => {
                // A slower answer for a period that is no longer chosen is out of date.
                if report.period == self.listening_period {
                    self.listening_report = Some(Arc::from(report));
                }
            }
            LibraryEvent::CheckUp(findings) => self.checkup = Some(findings),
            LibraryEvent::MissingFolders(missing) => {
                self.folders.missing = missing.into_iter().collect();
            }
            LibraryEvent::ScanStarted => {
                self.scanning = true;
                self.warnings.clear();
                self.status = "Scanning music folders…".into();
                self.folder_taken(window, cx);
            }
            LibraryEvent::ScanProgress(p) => {
                self.status = format!(
                    "Scanning: {} of {} · {} new · {}",
                    p.discovered,
                    p.total.max(p.discovered),
                    p.imported,
                    p.current
                )
            }
            LibraryEvent::ScanFinished { message, warnings } => {
                self.scanning = false;
                self.status = message;
                self.warnings.replace(warnings);
                self.refresh_page_facts();
            }
            LibraryEvent::FileProgress(progress) => {
                let FileProgress {
                    task,
                    done,
                    total,
                    current,
                } = &progress;
                let doing = match task {
                    Task::Loudness => "Measuring loudness",
                    Task::Tags => "Saving tags",
                };
                self.status = format!("{doing}: {done}/{total} · {current}");
                self.file_work = Some(progress);
            }
            LibraryEvent::ScanFailed(message) => {
                self.scanning = false;
                if !self.folder_refused(&message) {
                    self.status = message.clone();
                    self.status_error = Some(message);
                }
            }
            LibraryEvent::SongRead(song) => self.receive_song(*song),
            LibraryEvent::LyricsLoaded(document) => {
                self.receive_lyrics(document, false, window, cx)
            }
            LibraryEvent::LyricsSaved(document) => self.receive_lyrics(document, true, window, cx),
            LibraryEvent::LyricsError(id, message) => {
                self.status = message.clone();
                self.status_error = Some(message.clone());
                if let Some(editor) = &mut self.lyric_editor
                    && editor.document.song_id == id
                {
                    editor.saving = false;
                    editor.reverting = false;
                } else if self.page == Page::LyricsEditor(id) {
                    self.lyric_error = Some(message);
                }
            }
            LibraryEvent::MetadataLoaded(document) => {
                self.receive_metadata(*document, false, window, cx)
            }
            LibraryEvent::MetadataSaved(document) => {
                self.audio_edit_pending = false;
                self.receive_metadata(*document, true, window, cx);
                self.media_revision = None;
            }
            LibraryEvent::MetadataError(id, message) => {
                self.audio_edit_pending = false;
                self.status = message.clone();
                self.status_error = Some(message.clone());
                if self.page == Page::Metadata(id) {
                    if let Some(editor) = &mut self.metadata {
                        editor.saving = false;
                        editor.reverting = false;
                        editor.message = message;
                    } else {
                        self.metadata_error = Some(message);
                    }
                }
            }
            LibraryEvent::PictureLoaded(id, picture) => {
                self.append_picture(id, picture, window, cx)
            }
            LibraryEvent::OperationFinished { message, warnings } => {
                self.file_work = None;
                self.audio_edit_pending = false;
                self.status = message;
                self.warnings.replace(warnings);
            }
            LibraryEvent::Warning(message) => {
                self.warnings.push(message);
            }
            LibraryEvent::Unavailable { reason, copied_at } => {
                log::error!("The library cannot be opened: {reason}");
                // The page says it all.
                self.status.clear();
                self.library_failed = Some(views::LibraryFailure { reason, copied_at });
            }
            LibraryEvent::Error(message) => {
                self.lyrics_awaited = false;
                self.file_work = None;
                self.audio_edit_pending = false;
                self.status = message.clone();
                self.status_error = Some(message);
            }
        }
        true
    }
}
