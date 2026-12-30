// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The output: opening it, keeping it while it suits, and letting it rest.

use super::{
    super::output::{self, AudioOutput, OutputMode, Sound, Standing},
    FAILS_AGAIN, Player, REST_AFTER,
    source::Target,
    why_silent,
};
use crate::settings::amplitude;
use anyhow::Result;
use std::time::Instant;

impl Player {
    /// Move along when music belongs on another output now, and pause when this one is gone.
    pub(super) fn check_device(&mut self) {
        let changed = self.watch.has_changed();
        let Some(out) = &self.output else {
            return;
        };
        let failure = out.failure();
        if !changed && failure.is_none() {
            return;
        }
        let name = out.info.device_name.clone();
        let standing = output::standing(&name, self.device.as_deref());
        if standing == Standing::Right && failure.is_none() {
            return;
        }
        if !self.is_playing() {
            // The right one opens when there is something to play.
            self.output = None;
            self.requested_format = None;
            return;
        }
        // Waking from sleep, or another format, breaks a stream whose device is still there.
        let failing = failure.filter(|_| {
            let last = self.device_failed.replace(Instant::now());
            last.is_some_and(|last| last.elapsed() < FAILS_AGAIN)
        });
        match (standing, failing) {
            // Music that was meant for headphones should not go on aloud.
            (Standing::Gone, _) => {
                self.lose_device(format!("{name} was disconnected. Press Play to continue."));
            }
            (_, Some(error)) => {
                log::warn!("{name} failed again: {error}");
                self.lose_device(format!("{name} stopped working. Press Play to try again."));
            }
            _ => self.change_device(),
        }
    }

    /// Pause without a device. The track keeps its place until playback resumes.
    fn lose_device(&mut self, message: String) {
        self.output = None;
        self.requested_format = None;
        self.report_position();
        self.fail(message, false);
    }

    pub(super) fn rest_device(&mut self) {
        let playing = self.is_playing();
        let Some(out) = &mut self.output else {
            return;
        };
        if playing {
            self.silent_since = None;
            if let Err(error) = out.set_resting(false) {
                log::warn!("Could not wake {}: {error:#}", out.info.device_name);
                self.change_device();
            }
        } else if self.silent_since.get_or_insert_with(Instant::now).elapsed() >= REST_AFTER {
            if out.info.exclusive_active {
                // No other app can use the device until this one lets go of it.
                self.output = None;
                self.requested_format = None;
            } else {
                let _ = out.set_resting(true);
            }
        }
    }

    pub(super) fn silence(&self) {
        if let Some(out) = &self.output {
            out.ring.clear(false);
            out.ring.set_paused(true);
        }
    }

    pub(super) fn gain(&self) -> f32 {
        amplitude(self.volume) * self.fade
    }

    pub(super) fn apply_gain(&self) {
        if let Some(out) = &self.output {
            out.ring.set_gain(self.gain());
        }
    }

    pub(super) fn target(&self) -> Target {
        let (rate, channels) = self
            .output
            .as_ref()
            .map_or((48_000, 2), |out| (out.info.sample_rate, out.info.channels));
        Target {
            rate,
            channels,
            speed: self.speed,
            quality: self.quality,
        }
    }

    /// Whether switching to a track with `rate` and `channels` requires reopening the output.
    pub(super) fn needs_reopen_for(&self, rate: u32, channels: u16) -> bool {
        let Some(out) = &self.output else {
            return true;
        };
        if !out.info.exclusive_active {
            return false;
        }
        let rate = rate.max(44_100);
        let wanted_channels = channels.clamp(1, 2);
        out.info.sample_rate != rate || out.info.channels != wanted_channels
    }

    /// Open the chosen device, unless one is open in a way that suits audio with this rate.
    pub(super) fn open_device(&mut self, rate: u32, channels: u16) -> Result<()> {
        let rate = rate.max(44_100);
        let wanted_channels = channels.clamp(1, 2);
        let exclusive = self.mode == OutputMode::Exclusive;
        let reusable = self.output.as_ref().is_some_and(|out| {
            if !exclusive {
                true
            } else if out.info.exclusive_active {
                out.info.sample_rate == rate && out.info.channels == wanted_channels
            } else {
                self.requested_format == Some((rate, wanted_channels))
            }
        });
        if reusable && !self.chosen_is_back() {
            return Ok(());
        }
        // Two outputs cannot hold the same exclusive device.
        self.output = None;
        self.requested_format = None;
        self.output = Some(AudioOutput::open(
            self.device.as_deref(),
            self.mode,
            rate,
            wanted_channels,
            Sound {
                gain: self.gain(),
                effects: self.effects.clone(),
            },
        )?);
        self.requested_format = Some((rate, wanted_channels));
        Ok(())
    }

    /// Whether another device stands in for the chosen one, which is connected again. A new choice
    /// gives up the open device by itself.
    fn chosen_is_back(&self) -> bool {
        let chosen = self
            .device
            .as_deref()
            .filter(|name| !name.trim().is_empty());
        self.output.as_ref().is_some_and(|out| {
            let open = &out.info.device_name;
            chosen.is_some_and(|name| name != open)
                && output::standing(open, chosen) != Standing::Right
        })
    }

    /// Continue the track being heard on another device.
    pub(super) fn change_device(&mut self) {
        // Without a device, the next one opens once playback resumes.
        self.requested_format = None;
        if let Some(out) = self.output.take() {
            let paused = out.ring.is_paused();
            // An exclusive device has to be free before it can be opened again.
            drop(out);
            self.reopen(paused);
        }
    }

    /// Pause or play, on a new device if the last one was given up.
    pub(super) fn set_paused(&mut self, paused: bool) {
        if let Some(out) = &self.output {
            out.ring.set_paused(paused);
        } else if !paused {
            self.reopen(false);
        }
    }

    fn reopen(&mut self, paused: bool) {
        // Prefer the currently heard track's format rather than `self.source`, which may already
        // be decoding the next track during a gapless/crossfade handover.
        let (rate, channels) = if let Some(heard) = &self.heard {
            (heard.sample_rate, heard.channels)
        } else if let Some(source) = &self.source {
            (source.decoder.sample_rate(), source.decoder.channels())
        } else {
            return;
        };
        if let Err(error) = self.open_device(rate, channels) {
            self.forget_track();
            self.fail(why_silent(&error), true);
            return;
        }
        if let Some(out) = &self.output {
            out.ring.set_paused(paused);
        }
        self.convert_again();
    }
}
