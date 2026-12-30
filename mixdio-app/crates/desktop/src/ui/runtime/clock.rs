// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Keeps the window up to date while sleeping as much as possible.
//!
//! The other threads raise a signal when they have something to tell, and so does every change made
//! in the window. A timer is only needed for what moves by itself, such as the playback position.

use super::super::*;

/// While words or lines light up with the music.
const LYRICS: Duration = Duration::from_millis(50);
/// While a clock and a seek bar move.
const PLAYING: Duration = Duration::from_millis(250);
/// While the music plays and nothing of it is on screen.
const HIDDEN: Duration = Duration::from_secs(1);
const FADING: Duration = Duration::from_millis(100);
/// How long a notice stays.
const NOTICE: Duration = Duration::from_secs(8);
/// How long one stays that also tells of warnings. They can be read in Music folders after that.
const WARNING_NOTICE: Duration = Duration::from_secs(20);
/// Settings are saved together once they were left alone for this long.
const SETTLE: Duration = Duration::from_millis(500);
const SAVE_POSITION: Duration = Duration::from_secs(5);
/// Nothing is expected to happen by itself.
const IDLE: Duration = Duration::from_secs(60);

/// Time left until `after` has passed since `start`.
fn left(start: Instant, after: Duration) -> Duration {
    after.saturating_sub(start.elapsed())
}

impl MusicApp {
    pub(super) fn start_clock(signal: Signal, window: &mut Window, cx: &mut Context<Self>) {
        // Whatever changes here may have to be saved, shown elsewhere, or timed.
        let own = signal.clone();
        cx.observe_self(move |_, _| own.raise()).detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                // Always with the main window. `update_in` would pick the one the app was last
                // drawn in, which may be the mini player, and stop once that has closed.
                let Ok(Ok(patience)) = cx.update(|window, cx| {
                    this.update(cx, |this, cx| {
                        this.catch_up(window, cx);
                        this.patience()
                    })
                }) else {
                    break;
                };
                let timer = cx.background_executor().timer(patience);
                signal.raised_or(timer).await;
            }
        })
        .detach();
    }

    /// How long to wait if nothing happens.
    fn patience(&self) -> Duration {
        let mut patience = IDLE;
        let mut within = |time: Duration| patience = patience.min(time);
        if self.is_playing {
            within(if self.resting && self.mini.is_none() {
                HIDDEN
            } else if self.shows_lyrics() {
                LYRICS
            } else {
                // Be on time for the next second of the clock.
                let speed = f64::from(self.preferences.playback_speed).max(0.1);
                let second = (1. - self.position.max(0.).fract()) / speed + 0.01;
                PLAYING.min(Duration::from_secs_f64(second))
            });
            within(left(self.saved_at, SAVE_POSITION).max(FADING));
        }
        if self.sleep_timer.is_some() {
            within(if self.timer_gain < 1. {
                FADING
            } else {
                PLAYING
            });
        }
        if let Some(since) = self.preferences_changed {
            within(left(since, SETTLE));
        }
        if self.notice_expires() {
            within(left(self.status_seen.1, self.notice_time()));
        }
        if self.initialized
            && !self.metadata_busy()
            && let Some(settled) = self.opening.settles_in()
        {
            within(settled);
        }
        patience.max(Duration::from_millis(10))
    }

    /// Whether lines of the song are on screen that follow the music.
    fn shows_lyrics(&self) -> bool {
        !self.lyric_lines.is_empty()
            && if self.immersive {
                self.preferences.beside_artwork == Beside::Lyrics
            } else {
                self.page == Page::Lyrics || self.right_drawer == Some(RightDrawer::Lyrics)
            }
    }

    /// Errors stay until they are dismissed or replaced.
    fn notice_expires(&self) -> bool {
        !(self.status.is_empty()
            || self.status.ends_with('…')
            || self.status_error.as_ref() == Some(&self.status))
    }

    fn notice_time(&self) -> Duration {
        if self.warnings.unread() > 0 {
            WARNING_NOTICE
        } else {
            NOTICE
        }
    }

    /// Clear finished notices after a while.
    fn expire_status(&mut self) -> bool {
        if self.status_seen.0 != self.status {
            self.status_seen = (self.status.clone(), Instant::now());
            return false;
        }
        if !self.notice_expires() || self.status_seen.1.elapsed() < self.notice_time() {
            return false;
        }
        self.status.clear();
        self.warnings.read();
        true
    }

    /// Take in everything that happened since the last time.
    fn catch_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Ok(event) = self.library.events.try_recv() {
            changed |= self.receive_library(event, window, cx);
        }
        while let Ok(event) = self.audio.events.try_recv() {
            changed |= self.receive_audio(event);
        }
        changed |= self.poll_files(window, cx);
        #[cfg(any(windows, target_os = "linux"))]
        {
            changed |= self.devices.receive();
        }
        changed |= self.receive_requests(window, cx);
        while let Some(event) = self.desktop_event() {
            self.receive_desktop(event, window, cx);
            changed = true;
        }
        changed |= self.poll_timer();
        changed |= self.expire_status();
        self.sync_preload();
        self.sync_tray();
        if !self.seeking {
            self.publish_playback();
        }
        covers::trim(window, self.mini.as_ref().map(|mini| mini.window), cx);
        if self.initialized
            && self.is_playing
            && !self.seeking
            && self.saved_at.elapsed() >= SAVE_POSITION
        {
            self.persist_position();
        }
        if self
            .preferences_changed
            .is_some_and(|since| since.elapsed() >= SETTLE)
        {
            self.save_preferences();
        }
        self.follow_position(changed, window, cx);
    }

    /// Move the seek bar, the clock, and the lyrics along, drawing no more than has changed.
    fn follow_position(&mut self, changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Following the song redraws lyrics and the dock only, not the whole window.
        let mut lyrics_moved = self.follow_drawer_lyrics();
        if self.right_drawer == Some(RightDrawer::Lyrics)
            && self.position != self.painted_position
            && self
                .drawer_line
                .and_then(|index| self.lyric_lines.get(index))
                .is_some_and(|line| !line.words.is_empty())
        {
            lyrics_moved = true;
        }
        if self.page == Page::Lyrics || self.immersive {
            let active = active_line(&self.lyric_lines, self.lyric_position());
            if active != self.lyric_index {
                self.lyric_index = active;
                lyrics_moved = true;
            }
            // Repaint while words light up one by one.
            lyrics_moved |= self.position != self.painted_position
                && self
                    .lyric_index
                    .and_then(|index| self.lyric_lines.get(index))
                    .is_some_and(|line| !line.words.is_empty());
        }
        // Most steps move the seek bar by less than a pixel. Repaint only when the clock or the bar
        // looks different.
        let mut moved = lyrics_moved || self.position as u64 != self.painted_position as u64;
        if !self.seeking {
            let percent = self.played_percent();
            let shown = match self.seek.read(cx).value() {
                SliderValue::Single(value) | SliderValue::Range(value, _) => value,
            };
            if percent != shown && (changed || moved || (shown - percent).abs() > 0.2) {
                self.seek
                    .update(cx, |slider, cx| slider.set_value(percent, window, cx));
                moved = true;
            }
        }
        if changed || moved {
            self.painted_position = self.position;
        }
        if changed {
            cx.notify();
        } else if moved {
            self.position_moved(lyrics_moved, cx);
        }
    }
}
