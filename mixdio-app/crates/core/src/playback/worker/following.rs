// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! From one track to the next: without a gap, or with one fading into the other.

use super::{
    super::{AudioEvent, Track},
    Handover, Heard, LoadError, Player, safe_gain,
    source::{BLOCK, Leaving, Source, scale_by_speed},
};
use std::time::Duration;

impl Player {
    pub(super) fn prepare(&mut self, track: Option<Track>) {
        self.prepared = None;
        let Some(mut track) = track else {
            return;
        };
        track.gain = safe_gain(track.gain);
        match Source::open(track) {
            Ok(source) => self.prepared = Some(source),
            // It fails again when it is its turn, which is early enough to say so.
            Err(error) => log::warn!("Could not prepare the next track: {error:#}"),
        }
    }

    pub(super) fn advance(&mut self) {
        let Some(out) = &self.output else {
            return;
        };
        let mut played = out.ring.take_played_frames();
        let seconds = f64::from(self.speed) / f64::from(out.info.sample_rate.max(1));
        match &mut self.handover {
            Some(next) if played < next.frames => next.frames -= played,
            Some(next) => {
                played -= next.frames;
                self.begin_next();
            }
            None => {}
        }
        if let Some(heard) = &mut self.heard {
            heard.seconds += played as f64 * seconds;
        }
    }

    /// The following track is heard from now on.
    fn begin_next(&mut self) {
        let Some(next) = self.handover.take() else {
            return;
        };
        self.heard = Some(Heard {
            track: next.track.clone(),
            duration: next.duration,
            seconds: 0.,
            sample_rate: next.sample_rate,
            channels: next.channels,
        });
        if let Some(out) = &self.output {
            out.ring.reset_clip_counter();
        }
        self.send(AudioEvent::Advanced {
            generation: self.generation,
            track: next.track,
            duration: next.duration,
        });
        self.report_path();
    }

    pub(super) fn fill(&mut self) {
        while let (Some(_), Some(out)) = (&self.source, &self.output) {
            let room = BLOCK * usize::from(out.info.channels);
            if out.ring.free_samples() < room {
                return;
            }
            if !self.fade_to_next() && self.source.as_ref().is_some_and(|source| source.ended) {
                self.leaving = None;
                if !self.drain_tail_or_join(room) {
                    return;
                }
                continue;
            }
            let (Some(source), Some(out)) = (&mut self.source, &self.output) else {
                return;
            };
            let channels = out.info.channels;
            source.read(channels, &mut self.raw, &mut self.block);
            // Two tracks at once can be louder than either; tag these exact frames so the
            // soft limiter activates and releases at the true audio boundary.
            let boosted = source.track.gain > 1. || self.leaving.is_some();
            if let Some(leaving) = &mut self.leaving
                && !leaving.mix(
                    &mut self.block,
                    channels,
                    &mut self.raw,
                    &mut self.leaving_block,
                )
            {
                self.leaving = None;
            }
            out.ring.push_with_boost(&self.block, boosted);
        }
    }

    /// Begin the following track over the end of this one, once that is near enough. From then on
    /// it is the one that counts, and this one only fades away.
    fn fade_to_next(&mut self) -> bool {
        let target = self.target();
        let (Some(source), Some(out), Some(next)) = (&self.source, &self.output, &self.prepared)
        else {
            return false;
        };
        let wanted = next.track.crossfade;
        let suits = !wanted.is_zero()
            && !source.ended
            && self.handover.is_none()
            && self.leaving.is_none()
            // An exclusive device plays one format at a time.
            && !self.needs_reopen_for(next.decoder.sample_rate(), next.decoder.channels());
        // A short track is not over before the one ahead of it (scaled for playback speed).
        let longest = next.duration.map_or(wanted, |all| {
            wanted.min(scale_by_speed(all, self.speed) / 2)
        });
        let Some(length) = source
            .left(self.speed)
            .filter(|left| suits && *left <= longest && !left.is_zero())
        else {
            return false;
        };
        let frames = out.ring.waiting_frames();
        let (Some(mut next), Some(source)) = (self.prepared.take(), self.source.take()) else {
            return false;
        };
        if let Err(error) = next.convert_for(target) {
            self.source = Some(source);
            self.fail(format!("Next track could not be played: {error:#}"), false);
            return false;
        }
        self.leaving = Some(Leaving::new(
            source,
            (length.as_secs_f64() * f64::from(target.rate)) as u64,
        ));
        self.follow_with(next, frames);
        true
    }

    /// Decode `next` from now on. It is heard once the frames before it were played.
    fn follow_with(&mut self, next: Source, frames: u64) {
        self.handover = Some(Handover {
            frames,
            track: next.track.clone(),
            duration: next.duration,
            sample_rate: next.decoder.sample_rate(),
            channels: next.decoder.channels(),
        });
        self.source = Some(next);
    }

    /// Drain any flushed resampler tail from the ended track without dropping samples, then let
    /// the following track join the buffer behind it.
    fn drain_tail_or_join(&mut self, room: usize) -> bool {
        let target = self.target();
        let next_can_join = self.handover.is_none()
            && self.prepared.as_ref().is_some_and(|next| {
                // An exclusive device has to switch to the format of the next track first.
                !self.needs_reopen_for(next.decoder.sample_rate(), next.decoder.channels())
            });
        let next_rate = next_can_join
            .then(|| {
                self.prepared
                    .as_ref()
                    .map(|next| next.decoder.sample_rate())
            })
            .flatten();
        let (Some(source), Some(out)) = (&mut self.source, &self.output) else {
            return false;
        };
        if let Some(rate) = next_rate
            && let Some(resampler) = source
                .resampler
                .take_if(|resampler| resampler.accepts(rate))
        {
            // One filter runs through both tracks, so there is no seam between them.
            let frames = out.ring.waiting_frames() + resampler.waiting_frames();
            let Some(mut next) = self.prepared.take() else {
                return false;
            };
            next.resampler = Some(resampler);
            self.follow_with(next, frames);
            return true;
        }

        // Flush once and drain the tail in ring-sized chunks so upsampling / slow speed never
        // truncates the end of a track.
        source.finish_resampler();
        if source.take_tail(room, &mut self.block) {
            let boosted = source.track.gain > 1.;
            out.ring.push_with_boost(&self.block, boosted);
            return true;
        }

        if !next_can_join {
            return false;
        }
        let frames = out.ring.waiting_frames();
        let Some(mut next) = self.prepared.take() else {
            return false;
        };
        if let Err(error) = next.convert_for(target) {
            self.fail(format!("Next track could not be played: {error:#}"), false);
            return false;
        }
        self.follow_with(next, frames);
        true
    }

    /// End the track once all of it was heard.
    pub(super) fn conclude(&mut self) {
        let drained = self
            .source
            .as_ref()
            .is_some_and(|source| source.ended && !source.has_tail())
            && self
                .output
                .as_ref()
                .is_some_and(|out| out.ring.buffered_samples() == 0);
        if !drained {
            return;
        }
        self.begin_next();
        let Some(next) = self.prepared.take() else {
            self.forget_track();
            self.send(AudioEvent::Finished {
                generation: self.generation,
            });
            return;
        };
        // The device has to change its format between these tracks.
        let (track, duration) = (next.track.clone(), next.duration);
        self.prepared = Some(next);
        match self.load(track.clone(), Duration::ZERO) {
            Ok(_) => {
                self.send(AudioEvent::Advanced {
                    generation: self.generation,
                    track,
                    duration,
                });
                self.report_path();
                self.fill();
            }
            Err(LoadError::Track(error) | LoadError::Output(error)) => {
                log::error!("Could not continue with the next track: {error:#}");
                self.forget_track();
                self.send(AudioEvent::Finished {
                    generation: self.generation,
                });
            }
        }
    }
}
