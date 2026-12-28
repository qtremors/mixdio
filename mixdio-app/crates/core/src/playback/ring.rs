// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Decoded audio on its way to the device.
//!
//! Effects, volume, and pausing act where the device takes its audio, so they are heard at once
//! instead of after everything that is already buffered. Whatever would interrupt the wave ramps
//! over a few milliseconds, because a jump is heard as a click.

use super::effects::{Effects, Processor, limit};
use std::{
    collections::VecDeque,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
};

/// How much decoded audio waits for the device.
const BUFFER_MS: usize = 400;
/// How long pausing and a full volume change take.
const RAMP_MS: usize = 20;
/// How long audio takes to leave and enter when playback jumps.
const SPLICE_MS: usize = 10;

pub struct RingQueue {
    stage: Mutex<Stage>,
    paused: AtomicBool,
    /// Wanted volume as the bits of an `f32`.
    gain: AtomicU32,
    /// Whether a track is amplified, which can push it past full scale without any effect.
    boosted: AtomicBool,
    played_frames: AtomicU64,
    clipped: AtomicU64,
    channels: usize,
    rate: u32,
    capacity: usize,
}

struct Stage {
    samples: VecDeque<f32>,
    processor: Processor,
    /// Volume and openness as last heard, on their way to what is wanted.
    level: f32,
    open: f32,
    /// Frames left, and in all, from before playback jumped. They fade out.
    leaving: (usize, usize),
    /// Frames after a jump that still fade in.
    entering: usize,
}

impl RingQueue {
    pub fn new(channels: u16, rate: u32, gain: f32, effects: Effects) -> Self {
        let channels = usize::from(channels.max(1));
        let capacity = (rate as usize * BUFFER_MS / 1000).max(8192) * channels;
        Self {
            stage: Mutex::new(Stage {
                samples: VecDeque::with_capacity(capacity),
                processor: Processor::new(channels, rate, effects),
                level: gain,
                open: 1.,
                leaving: (0, 0),
                entering: 0,
            }),
            paused: AtomicBool::new(false),
            gain: AtomicU32::new(gain.to_bits()),
            boosted: AtomicBool::new(false),
            played_frames: AtomicU64::new(0),
            clipped: AtomicU64::new(0),
            channels,
            rate: rate.max(1),
            capacity,
        }
    }

    fn stage(&self) -> MutexGuard<'_, Stage> {
        // Sound goes on even if another thread failed while it held the audio.
        self.stage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn frames_in(&self, milliseconds: usize) -> usize {
        (self.rate as usize * milliseconds / 1000).max(1)
    }

    pub fn push(&self, data: &[f32]) -> usize {
        let mut stage = self.stage();
        let count = data
            .len()
            .min(self.capacity.saturating_sub(stage.samples.len()));
        stage.samples.extend(&data[..count]);
        count
    }

    pub fn buffered_samples(&self) -> usize {
        self.stage().samples.len()
    }

    /// Frames still to be heard, without those left over from before a jump.
    pub fn waiting_frames(&self) -> u64 {
        let stage = self.stage();
        (stage.samples.len() / self.channels).saturating_sub(stage.leaving.0) as u64
    }

    pub fn free_samples(&self) -> usize {
        self.capacity.saturating_sub(self.buffered_samples())
    }

    /// Drop what is buffered. A moment of it stays to fade out, and with `fade_in` whatever comes
    /// next enters the same way, which suits audio from the middle of a track.
    pub fn clear(&self, fade_in: bool) {
        let splice = self.frames_in(SPLICE_MS);
        let mut stage = self.stage();
        let silent = stage.open == 0.;
        if silent {
            stage.leaving = (0, 0);
        } else if stage.leaving.0 == 0 {
            let kept = splice.min(stage.samples.len() / self.channels);
            stage.leaving = (kept, kept);
        }
        let kept = stage.leaving.0 * self.channels;
        stage.samples.truncate(kept);
        stage.entering = if fade_in { splice } else { 0 };
        drop(stage);
        self.take_played_frames();
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    pub fn set_boosted(&self, boosted: bool) {
        self.boosted.store(boosted, Ordering::Relaxed);
    }

    pub fn set_effects(&self, effects: Effects) {
        self.stage().processor.update(effects);
    }

    pub fn take_played_frames(&self) -> u64 {
        self.played_frames.swap(0, Ordering::Relaxed)
    }

    pub fn clipped_samples(&self) -> u64 {
        self.clipped.load(Ordering::Relaxed)
    }

    pub fn reset_clip_counter(&self) {
        self.clipped.store(0, Ordering::Relaxed);
    }

    /// Give the device its next samples. Silence follows when there are too few.
    pub fn pull_f32(&self, out: &mut [f32]) {
        let mut stage = self.stage();
        let stage = &mut *stage;
        let paused = self.is_paused();
        if paused && stage.open == 0. {
            out.fill(0.);
            return;
        }
        let step = 1. / self.frames_in(RAMP_MS) as f32;
        let mut count = out.len().min(stage.samples.len()) / self.channels;
        if paused {
            // Take no more than the fade needs, so that resuming goes on from there.
            count = count.min((stage.open / step).ceil() as usize);
        }
        let (heard, silent) = out.split_at_mut(count * self.channels);
        silent.fill(0.);
        let (first, second) = stage.samples.as_slices();
        let split = first.len().min(heard.len());
        heard[..split].copy_from_slice(&first[..split]);
        let rest = heard.len() - split;
        heard[split..].copy_from_slice(&second[..rest]);
        stage.samples.drain(..heard.len());

        let left = self.splice(stage, heard);
        stage.processor.process(heard);
        self.level(stage, heard, paused, step);
        if paused && stage.samples.is_empty() {
            stage.open = 0.;
        }
        let limiter = stage.processor.limits(self.boosted.load(Ordering::Relaxed));
        let clipped = limit(heard, limiter);
        if clipped > 0 {
            self.clipped.fetch_add(clipped, Ordering::Relaxed);
        }
        if count > left {
            self.played_frames
                .fetch_add((count - left) as u64, Ordering::Relaxed);
        }
    }

    /// Fade between the audio around a jump. Returns how many frames were from before it.
    fn splice(&self, stage: &mut Stage, samples: &mut [f32]) -> usize {
        let before = stage.leaving.0;
        if before == 0 && stage.entering == 0 {
            return 0;
        }
        let splice = self.frames_in(SPLICE_MS);
        for frame in samples.chunks_exact_mut(self.channels) {
            let (left, all) = stage.leaving;
            let factor = if left > 0 {
                stage.leaving.0 -= 1;
                left as f32 / all as f32
            } else if stage.entering > 0 {
                stage.entering -= 1;
                1. - stage.entering as f32 / splice as f32
            } else {
                break;
            };
            frame.iter_mut().for_each(|sample| *sample *= factor);
        }
        before - stage.leaving.0
    }

    /// Apply the volume, moving towards what is wanted by one step for each frame.
    fn level(&self, stage: &mut Stage, samples: &mut [f32], paused: bool, step: f32) {
        let gain = f32::from_bits(self.gain.load(Ordering::Relaxed));
        let open = if paused { 0. } else { 1. };
        let mut frames = samples.chunks_exact_mut(self.channels);
        while stage.level != gain || stage.open != open {
            let Some(frame) = frames.next() else {
                return;
            };
            stage.level = towards(stage.level, gain, step);
            stage.open = towards(stage.open, open, step);
            let factor = stage.level * stage.open;
            frame.iter_mut().for_each(|sample| *sample *= factor);
        }
        let factor = gain * open;
        // At full volume the samples of a bit-perfect track stay exactly as they are.
        if factor != 1. {
            for sample in frames.flatten() {
                *sample *= factor;
            }
        }
    }
}

fn towards(from: f32, to: f32, step: f32) -> f32 {
    if (to - from).abs() <= step {
        to
    } else {
        from + step.copysign(to - from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn ring(gain: f32) -> RingQueue {
        RingQueue::new(2, RATE, gain, Effects::default())
    }

    fn pull(ring: &RingQueue, frames: usize) -> Vec<f32> {
        let mut out = vec![9.; frames * 2];
        ring.pull_f32(&mut out);
        out
    }

    /// The largest step between neighbouring samples of the left channel.
    fn jump(samples: &[f32]) -> f32 {
        let left: Vec<f32> = samples.iter().copied().step_by(2).collect();
        left.windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0., f32::max)
    }

    #[test]
    fn full_volume_passes_samples_untouched_and_silence_follows_them() {
        let ring = ring(1.);
        let samples: Vec<f32> = (0..200).map(|n| (n as f32 * 0.37).sin()).collect();
        assert_eq!(ring.push(&samples), 200);
        let out = pull(&ring, 150);
        assert_eq!(out[..200], samples[..]);
        assert!(out[200..].iter().all(|sample| *sample == 0.));
        assert_eq!(ring.take_played_frames(), 100, "silence is not playback");
    }

    #[test]
    fn volume_changes_what_is_already_buffered_without_a_click() {
        let ring = ring(1.);
        ring.push(&vec![0.5; 9_600]);
        assert_eq!(pull(&ring, 100)[198], 0.5);
        ring.set_gain(0.2);
        let out = pull(&ring, 2_000);
        assert!(jump(&out) < 0.002, "{}", jump(&out));
        assert!((out[3_998] - 0.1).abs() < 1e-5, "{}", out[3_998]);
    }

    #[test]
    fn pausing_fades_and_resuming_continues_from_the_same_place() {
        let ring = ring(1.);
        ring.push(&vec![0.5; 19_200]);
        pull(&ring, 100);
        ring.set_paused(true);
        let before = ring.waiting_frames();
        let out = pull(&ring, 2_000);
        assert!(jump(&out) < 0.002);
        assert_eq!(out[3_998], 0.);
        let left = ring.waiting_frames();
        assert!(before - left <= 961, "only the fade is used up");
        pull(&ring, 2_000);
        assert!(left - ring.waiting_frames() <= 1, "nothing plays any more");
        ring.set_paused(false);
        let out = pull(&ring, 2_000);
        assert!(jump(&out) < 0.002);
        assert_eq!(out[3_998], 0.5);
    }

    #[test]
    fn jumping_fades_the_old_audio_out_and_the_new_in() {
        let ring = ring(1.);
        ring.push(&vec![0.5; 9_600]);
        pull(&ring, 100);
        ring.clear(true);
        ring.push(&vec![-0.5; 9_600]);
        assert_eq!(ring.waiting_frames(), 4_800);
        let out = pull(&ring, 2_000);
        assert!(jump(&out) < 0.01, "{}", jump(&out));
        assert_eq!(out[3_998], -0.5);
        assert_eq!(ring.take_played_frames(), 2_000 - 480);
    }

    #[test]
    fn a_new_track_starts_at_full_strength() {
        let ring = ring(1.);
        ring.clear(false);
        ring.push(&[0.75; 8]);
        assert_eq!(pull(&ring, 4), [0.75; 8]);
        // While paused there is nothing to fade out.
        ring.push(&[0.75; 8]);
        ring.set_paused(true);
        pull(&ring, 2_000);
        ring.clear(false);
        assert_eq!(ring.buffered_samples(), 0);
    }

    #[test]
    fn samples_past_full_scale_are_limited_and_counted() {
        let ring = ring(1.);
        ring.push(&[1.5, -1.5]);
        assert_eq!(pull(&ring, 1), [1., -1.]);
        assert_eq!(ring.clipped_samples(), 2);
        ring.reset_clip_counter();
        ring.set_boosted(true);
        ring.push(&[1.5, 0.5]);
        let out = pull(&ring, 1);
        assert!(out[0] > 0.94 && out[0] <= 1.);
        assert_eq!(out[1], 0.5);
    }
}
