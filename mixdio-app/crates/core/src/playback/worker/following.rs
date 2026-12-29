// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! From one track to the next: without a gap, or with one fading into the other.

use super::{
    super::{AudioEvent, Track, output::OutputMode},
    Handover, Heard, LoadError, Player, safe_gain,
    source::{BLOCK, Leaving, Source},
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
                if !self.join_next() {
                    return;
                }
            }
            let (Some(source), Some(out)) = (&mut self.source, &self.output) else {
                return;
            };
            let channels = out.info.channels;
            source.read(channels, &mut self.raw, &mut self.block);
            // Two tracks at once can be louder than either.
            out.ring
                .set_boosted(source.track.gain > 1. || self.leaving.is_some());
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
            out.ring.push(&self.block);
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
            // An exclusive device plays one rate at a time.
            && (self.mode != OutputMode::Exclusive
                || next.decoder.sample_rate() == target.rate);
        // A short track is not over before the one ahead of it.
        let longest = next.duration.map_or(wanted, |all| wanted.min(all / 2));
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
        });
        self.source = Some(next);
    }

    /// Let the following track join the buffer behind the end of this one.
    fn join_next(&mut self) -> bool {
        let target = self.target();
        let (Some(source), Some(out)) = (&mut self.source, &self.output) else {
            return false;
        };
        let rate = |next: &Source| next.decoder.sample_rate();
        let joins = self.handover.is_none()
            && self.prepared.as_ref().is_some_and(|next| {
                // An exclusive device has to switch to the rate of the next track first.
                self.mode != OutputMode::Exclusive || rate(next) == target.rate
            });
        let next = if joins { self.prepared.take() } else { None };
        let Some(mut next) = next else {
            source.flush(&mut self.block);
            out.ring.push(&self.block);
            return false;
        };
        let continued = source
            .resampler
            .take_if(|resampler| resampler.accepts(rate(&next)));
        let mut frames = out.ring.waiting_frames();
        if let Some(resampler) = continued {
            // One filter runs through both tracks, so there is no seam between them.
            frames += resampler.waiting_frames();
            next.resampler = Some(resampler);
        } else {
            source.flush(&mut self.block);
            out.ring.push(&self.block);
            frames = out.ring.waiting_frames();
            if let Err(error) = next.convert_for(target) {
                self.fail(format!("Next track could not be played: {error:#}"), false);
                return false;
            }
        }
        self.follow_with(next, frames);
        true
    }

    /// End the track once all of it was heard.
    pub(super) fn conclude(&mut self) {
        let drained = self.source.as_ref().is_some_and(|source| source.ended)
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
        // The device has to change its rate between these tracks.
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
