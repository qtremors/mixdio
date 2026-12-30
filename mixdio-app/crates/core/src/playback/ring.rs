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
    played_frames: AtomicU64,
    clipped: AtomicU64,
    channels: usize,
    rate: u32,
    capacity: usize,
}

struct Stage {
    samples: VecDeque<f32>,
    /// Run-length encoded `(frames, boosted)` queue synchronized with `samples`.
    boost_runs: VecDeque<(usize, bool)>,
    /// Default boosted state used by `push` when `set_boosted` is used directly.
    default_boosted: bool,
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
                boost_runs: VecDeque::new(),
                default_boosted: false,
                processor: Processor::new(channels, rate, effects),
                level: gain,
                open: 1.,
                leaving: (0, 0),
                entering: 0,
            }),
            paused: AtomicBool::new(false),
            gain: AtomicU32::new(gain.to_bits()),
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

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn push(&self, data: &[f32]) -> usize {
        let mut stage = self.stage();
        let boosted = stage.default_boosted;
        self.push_locked(&mut stage, data, boosted)
    }

    /// Push interleaved samples tagged with whether they are amplified or crossfaded, so the soft
    /// limiter engages and releases on the exact boundary frame instead of 400 ms early.
    pub fn push_with_boost(&self, data: &[f32], boosted: bool) -> usize {
        let mut stage = self.stage();
        stage.default_boosted = boosted;
        self.push_locked(&mut stage, data, boosted)
    }

    fn push_locked(&self, stage: &mut Stage, data: &[f32], boosted: bool) -> usize {
        let free = self.capacity.saturating_sub(stage.samples.len());
        let count = (data.len().min(free) / self.channels) * self.channels;
        if count == 0 {
            return 0;
        }
        stage.samples.extend(&data[..count]);
        let frames = count / self.channels;
        if let Some((last_frames, last_boosted)) = stage.boost_runs.back_mut()
            && *last_boosted == boosted
        {
            *last_frames += frames;
        } else {
            stage.boost_runs.push_back((frames, boosted));
        }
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
        let kept_frames = stage.leaving.0;
        let kept = kept_frames * self.channels;
        stage.samples.truncate(kept);
        truncate_boost_runs(&mut stage.boost_runs, kept_frames);
        if kept_frames == 0 {
            stage.processor.reset();
        }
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

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_boosted(&self, boosted: bool) {
        self.stage().default_boosted = boosted;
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
        if paused && (stage.samples.is_empty() || stage.open < step * 0.5) {
            stage.open = 0.;
        }
        let mut remaining = count;
        let mut offset = 0usize;
        let mut clipped = 0u64;
        while remaining > 0 {
            let (run_frames, boosted) = match stage.boost_runs.front_mut() {
                Some((frames, boosted)) => {
                    let take = (*frames).min(remaining);
                    let b = *boosted;
                    *frames -= take;
                    if *frames == 0 {
                        stage.boost_runs.pop_front();
                    }
                    (take, b)
                }
                None => (remaining, stage.default_boosted),
            };
            let end = offset + run_frames * self.channels;
            let limiter = stage.processor.limits(boosted);
            clipped += limit(&mut heard[offset..end], limiter);
            offset = end;
            remaining -= run_frames;
        }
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

fn truncate_boost_runs(runs: &mut VecDeque<(usize, bool)>, mut keep_frames: usize) {
    let mut kept_entries = 0;
    while kept_entries < runs.len() && keep_frames > 0 {
        if runs[kept_entries].0 <= keep_frames {
            keep_frames -= runs[kept_entries].0;
            kept_entries += 1;
        } else {
            runs[kept_entries].0 = keep_frames;
            keep_frames = 0;
            kept_entries += 1;
        }
    }
    runs.truncate(kept_entries);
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

    #[test]
    fn boosted_limiter_applies_at_exact_frame_boundary() {
        let ring = ring(1.);
        // 4 frames of bit-perfect audio above limiter knee (0.94) but <= 1.0.
        ring.push_with_boost(&[0.96, -0.96].repeat(4), false);
        // 4 frames of crossfade/boosted audio that requires soft-limiting.
        ring.push_with_boost(&[1.05, 0.96].repeat(4), true);
        // 4 frames of bit-perfect audio following the crossfade.
        ring.push_with_boost(&[0.96, -0.96].repeat(4), false);

        let out = pull(&ring, 12);
        // First 4 frames stay bit-exact untouched.
        assert_eq!(&out[0..8], &[0.96, -0.96].repeat(4));
        // Middle 4 frames are soft-limited (both 1.05 and 0.96 bend smoothly above 0.94 knee).
        for frame in out[8..16].as_chunks::<2>().0 {
            assert!(frame[0] > 0.94 && frame[0] < 1.0, "got {}", frame[0]);
            assert!(frame[1] > 0.94 && frame[1] < 0.96, "got {}", frame[1]);
        }
        // Final 4 frames return to bit-exact untouched immediately at the boundary.
        assert_eq!(&out[16..24], &[0.96, -0.96].repeat(4));
    }

    #[test]
    fn clear_resets_iir_filter_state_even_while_paused() {
        let mut fx = Effects {
            enabled: true,
            ..Effects::default()
        };
        fx.bands[0] = 12.0; // Strong low-frequency boost so biquad delay lines hold energy.
        let ring = RingQueue::new(2, RATE, 1.0, fx);
        ring.push(&[0.5; 200]);
        let _ = pull(&ring, 100);
        // Pause and drain until fully closed (stage.open == 0.0).
        ring.set_paused(true);
        ring.push(&[0.5; 4000]);
        let _ = pull(&ring, 2000);
        // Clear while paused must reset stale biquad delay lines.
        ring.clear(false);
        ring.set_paused(false);
        ring.push(&[0.0; 64]);
        let out = pull(&ring, 32);
        assert!(
            out.iter().all(|&s| s == 0.0),
            "stale IIR filter state leaked after paused clear: {out:?}"
        );
    }
}
