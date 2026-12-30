// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Playback transitions and persistence of queue state.

use super::*;

/// After this many tracks in a row that cannot be played, their drive is probably missing.
const MOST_SKIPPED: usize = 20;

impl MusicApp {
    pub(in crate::ui) fn cache_lyrics(&mut self) {
        let source = self.queue.current().map(|song| LyricsSource {
            song: song.id,
            file: (song.details.modified_ns, song.details.sidecar_modified_ns),
            exist: song.details.has_lyrics,
        });
        if source == self.lyrics_source {
            return;
        }
        let same_song = source.as_ref().map(|source| source.song)
            == self.lyrics_source.as_ref().map(|source| source.song);
        let request = source.as_ref().filter(|source| source.exist);
        self.lyrics_awaited = request.is_some();
        if let Some(source) = request {
            self.send_library(LibraryCommand::ReadSong(source.song));
        }
        // Edited lyrics stay until the new ones are here.
        if !(same_song && self.lyrics_awaited) {
            self.set_lyrics("");
        }
        self.lyrics_source = source;
    }

    /// Everything about a track arrived, which was asked for because of its lyrics or details.
    pub(in crate::ui) fn receive_song(&mut self, song: Song) {
        if self.lyrics_awaited
            && self
                .lyrics_source
                .as_ref()
                .is_some_and(|source| source.song == song.id)
        {
            self.lyrics_awaited = false;
            self.set_lyrics(&song.details.lyrics);
        }
        if let Some(Overlay::Details(shown)) = &mut self.overlay
            && shown.id == song.id
        {
            **shown = song;
        }
    }

    /// Whether the current track has lyrics, even if they are still on their way.
    pub(in crate::ui) fn has_lyrics(&self) -> bool {
        self.lyrics_awaited || !(self.lyric_lines.is_empty() && self.lyric_plain_lines.is_empty())
    }

    fn set_lyrics(&mut self, text: &str) {
        self.lyric_lines = Arc::new(parse_lrc(text));
        self.lyric_plain_lines = Arc::new(text.lines().map(str::to_owned).collect());
        let count = if self.lyric_lines.is_empty() {
            self.lyric_plain_lines.len()
        } else {
            self.lyric_lines.len()
        };
        self.lyrics_scroll.reset(count);
        self.lyric_index = None;
        self.lyric_follow = true;
        self.drawer_line = None;
        self.drawer_scroll.set_offset(Default::default());
    }

    /// Keep the current line in view in the side panel, unless the listener scrolled it away.
    /// Returns whether the highlighted line changed.
    pub(in crate::ui) fn follow_drawer_lyrics(&mut self) -> bool {
        /// Earlier lines kept above the current one.
        const CONTEXT: usize = 4;
        if self.right_drawer != Some(RightDrawer::Lyrics) {
            self.drawer_line = None;
            return false;
        }
        let active = active_line(&self.lyric_lines, self.lyric_position());
        if active == self.drawer_line {
            return false;
        }
        let following = self.drawer_line.is_none_or(|line| {
            let view = self.drawer_scroll.bounds();
            let scrolled = self.drawer_scroll.offset().y;
            self.drawer_scroll.bounds_for_item(line).is_none_or(|line| {
                line.bottom() + scrolled > view.top() && line.top() + scrolled < view.bottom()
            })
        });
        if following && let Some(line) = active {
            self.drawer_scroll
                .scroll_to_top_of_item(line.saturating_sub(CONTEXT));
        }
        self.drawer_line = active;
        true
    }

    pub(in crate::ui) fn persist_queue(&mut self) {
        self.send_library(LibraryCommand::Session(self.queue.state(self.position)));
        self.saved_at = Instant::now();
    }

    /// Save progress within the current track. Queue changes need `persist_queue`.
    pub(in crate::ui) fn persist_position(&mut self) {
        self.send_library(LibraryCommand::Position(self.position));
        self.saved_at = Instant::now();
    }

    pub(in crate::ui) fn save_preferences(&mut self) {
        self.preferences_changed = None;
        self.preferences.shuffle = self.queue.shuffle;
        self.preferences.repeat = self.queue.repeat;
        self.send_library(LibraryCommand::Preferences(self.preferences.clone()));
    }

    /// Save shortly, combining bursts such as a held volume key. Shutdown saves any remainder.
    pub(in crate::ui) fn save_preferences_soon(&mut self) {
        self.preferences_changed.get_or_insert_with(Instant::now);
    }

    pub(in crate::ui) fn load_current(&mut self) {
        self.load_current_at(0.);
    }

    pub(in crate::ui) fn sync_output_config(&mut self) {
        self.send_audio(AudioCommand::OutputConfig {
            device: self.preferences.output_device.clone(),
            #[cfg(any(windows, target_os = "linux"))]
            mode: self.preferences.output_mode,
            resampler: self.preferences.resampler_quality,
        });
    }

    pub(in crate::ui) fn load_current_at(&mut self, position: f64) {
        self.prepared_next = None;
        if let Some(song) = self.queue.current().cloned() {
            self.generation += 1;
            self.may_skip = 0;
            self.position = position.max(0.).min(song.duration.max(0.));
            self.duration = song.duration;
            self.is_playing = false;
            self.loading = true;
            self.loaded = false;
            self.ended = false;
            self.seeking = false;
            self.send_audio(AudioCommand::Load {
                generation: self.generation,
                track: self.track_of(&song),
                start: Duration::try_from_secs_f64(self.position).unwrap_or_default(),
            });
            self.cache_lyrics();
            self.persist_queue();
        }
    }

    /// What the audio thread needs to know about a track.
    fn track_of(&self, song: &Song) -> audio::Track {
        let (gain, replay_gain_db) = audio::replay_gain_info(
            &song.details,
            self.preferences.replay_gain,
            self.preferences.album_replay_gain,
        );
        let time = |seconds: f64| Duration::try_from_secs_f64(seconds.max(0.)).ok();
        audio::Track {
            song_id: song.id,
            path: song.audio_path().to_path_buf(),
            gain,
            replay_gain_db,
            segment_start: song
                .details
                .cue_start_secs
                .and_then(time)
                .unwrap_or_default(),
            segment_end: song.details.cue_end_secs.and_then(time),
            crossfade: Duration::ZERO,
            token: 0,
        }
    }

    /// Let the playing and the following track follow the loudness settings.
    pub(in crate::ui) fn sync_loudness(&mut self) {
        if let Some(song) = self.queue.current().filter(|_| self.loaded) {
            let track = self.track_of(song);
            self.send_audio(AudioCommand::TrackGain {
                song_id: track.song_id,
                gain: track.gain,
                replay_gain_db: track.replay_gain_db,
            });
        }
        self.sync_preload();
    }

    /// The track to have ready for the end of this one, unless playback stops there.
    fn following_track(&self) -> Option<audio::Track> {
        let left = Duration::try_from_secs_f64(self.duration - self.position).unwrap_or_default();
        // A little more than the longest fade between tracks.
        let margin = Duration::from_secs(15);
        let sleeps = self
            .sleep_timer
            .as_ref()
            .is_some_and(|timer| timer.ends_within(Instant::now(), left + margin));
        if !self.loaded || self.ended || sleeps {
            return None;
        }
        let (current, next) = (self.queue.current()?, self.queue.peek_next(true)?);
        let crossfade = if next.follows_on_album(current) {
            0
        } else {
            self.preferences.crossfade
        };
        (self.preferences.gapless || crossfade > 0).then(|| audio::Track {
            crossfade: Duration::from_secs(crossfade.into()),
            ..self.track_of(next)
        })
    }

    pub(in crate::ui) fn sync_preload(&mut self) {
        let next = self.following_track();
        let prepared = self.prepared_next.as_ref();
        let ready = prepared.map(|track| audio::Track {
            token: 0,
            ..track.clone()
        });
        if next == ready {
            return;
        }
        self.next_token += 1;
        self.prepared_next = next.map(|mut next| {
            next.token = self.next_token;
            next
        });
        self.send_audio(AudioCommand::PrepareNext {
            generation: self.generation,
            track: self.prepared_next.clone(),
        });
    }

    pub(in crate::ui) fn toggle(&mut self) {
        if self.loading {
            return;
        }
        if self.queue.current().is_none() {
            // Without anything to continue, play what the page shows, or else the whole library.
            let mut songs = self.page_songs();
            if songs.is_empty() {
                songs = self.songs_of(&Page::Library);
            }
            if !songs.is_empty() {
                if self.queue.shuffle {
                    self.queue.replace_shuffled(songs);
                } else {
                    self.queue.replace(songs, 0);
                }
                self.selection.clear_queued();
                self.clear_undo_queue();
                self.load_following();
                self.queue_changed();
            }
        } else if self.ended || !self.loaded {
            self.load_current_at(if self.ended { 0. } else { self.position });
        } else if !self.loading {
            self.is_playing = !self.is_playing;
            self.send_audio(if self.is_playing {
                AudioCommand::Resume
            } else {
                AudioCommand::Pause
            });
            self.persist_position();
        }
    }

    pub(in crate::ui) fn next(&mut self) {
        if self.queue.at_end() {
            self.extend_queue();
        }
        if self.queue.next(false).is_some() {
            self.load_following();
        }
        self.queue_changed();
    }

    /// Play the track that playback moved on to, or one after it if that is not possible.
    pub(in crate::ui) fn load_following(&mut self) {
        self.load_current();
        self.may_skip = self.queue.len().min(MOST_SKIPPED);
    }

    /// Move on from a track that cannot be played, unless it was chosen itself. Each track gets one
    /// chance, so a repeating queue comes to an end.
    pub(in crate::ui) fn skip_unplayable(&mut self) {
        let left = self.may_skip.saturating_sub(1);
        if left > 0 && self.queue.next(false).is_some() {
            self.load_current();
            self.may_skip = left;
            self.queue_changed();
        }
    }

    pub(in crate::ui) fn previous(&mut self) {
        if self.position > 3. && !self.ended {
            if self.loaded || self.loading {
                self.seek_to(0.);
            } else {
                self.position = 0.;
                self.persist_position();
            }
        } else if self.queue.previous().is_some() {
            self.load_current();
        }
        self.queue_changed();
    }

    pub(in crate::ui) fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.queue.set_shuffle(!self.queue.shuffle);
        self.selection.clear_queued();
        self.persist_modes();
        self.queue_changed();
        cx.notify();
    }

    pub(in crate::ui) fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.queue.repeat = self.queue.repeat.cycle();
        self.sync_preload();
        self.persist_modes();
        cx.notify();
    }

    pub(in crate::ui) fn persist_modes(&mut self) {
        self.save_preferences();
        self.persist_queue();
    }

    pub(in crate::ui) fn stop(&mut self) {
        self.track_finished();
        self.prepared_next = None;
        self.generation += 1;
        self.send_audio(AudioCommand::Stop);
        self.is_playing = false;
        self.loading = false;
        self.loaded = false;
        self.seeking = false;
        self.position = 0.;
        self.duration = self.queue.current().map_or(0., |s| s.duration);
        self.ended = false;
        self.cache_lyrics();
        self.persist_queue();
    }

    pub(in crate::ui) fn seek_to(&mut self, seconds: f64) {
        if self.queue.current().is_none() {
            return;
        }
        let target = if seconds.is_finite() {
            seconds.clamp(0., self.duration.max(0.))
        } else {
            0.
        };
        if self.ended || self.loading {
            self.load_current_at(target);
        } else if !self.loaded {
            // A track from the last time stays paused, and starts from here when it is played.
            self.position = target;
            self.persist_position();
        } else {
            self.position = target;
            self.send_audio(AudioCommand::Seek(
                Duration::try_from_secs_f64(target).unwrap_or_default(),
            ));
            self.persist_position();
        }
    }

    pub(in crate::ui) fn set_volume(
        &mut self,
        volume: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preferences.volume = volume.clamp(0., 1.);
        self.muted = false;
        self.send_audio(AudioCommand::Volume(self.preferences.volume));
        self.volume.update(cx, |slider, cx| {
            slider.set_value(self.preferences.volume * 100., window, cx)
        });
        self.save_preferences_soon();
        self.volume_moved(cx);
    }

    pub(in crate::ui) fn mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        self.send_audio(AudioCommand::Volume(if self.muted {
            0.
        } else {
            self.preferences.volume
        }));
        self.volume_moved(cx);
    }

    /// Add the playing track to the favorites, or remove it.
    pub(in crate::ui) fn favorite_current(&mut self) {
        if let Some(song) = self.queue.current().cloned()
            && let Some(ids) = self.library_ids(&[song])
        {
            for id in ids {
                self.send_library(LibraryCommand::Favorite(id));
            }
        }
    }

    pub(in crate::ui) fn fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.immersive = !self.immersive;
        self.page_revision += 1;
        self.lyric_index = None;
        window.toggle_fullscreen();
        cx.notify();
    }
}
