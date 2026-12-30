// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Media keys, the player controls of the desktop, and the icon in the notification area.

use super::super::*;
use crate::media::Event;

impl MusicApp {
    /// The next request from media keys, the desktop's player controls, or the tray.
    pub(super) fn desktop_event(&self) -> Option<crate::media::Event> {
        #[cfg(windows)]
        if let Some(event) = self.tray.as_ref().and_then(crate::native::Tray::event) {
            return Some(event);
        }
        self.media_rx.try_recv().ok()
    }

    pub(super) fn closes_to_tray(&self) -> bool {
        #[cfg(windows)]
        return self.tray.is_some();
        #[cfg(not(windows))]
        false
    }

    #[cfg(not(windows))]
    pub(super) fn sync_tray(&mut self) {}

    /// Show the icon while it is wanted, with the playing track as its name.
    #[cfg(windows)]
    pub(super) fn sync_tray(&mut self) {
        if !self.preferences.close_to_tray {
            self.tray = None;
            return;
        }
        if self.tray.is_none() {
            match crate::native::Tray::new(&self.signal) {
                Ok(tray) => self.tray = Some(tray),
                Err(error) => {
                    log::error!("Could not show an icon in the notification area: {error}");
                    self.status = "Could not show an icon in the notification area.".into();
                    self.preferences.close_to_tray = false;
                }
            }
        }
        if let Some(tray) = &self.tray {
            let track = self.queue.current().map(|song| {
                if song.artist.is_empty() {
                    song.title.clone()
                } else {
                    format!("{} — {}", song.title, song.artist)
                }
            });
            tray.set(crate::native::Shown {
                track,
                playing: self.is_playing,
                shuffle: self.queue.shuffle,
                favorite: self
                    .queue
                    .current()
                    .filter(|song| !song.is_outside())
                    .map(|song| song.favorite),
                mini: self.mini.is_some(),
            });
        }
    }

    /// Do what was asked for outside the window.
    pub(super) fn receive_desktop(
        &mut self,
        event: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Event::Toggle => self.toggle(),
            Event::Play if !self.is_playing => self.toggle(),
            Event::Pause if self.is_playing => self.toggle(),
            Event::Next => self.next(),
            Event::Previous => self.previous(),
            Event::Stop => self.stop(),
            Event::SeekBy(seconds) => self.seek_to(self.position + seconds),
            Event::SetPosition(position) => self.seek_to(position),
            Event::SetVolume(volume) if volume.is_finite() => {
                self.set_volume(volume as f32, window, cx)
            }
            Event::SetShuffle(shuffle) => {
                self.queue.set_shuffle(shuffle);
                self.selection.clear_queued();
                self.persist_modes();
            }
            Event::SetRepeat(repeat) => {
                self.queue.repeat = repeat;
                self.sync_preload();
                self.persist_modes();
            }
            Event::Raise => self.bring_forward(window, cx),
            Event::Mini => {
                self.toggle_mini_player(window, cx);
                // What keeps it from opening is said in the main window, which may be hidden.
                if self.mini.is_none() && !self.mini_opening {
                    self.bring_forward(window, cx);
                }
            }
            Event::Favorite => self.favorite_current(),
            Event::Quit => {
                if self.metadata_busy() {
                    self.status = "Finish saving your edits before closing.".into();
                    self.bring_forward(window, cx);
                } else if self.draft_dirty() || self.file_work.is_some() {
                    self.open_overlay(Overlay::CloseUnsaved, window, cx);
                    self.bring_forward(window, cx);
                } else {
                    self.leave_mini_player(window, cx);
                    window.remove_window();
                }
            }
            _ => {}
        }
        self.queue_changed();
    }

    /// Tell the desktop what plays.
    pub(super) fn publish_playback(&mut self) {
        let song = self.queue.current().map(Arc::as_ref);
        let revision = song.map(crate::media::revision);
        if let Some(media) = &mut self.media {
            if revision != self.media_revision {
                media.set_track(song.map(crate::media::Track::new));
                self.media_revision = revision;
            }
            media.set_playback(crate::media::Playback {
                playing: self.is_playing,
                stopped: song.is_none() || (!self.loaded && !self.loading && !self.is_playing),
                position: self.position,
                speed: self.preferences.playback_speed as f64,
                volume: if self.muted {
                    0.
                } else {
                    self.preferences.volume as f64
                },
                shuffle: self.queue.shuffle,
                repeat: self.queue.repeat,
                can_go_next: self.preferences.autoplay || self.queue.peek_next(false).is_some(),
            });
        }
    }
}
