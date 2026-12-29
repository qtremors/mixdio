// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What the audio thread reports.

use super::super::*;

impl MusicApp {
    /// Take note of what playback did. Returns whether the window looks different now, apart from
    /// the position.
    pub(super) fn receive_audio(&mut self, event: AudioEvent) -> bool {
        let mut changed = false;
        match event {
            AudioEvent::SignalPath(sp) => {
                self.signal_path = Some(sp);
                changed = true;
            }
            AudioEvent::EditReady {
                generation,
                released,
            } => {
                self.audio_edit_pending = false;
                if released && generation == self.generation {
                    self.prepared_next = None;
                    self.loaded = false;
                    self.loading = false;
                    self.is_playing = false;
                    changed = true;
                }
            }
            AudioEvent::Advanced {
                generation,
                track,
                duration,
            } if generation == self.generation => {
                if self
                    .sleep_timer
                    .as_ref()
                    .is_some_and(|t| t.stop_at_track_end(Instant::now()))
                {
                    self.stop();
                    self.expire_timer();
                    self.queue_changed();
                    changed = true;
                } else if self
                    .prepared_next
                    .as_ref()
                    .is_some_and(|next| next.token == track.token && next.song_id == track.song_id)
                    && self
                        .queue
                        .peek_next(true)
                        .is_some_and(|next| next.id == track.song_id)
                    && self.queue.next(true).is_some()
                {
                    self.prepared_next = None;
                    self.position = 0.;
                    self.duration = duration
                        .map(|d| d.as_secs_f64())
                        .unwrap_or_else(|| self.queue.current().map_or(0., |s| s.duration));
                    self.loading = false;
                    self.loaded = true;
                    self.ended = false;
                    self.cache_lyrics();
                    self.persist_queue();
                    self.track_started(track.song_id);
                    self.queue_changed();
                    changed = true;
                } else {
                    // The previous track finished in the audio thread, but the queue or repeat
                    // mode changed before the boundary was polled; load the newly desired next
                    // track from 0:00 instead of reloading the finished track near EOF.
                    self.prepared_next = None;
                    if self.queue.next(true).is_some() {
                        self.load_following();
                    } else {
                        self.stop();
                    }
                    self.queue_changed();
                    changed = true;
                }
            }
            AudioEvent::Loaded {
                song_id,
                generation,
                duration,
            } if generation == self.generation => {
                self.loading = false;
                self.loaded = true;
                self.is_playing = true;
                self.ended = false;
                if let Some(duration) = duration {
                    self.duration = duration.as_secs_f64();
                }
                self.track_started(song_id);
                changed = true;
            }
            AudioEvent::Position {
                generation,
                position,
                paused,
            } if generation == self.generation && !self.ended => {
                let previous_playing = self.is_playing;
                self.track_progressed(position.as_secs_f64());
                if !self.seeking {
                    self.position = position.as_secs_f64();
                }
                self.is_playing = !paused;
                changed |= self.is_playing != previous_playing;
            }
            AudioEvent::Finished { generation } if generation == self.generation => {
                self.is_playing = false;
                self.ended = true;
                self.position = self.duration;
                self.track_finished();
                if self.queue.at_end() {
                    self.extend_queue();
                }
                if self
                    .sleep_timer
                    .as_ref()
                    .is_some_and(|t| t.stop_at_track_end(Instant::now()))
                {
                    self.expire_timer();
                } else if self.queue.next(true).is_some() {
                    self.load_following();
                }
                self.queue_changed();
                changed = true;
            }
            AudioEvent::Unplayable { generation, reason } if generation == self.generation => {
                self.status_error = Some(reason.clone());
                self.status = reason;
                self.loading = false;
                self.loaded = false;
                self.is_playing = false;
                self.skip_unplayable();
                changed = true;
            }
            AudioEvent::Error {
                generation,
                message,
                fatal,
            } if generation == self.generation => {
                self.status = message.clone();
                self.status_error = Some(message);
                if fatal {
                    self.loading = false;
                    self.loaded = false;
                    self.is_playing = false;
                }
                changed = true;
            }
            _ => {}
        }
        changed
    }
}
