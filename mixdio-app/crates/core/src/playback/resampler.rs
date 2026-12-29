// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Audiophile-grade windowed-sinc resampling (Rubato) and channel routing.
//! Completely bypassed when source rate, channels, and playback speed match output.

use anyhow::{Context, Result, bail};
use rubato::{
    Adjustable, Async, FixedAsync, Resampler, SincInterpolationParameters, SincInterpolationType,
    WindowFunction, audioadapter_buffers::direct::InterleavedSlice,
};
use serde::{Deserialize, Serialize};

const MIN_RATE: u32 = 4_000;
const MAX_RATE: u32 = 1_536_000;
const MAX_CHANNELS: usize = 16;
const MAX_RATIO: f64 = 64.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResamplerQuality {
    Fast,
    #[default]
    High,
    Ultra,
}

impl ResamplerQuality {
    pub const ALL: [Self; 3] = [Self::Fast, Self::High, Self::Ultra];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::High => "High",
            Self::Ultra => "Highest",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Fast => "Sinc Fast",
            Self::High => "Sinc High",
            Self::Ultra => "Sinc Ultra",
        }
    }

    fn sinc_params(self) -> SincInterpolationParameters {
        match self {
            Self::Fast => SincInterpolationParameters {
                sinc_len: 64,
                f_cutoff: Some(0.92),
                interpolation: SincInterpolationType::Linear,
                oversampling_factor: 128,
                window: WindowFunction::Blackman2,
            },
            Self::High => SincInterpolationParameters {
                sinc_len: 128,
                f_cutoff: Some(0.95),
                interpolation: SincInterpolationType::Cubic,
                oversampling_factor: 256,
                window: WindowFunction::BlackmanHarris2,
            },
            Self::Ultra => SincInterpolationParameters {
                sinc_len: 256,
                f_cutoff: Some(0.965),
                interpolation: SincInterpolationType::Cubic,
                oversampling_factor: 512,
                window: WindowFunction::BlackmanHarris2,
            },
        }
    }
}

/// Convert interleaved channel layout (`src_ch` -> `dst_ch`) without distorting stereo image.
pub fn remix_channels(input: &[f32], src_ch: usize, dst_ch: usize, out: &mut Vec<f32>) {
    out.clear();
    if src_ch == 0 || dst_ch == 0 {
        return;
    }
    if src_ch == dst_ch {
        out.extend_from_slice(input);
        return;
    }
    let frames = input.len() / src_ch;
    out.reserve(frames * dst_ch);
    for frame in input.chunks_exact(src_ch) {
        if src_ch == 1 && dst_ch >= 2 {
            // Center mono in L + R and leave any surround/LFE channels silent.
            out.push(frame[0]);
            out.push(frame[0]);
            for _ in 2..dst_ch {
                out.push(0.0);
            }
        } else if src_ch >= 2 && dst_ch == 1 {
            out.push((frame[0] + frame[1]) * 0.5);
        } else if src_ch >= 6 && dst_ch == 2 {
            // Standard ITU-R BS.775 5.1/7.1 -> stereo fold-down.
            let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
            let c = frame[2] * inv_sqrt2;
            let ls = frame[4] * inv_sqrt2;
            let rs = frame[5] * inv_sqrt2;
            let mut l = frame[0] + c + ls;
            let mut r = frame[1] + c + rs;
            if src_ch >= 8 {
                l += frame[6] * inv_sqrt2;
                r += frame[7] * inv_sqrt2;
            }
            out.push(l * 0.65);
            out.push(r * 0.65);
        } else {
            for ch in 0..dst_ch {
                out.push(frame.get(ch).copied().unwrap_or(0.0));
            }
        }
    }
}

/// Frames of input the filter works on at once.
const CHUNK: usize = 1024;

pub struct SincResampler {
    inner: Async<f32>,
    channels: usize,
    src_rate: u32,
    dst_rate: u32,
    speed: f32,
    pending_in: Vec<f32>,
    /// Reused output of one chunk.
    chunk: Vec<f32>,
    out_buf: Vec<f32>,
    out_pos: usize,
    /// Frames the filter still emits before the first one of the music.
    lead_in: usize,
    /// Frames of music owed for everything put in so far, less those that came out.
    owed: f64,
    flushed: bool,
}

impl SincResampler {
    pub fn new(
        channels: usize,
        src_rate: u32,
        dst_rate: u32,
        speed: f32,
        quality: ResamplerQuality,
    ) -> Result<Self> {
        if channels == 0 || channels > MAX_CHANNELS {
            bail!("Unsupported channel count for resampling: {channels}");
        }
        if !(MIN_RATE..=MAX_RATE).contains(&src_rate) || !(MIN_RATE..=MAX_RATE).contains(&dst_rate)
        {
            bail!("Unsupported sample rate for resampling: {src_rate} -> {dst_rate} Hz");
        }
        let speed = sane_speed(speed);
        let ratio = f64::from(dst_rate) / (f64::from(src_rate) * f64::from(speed));
        if !ratio.is_finite() || ratio <= 0.0 || ratio > MAX_RATIO || ratio < (1.0 / MAX_RATIO) {
            bail!("Resampling ratio {ratio:.2} is outside supported bounds");
        }
        let inner = Async::<f32>::new_sinc(
            ratio,
            4.0,
            &quality.sinc_params(),
            CHUNK,
            channels,
            FixedAsync::Input,
        )
        .context("Could not initialize Rubato sinc resampler")?;
        let lead_in = inner.output_delay();
        Ok(Self {
            inner,
            channels,
            src_rate,
            dst_rate,
            speed,
            pending_in: Vec::with_capacity(CHUNK * channels * 2),
            chunk: Vec::new(),
            out_buf: Vec::new(),
            out_pos: 0,
            lead_in,
            owed: 0.,
            flushed: false,
        })
    }

    /// Whether another track with this rate can follow without a break in the filter.
    pub fn accepts(&self, src_rate: u32) -> bool {
        self.src_rate == src_rate && !self.flushed
    }

    fn ratio(&self) -> f64 {
        f64::from(self.dst_rate) / (f64::from(self.src_rate) * f64::from(self.speed))
    }

    pub fn set_speed(&mut self, speed: f32) {
        let speed = sane_speed(speed);
        if (speed - self.speed).abs() < 1e-4 {
            return;
        }
        self.speed = speed;
        let ratio = self.ratio();
        let _ = self.inner.set_resample_ratio(ratio, true);
    }

    pub fn reset(&mut self) {
        self.inner.reset();
        self.pending_in.clear();
        self.out_buf.clear();
        self.out_pos = 0;
        self.lead_in = self.inner.output_delay();
        self.owed = 0.;
        self.flushed = false;
    }

    /// Push interleaved input samples (already matching `self.channels`).
    pub fn push_input(&mut self, samples: &[f32]) {
        self.pending_in.extend_from_slice(samples);
        self.owed += (samples.len() / self.channels) as f64 * self.ratio();
    }

    /// Process available full chunks into the internal output queue.
    pub fn process_available(&mut self) -> Result<()> {
        let mut used = 0;
        loop {
            let frames = self.inner.input_frames_next();
            let end = used + frames * self.channels;
            if end > self.pending_in.len() {
                break;
            }
            let room = self.inner.output_frames_next();
            self.chunk.resize(room * self.channels, 0.);
            let input = InterleavedSlice::new(&self.pending_in[used..end], self.channels, frames)
                .context("Invalid resampler input slice")?;
            let mut output = InterleavedSlice::new_mut(&mut self.chunk, self.channels, room)
                .context("Invalid resampler output slice")?;
            let (_, made) = self.inner.process_into_buffer(&input, &mut output, None)?;
            used = end;
            self.keep(made);
        }
        self.pending_in.drain(..used);
        Ok(())
    }

    /// Queue the first `made` frames of the last chunk, without the delay of the filter.
    fn keep(&mut self, made: usize) {
        let skipped = self.lead_in.min(made);
        self.lead_in -= skipped;
        self.owed -= (made - skipped) as f64;
        if self.out_pos > 0 {
            self.out_buf.drain(..self.out_pos);
            self.out_pos = 0;
        }
        self.out_buf
            .extend_from_slice(&self.chunk[skipped * self.channels..made * self.channels]);
    }

    /// Push out what is left in the filter at the end of a stream, so that no samples are lost.
    pub fn finish(&mut self) -> Result<()> {
        if self.flushed {
            return Ok(());
        }
        self.flushed = true;
        while self.owed >= 0.5 {
            let prev_lead = self.lead_in;
            let prev_owed = self.owed;
            let missing = self.inner.input_frames_next() * self.channels;
            self.pending_in
                .resize(missing.max(self.pending_in.len()), 0.);
            self.process_available()?;
            if self.lead_in == prev_lead && self.owed >= prev_owed {
                break;
            }
        }
        // The silence that pushed the music out is not part of it.
        let extra = (-self.owed).round().max(0.) as usize * self.channels;
        let end = self.out_buf.len().saturating_sub(extra).max(self.out_pos);
        self.out_buf.truncate(end);
        self.owed = 0.;
        self.pending_in.clear();
        Ok(())
    }

    /// Frames of output that belong to the input so far and were not taken yet.
    pub fn waiting_frames(&self) -> u64 {
        let ready = self.available() / self.channels;
        (ready as f64 + self.owed.max(0.)).round() as u64
    }

    pub fn available(&self) -> usize {
        self.out_buf.len() - self.out_pos
    }

    /// Up to `limit` finished samples.
    pub fn take(&mut self, limit: usize) -> &[f32] {
        let start = self.out_pos;
        self.out_pos = self.out_buf.len().min(start + limit);
        &self.out_buf[start..self.out_pos]
    }
}

fn sane_speed(speed: f32) -> f32 {
    if speed.is_finite() {
        speed.clamp(0.5, 2.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(range: std::ops::Range<usize>) -> Vec<f32> {
        range
            .flat_map(|i| {
                let turn = 2. * std::f32::consts::PI * 1000. * i as f32 / 44_100.;
                [turn.sin() * 0.5; 2]
            })
            .collect()
    }

    fn all(r: &mut SincResampler) -> Vec<f32> {
        r.take(usize::MAX / 2).to_vec()
    }

    /// Half a sample of this tone, since the delay of the filter is only known in whole ones.
    const HALF_SAMPLE: f32 = 0.033;

    /// The same tone at 48 kHz, as the result should be.
    fn expected(frame: usize) -> f32 {
        (2. * std::f32::consts::PI * 1000. * frame as f32 / 48_000.).sin() * 0.5
    }

    #[test]
    fn converts_44100_to_48000_without_delay_or_loss() {
        let mut r = SincResampler::new(2, 44_100, 48_000, 1.0, ResamplerQuality::High).unwrap();
        r.push_input(&tone(0..4410));
        r.process_available().unwrap();
        r.finish().unwrap();
        let out = all(&mut r);
        assert_eq!(out.len(), 4800 * 2);
        for frame in 200..4600 {
            let error = (out[frame * 2] - expected(frame)).abs();
            assert!(error < HALF_SAMPLE, "frame {frame} is off by {error}");
        }
    }

    #[test]
    fn a_following_track_continues_the_wave() {
        let mut r = SincResampler::new(2, 44_100, 48_000, 1.0, ResamplerQuality::High).unwrap();
        r.push_input(&tone(0..3000));
        r.process_available().unwrap();
        assert_eq!(r.waiting_frames(), 3265);
        assert!(r.accepts(44_100) && !r.accepts(48_000));
        r.push_input(&tone(3000..6000));
        r.process_available().unwrap();
        r.finish().unwrap();
        assert!(!r.accepts(44_100));
        let out = all(&mut r);
        assert_eq!(out.len() / 2, 6531);
        for frame in 200..6300 {
            let error = (out[frame * 2] - expected(frame)).abs();
            assert!(error < HALF_SAMPLE, "frame {frame} is off by {error}");
        }
    }

    #[test]
    fn remix_channels_keeps_surround_silent_for_stereo_and_mono() {
        let mut out = Vec::new();
        remix_channels(&[0.25, -0.75], 2, 6, &mut out);
        assert_eq!(out, [0.25, -0.75, 0.0, 0.0, 0.0, 0.0]);

        remix_channels(&[0.25, -0.75], 2, 8, &mut out);
        assert_eq!(out, [0.25, -0.75, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);

        remix_channels(&[0.5], 1, 6, &mut out);
        assert_eq!(out, [0.5, 0.5, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn rejects_unbounded_sample_rates_and_ratios() {
        assert!(SincResampler::new(2, 1, 192_000, 1.0, ResamplerQuality::Fast).is_err());
        assert!(SincResampler::new(2, 44_100, 5_000_000, 1.0, ResamplerQuality::Fast).is_err());
        assert!(SincResampler::new(0, 44_100, 48_000, 1.0, ResamplerQuality::Fast).is_err());
        assert!(SincResampler::new(32, 44_100, 48_000, 1.0, ResamplerQuality::Fast).is_err());
        assert!(SincResampler::new(2, 4_000, 1_536_000, 0.5, ResamplerQuality::Fast).is_err());
    }

    #[test]
    fn finish_preserves_full_tail_at_high_upsampling_and_half_speed() {
        // 44.1 kHz -> 192 kHz at 0.5x speed (~8.7x ratio): 4410 input frames = 38,400 output frames.
        let mut r = SincResampler::new(2, 44_100, 192_000, 0.5, ResamplerQuality::Fast).unwrap();
        r.push_input(&tone(0..4410));
        r.process_available().unwrap();
        let mut drained = Vec::new();
        while r.available() > 0 {
            drained.extend_from_slice(r.take(2048 * 2));
        }
        r.finish().unwrap();
        // Flushed tail exceeds a single 2048-frame ring chunk and must drain completely in chunks.
        assert!(r.available() > 2048 * 2);
        while r.available() > 0 {
            drained.extend_from_slice(r.take(2048 * 2));
        }
        let frames = drained.len() / 2;
        assert!(
            frames.abs_diff(38_400) <= 2,
            "expected ~38400 frames, got {frames}"
        );
    }
}
