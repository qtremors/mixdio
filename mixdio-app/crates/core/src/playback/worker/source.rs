// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Tracks while they are decoded: read, converted for the device, and faded into each other.

use super::super::{
    Track,
    crossfade::Crossfade,
    decoder::UniversalDecoder,
    resampler::{ResamplerQuality, SincResampler, remix_channels},
};
use anyhow::Result;
use std::{collections::VecDeque, time::Duration};

/// Frames decoded at once.
pub(super) const BLOCK: usize = 2048;

/// A track being decoded.
pub(super) struct Source {
    pub(super) track: Track,
    pub(super) decoder: UniversalDecoder,
    pub(super) duration: Option<Duration>,
    pub(super) resampler: Option<SincResampler>,
    /// The decoder has nothing left. The resampler can still hold the end of the track.
    pub(super) ended: bool,
}

/// What the device converts to.
#[derive(Clone, Copy)]
pub(super) struct Target {
    pub(super) rate: u32,
    pub(super) channels: u16,
    pub(super) speed: f32,
    pub(super) quality: ResamplerQuality,
}

impl Source {
    pub(super) fn open(track: Track) -> Result<Self> {
        let decoder =
            UniversalDecoder::open_segment(&track.path, track.segment_start, track.segment_end)?;
        Ok(Self {
            duration: decoder.total_duration(),
            track,
            decoder,
            resampler: None,
            ended: false,
        })
    }

    pub(super) fn seek(&mut self, position: Duration) -> Result<()> {
        self.decoder.seek(position)?;
        self.ended = false;
        if let Some(resampler) = &mut self.resampler {
            resampler.reset();
        }
        Ok(())
    }

    pub(super) fn convert_for(&mut self, target: Target) -> Result<()> {
        let rate = self.decoder.sample_rate();
        self.resampler = (rate != target.rate || is_changed(target.speed))
            .then(|| {
                SincResampler::new(
                    target.channels as usize,
                    rate,
                    target.rate,
                    target.speed,
                    target.quality,
                )
            })
            .transpose()?;
        Ok(())
    }

    /// Decode the next block for the device, or mark the end of the track.
    pub(super) fn read(&mut self, channels: u16, raw: &mut Vec<f32>, out: &mut Vec<f32>) {
        out.clear();
        let source_channels = self.decoder.channels() as usize;
        let channels = channels as usize;
        while !self.ended {
            if let Some(resampler) = &mut self.resampler
                && resampler.available() > 0
            {
                out.extend_from_slice(resampler.take(BLOCK * channels));
                return;
            }
            let count = self.decoder.read_samples(raw, BLOCK * source_channels);
            if count == 0 {
                self.ended = true;
                return;
            }
            remix_channels(&raw[..count], source_channels, channels, out);
            if self.track.gain != 1. {
                out.iter_mut().for_each(|sample| *sample *= self.track.gain);
            }
            let Some(resampler) = &mut self.resampler else {
                return;
            };
            resampler.push_input(out);
            out.clear();
            if let Err(error) = resampler.process_available() {
                log::error!("Could not convert the sample rate: {error:#}");
                self.ended = true;
            }
        }
    }

    /// How much there is left to decode, in time as it is heard.
    pub(super) fn left(&self, speed: f32) -> Option<Duration> {
        let left = self.duration?.saturating_sub(self.decoder.position());
        Some(scale_by_speed(left, speed))
    }

    /// Finish the resampler once decoding ends so its remaining tail can be drained in chunks.
    pub(super) fn finish_resampler(&mut self) {
        if let Some(resampler) = &mut self.resampler
            && let Err(error) = resampler.finish()
        {
            log::error!("Could not finish a track: {error:#}");
        }
    }

    /// Whether flushed or buffered samples are still waiting in the resampler.
    pub(super) fn has_tail(&self) -> bool {
        self.resampler.as_ref().is_some_and(|r| r.available() > 0)
    }

    /// Take up to `limit` remaining tail samples from the resampler.
    pub(super) fn take_tail(&mut self, limit: usize, out: &mut Vec<f32>) -> bool {
        out.clear();
        if let Some(resampler) = &mut self.resampler
            && resampler.available() > 0
        {
            out.extend_from_slice(resampler.take(limit));
            return !out.is_empty();
        }
        false
    }

    /// The end of the track that is still in the resampler.
    pub(super) fn flush(&mut self, out: &mut Vec<f32>) {
        self.finish_resampler();
        self.take_tail(usize::MAX / 2, out);
    }
}

/// A track that fades out under the one that follows it.
pub(super) struct Leaving {
    pub(super) source: Source,
    /// Decoded audio that was not mixed yet.
    samples: VecDeque<f32>,
    fade: Crossfade,
}

impl Leaving {
    /// Fade a track out over some frames.
    pub(super) fn new(source: Source, frames: u64) -> Self {
        Self {
            source,
            samples: VecDeque::new(),
            fade: Crossfade::new(frames),
        }
    }

    /// Mix the track into what follows it. Returns whether some of it is left.
    pub(super) fn mix(
        &mut self,
        entering: &mut [f32],
        channels: u16,
        raw: &mut Vec<f32>,
        block: &mut Vec<f32>,
    ) -> bool {
        while self.samples.len() < entering.len() && !self.source.ended {
            self.source.read(channels, raw, block);
            if self.source.ended {
                self.source.flush(block);
            }
            self.samples.extend(block.iter());
        }
        let count = self.samples.len().min(entering.len());
        let leaving = &self.samples.make_contiguous()[..count];
        self.fade.mix(entering, leaving, usize::from(channels));
        self.samples.drain(..count);
        !self.fade.is_over()
    }
}

pub(super) fn scale_by_speed(duration: Duration, speed: f32) -> Duration {
    let speed = if speed.is_finite() {
        speed.clamp(0.5, 2.0)
    } else {
        1.0
    };
    Duration::try_from_secs_f64(duration.as_secs_f64() / f64::from(speed)).unwrap_or(Duration::MAX)
}

pub(super) fn is_changed(speed: f32) -> bool {
    (speed - 1.).abs() > 1e-4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_by_speed_scales_accurately_and_never_panics() {
        assert_eq!(
            scale_by_speed(Duration::from_secs(10), 2.0),
            Duration::from_secs(5)
        );
        assert_eq!(
            scale_by_speed(Duration::from_secs(10), 0.5),
            Duration::from_secs(20)
        );
        assert_eq!(
            scale_by_speed(Duration::from_secs(10), 0.0),
            Duration::from_secs(20)
        );
        assert_eq!(
            scale_by_speed(Duration::from_secs(10), -1.0),
            Duration::from_secs(20)
        );
        assert_eq!(
            scale_by_speed(Duration::from_secs(10), f32::NAN),
            Duration::from_secs(10)
        );
        assert_eq!(
            scale_by_speed(Duration::from_secs(10), f32::INFINITY),
            Duration::from_secs(10)
        );
        assert_eq!(scale_by_speed(Duration::MAX, 0.5), Duration::MAX);
    }
}
