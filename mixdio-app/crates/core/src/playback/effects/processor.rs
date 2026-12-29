// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Applies effects to audio on its way to the device.

use super::{CrossfeedMode, Effects, EqMode, FREQUENCIES, FilterType};
use std::f64::consts::PI;

#[derive(Clone, Copy)]
pub(super) struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Default for Biquad {
    fn default() -> Self {
        Self {
            b0: 1.,
            b1: 0.,
            b2: 0.,
            a1: 0.,
            a2: 0.,
            z1: 0.,
            z2: 0.,
        }
    }
}

impl Biquad {
    fn set_identity(&mut self) {
        self.b0 = 1.;
        self.b1 = 0.;
        self.b2 = 0.;
        self.a1 = 0.;
        self.a2 = 0.;
    }

    /// Standard Robert Bristow-Johnson Audio EQ Cookbook biquad design in `f64`.
    pub(super) fn set_filter(
        &mut self,
        kind: FilterType,
        frequency: f64,
        gain_db: f64,
        q: f64,
        rate: f64,
    ) {
        if rate <= 0. || frequency <= 0. || frequency >= rate * 0.495 {
            self.set_identity();
            return;
        }
        let q = q.clamp(0.1, 20.0);
        let w = 2.0 * PI * frequency / rate;
        let cos_w = w.cos();
        let sin_w = w.sin();
        let alpha = sin_w / (2.0 * q);
        let a = 10_f64.powf(gain_db / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterType::Peak => {
                if gain_db.abs() < 0.001 {
                    self.set_identity();
                    return;
                }
                (
                    1. + alpha * a,
                    -2. * cos_w,
                    1. - alpha * a,
                    1. + alpha / a,
                    -2. * cos_w,
                    1. - alpha / a,
                )
            }
            FilterType::LowShelf => {
                if gain_db.abs() < 0.001 {
                    self.set_identity();
                    return;
                }
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.) - (a - 1.) * cos_w + two_sqrt_a_alpha),
                    2. * a * ((a - 1.) - (a + 1.) * cos_w),
                    a * ((a + 1.) - (a - 1.) * cos_w - two_sqrt_a_alpha),
                    (a + 1.) + (a - 1.) * cos_w + two_sqrt_a_alpha,
                    -2. * ((a - 1.) + (a + 1.) * cos_w),
                    (a + 1.) + (a - 1.) * cos_w - two_sqrt_a_alpha,
                )
            }
            FilterType::HighShelf => {
                if gain_db.abs() < 0.001 {
                    self.set_identity();
                    return;
                }
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.) + (a - 1.) * cos_w + two_sqrt_a_alpha),
                    -2. * a * ((a - 1.) + (a + 1.) * cos_w),
                    a * ((a + 1.) + (a - 1.) * cos_w - two_sqrt_a_alpha),
                    (a + 1.) - (a - 1.) * cos_w + two_sqrt_a_alpha,
                    2. * ((a - 1.) - (a + 1.) * cos_w),
                    (a + 1.) - (a - 1.) * cos_w - two_sqrt_a_alpha,
                )
            }
            FilterType::LowPass => (
                (1. - cos_w) * 0.5,
                1. - cos_w,
                (1. - cos_w) * 0.5,
                1. + alpha,
                -2. * cos_w,
                1. - alpha,
            ),
            FilterType::HighPass => (
                (1. + cos_w) * 0.5,
                -(1. + cos_w),
                (1. + cos_w) * 0.5,
                1. + alpha,
                -2. * cos_w,
                1. - alpha,
            ),
        };
        if a0.abs() < 1e-12 {
            self.set_identity();
            return;
        }
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn sample(&mut self, input: f64) -> f64 {
        let out = self.b0 * input + self.z1;
        let z1 = self.b1 * input - self.a1 * out + self.z2;
        let z2 = self.b2 * input - self.a2 * out;
        if out.is_finite() && z1.is_finite() && z2.is_finite() {
            self.z1 = z1;
            self.z2 = z2;
            out
        } else {
            self.z1 = 0.;
            self.z2 = 0.;
            0.
        }
    }

    pub(super) fn magnitude_at(&self, freq_hz: f64, rate: f64) -> f64 {
        let w = 2.0 * PI * freq_hz / rate;
        let cos1 = w.cos();
        let sin1 = w.sin();
        let cos2 = (2.0 * w).cos();
        let sin2 = (2.0 * w).sin();
        let num_re = self.b0 + self.b1 * cos1 + self.b2 * cos2;
        let num_im = -self.b1 * sin1 - self.b2 * sin2;
        let den_re = 1.0 + self.a1 * cos1 + self.a2 * cos2;
        let den_im = -self.a1 * sin1 - self.a2 * sin2;
        let num = (num_re * num_re + num_im * num_im).sqrt();
        let den = (den_re * den_re + den_im * den_im).sqrt().max(1e-12);
        num / den
    }
}

/// First-order BS2B stereo headphone crossfeed filter (low-pass crosstalk + high-shelf direct).
#[derive(Clone, Default)]
struct Crossfeed {
    active: bool,
    a0_lo: f64,
    b1_lo: f64,
    a0_hi: f64,
    a1_hi: f64,
    b1_hi: f64,
    lo_l: f64,
    lo_r: f64,
    hi_l_in: f64,
    hi_r_in: f64,
    hi_l_out: f64,
    hi_r_out: f64,
}

impl Crossfeed {
    fn configure(&mut self, mode: CrossfeedMode, rate: u32) {
        let Some((fc, feed_db)) = mode.params() else {
            self.active = false;
            return;
        };
        let fs = (rate as f64).max(8000.0);
        // BS2B standard gain matching so overall loudness stays neutral.
        let g_lo = 10_f64.powf(-feed_db / 20.0);
        let g_hi = 1.0 - g_lo / 2.0;
        let x = (-2.0 * PI * fc / fs).exp();
        self.a0_lo = g_lo * (1.0 - x);
        self.b1_lo = x;
        let fc_hi = fc * 1.45;
        let x_hi = (-2.0 * PI * fc_hi / fs).exp();
        self.a0_hi = g_hi;
        self.a1_hi = -g_hi * x_hi * 0.65;
        self.b1_hi = x_hi * 0.65;
        self.active = true;
    }

    fn reset(&mut self) {
        self.lo_l = 0.;
        self.lo_r = 0.;
        self.hi_l_in = 0.;
        self.hi_r_in = 0.;
        self.hi_l_out = 0.;
        self.hi_r_out = 0.;
    }

    fn process_stereo(&mut self, left: f64, right: f64) -> (f64, f64) {
        if !self.active {
            return (left, right);
        }
        let cross_from_r = self.a0_lo * right + self.b1_lo * self.lo_r;
        let cross_from_l = self.a0_lo * left + self.b1_lo * self.lo_l;
        self.lo_r = cross_from_r;
        self.lo_l = cross_from_l;

        let direct_l = self.a0_hi * left + self.a1_hi * self.hi_l_in + self.b1_hi * self.hi_l_out;
        let direct_r = self.a0_hi * right + self.a1_hi * self.hi_r_in + self.b1_hi * self.hi_r_out;
        self.hi_l_in = left;
        self.hi_r_in = right;
        self.hi_l_out = direct_l;
        self.hi_r_out = direct_r;

        (direct_l + cross_from_r, direct_r + cross_from_l)
    }
}

pub struct Processor {
    filters: Vec<Vec<Biquad>>,
    crossfeed: Crossfeed,
    effects: Effects,
    channels: usize,
    rate: u32,
    preamp: f64,
}

impl Processor {
    pub fn new(channels: usize, rate: u32, effects: Effects) -> Self {
        let channels = channels.max(1);
        let mut p = Self {
            filters: vec![Vec::new(); channels],
            crossfeed: Crossfeed::default(),
            effects: Effects::default(),
            channels,
            rate,
            preamp: 1.,
        };
        p.rebuild_all(effects);
        p
    }

    fn rebuild_all(&mut self, effects: Effects) {
        self.effects = effects.sanitized();
        self.preamp = 10_f64.powf(self.effects.preamp_db as f64 / 20.);
        self.crossfeed.configure(self.effects.crossfeed, self.rate);

        let filter_count = match self.effects.mode {
            EqMode::Graphic => 10,
            EqMode::Parametric => self.effects.parametric.len(),
        };
        for channel in &mut self.filters {
            if channel.len() != filter_count {
                channel.resize(filter_count, Biquad::default());
            }
            match self.effects.mode {
                EqMode::Graphic => {
                    for (i, filter) in channel.iter_mut().enumerate() {
                        filter.set_filter(
                            FilterType::Peak,
                            FREQUENCIES[i] as f64,
                            self.effects.bands[i] as f64,
                            1.0,
                            self.rate as f64,
                        );
                    }
                }
                EqMode::Parametric => {
                    for (band, filter) in self.effects.parametric.iter().zip(channel.iter_mut()) {
                        if band.enabled {
                            filter.set_filter(
                                band.filter_type,
                                band.freq_hz as f64,
                                band.gain_db as f64,
                                band.q as f64,
                                self.rate as f64,
                            );
                        } else {
                            filter.set_identity();
                        }
                    }
                }
            }
        }
    }

    pub fn update(&mut self, effects: Effects) {
        let next = effects.sanitized();
        let enabling = !self.effects.enabled && next.enabled;
        let mode_changed = self.effects.mode != next.mode;
        let crossfeed_changed = self.effects.crossfeed != next.crossfeed;
        self.rebuild_all(next);
        if enabling || mode_changed {
            self.reset_filters();
        }
        if crossfeed_changed {
            self.crossfeed.reset();
        }
    }

    /// Clear filter delay lines without disturbing interleaved channel alignment.
    fn reset_filters(&mut self) {
        for channel in &mut self.filters {
            for f in channel {
                f.z1 = 0.;
                f.z2 = 0.;
            }
        }
        self.crossfeed.reset();
    }

    /// Whether the limiter should follow. Unchanged audio is never limited.
    pub fn limits(&self, boosted: bool) -> bool {
        self.effects.soft_limiter && (boosted || !self.effects.is_bit_perfect_bypass())
    }

    /// Process whole interleaved frames in place, leaving them untouched without active effects.
    /// The result can pass full scale, so `limit` belongs after the volume.
    pub fn process(&mut self, samples: &mut [f32]) {
        if self.effects.is_bit_perfect_bypass() {
            return;
        }
        let channels = self.channels;
        let eq_enabled = self.effects.enabled;
        let balance = self.effects.balance as f64;

        for frame in samples.chunks_exact_mut(channels) {
            let mut vals = [0.0f64; 8];
            let ch_count = channels.min(8);
            for (ch, s) in frame.iter().enumerate().take(ch_count) {
                let mut v = if s.is_finite() { *s as f64 } else { 0.0 };
                if eq_enabled {
                    for filter in &mut self.filters[ch] {
                        v = filter.sample(v);
                    }
                }
                vals[ch] = v * self.preamp;
            }
            if ch_count >= 2 && self.crossfeed.active {
                let (l, r) = self.crossfeed.process_stereo(vals[0], vals[1]);
                vals[0] = l;
                vals[1] = r;
            }
            if ch_count >= 2 && balance.abs() > 0.001 {
                for (ch, v) in vals.iter_mut().enumerate().take(ch_count) {
                    let is_left = ch == 0 || (ch_count >= 6 && matches!(ch, 4 | 6));
                    let is_right = ch == 1 || (ch_count >= 6 && matches!(ch, 5 | 7));
                    if is_left && balance > 0. {
                        *v *= 1. - balance;
                    } else if is_right && balance < 0. {
                        *v *= 1. + balance;
                    }
                }
            }
            for (dst, v) in frame.iter_mut().zip(vals) {
                *dst = v as f32;
            }
        }
    }
}

/// Keep samples within full scale, by bending the loudest ones with the limiter or else cutting
/// them off. Returns how many were past it.
pub fn limit(samples: &mut [f32], limiter: bool) -> u64 {
    /// Where the limiter begins, at -0.54 dBFS.
    const KNEE: f32 = 0.94;
    let mut clipped = 0;
    for sample in samples {
        let loud = sample.abs();
        if loud <= KNEE {
            continue;
        }
        if !sample.is_finite() {
            *sample = 0.;
            continue;
        }
        clipped += u64::from(loud > 1.);
        if limiter {
            let over = (loud - KNEE) / (1. - KNEE);
            *sample = (KNEE + (1. - KNEE) * over.tanh()).copysign(*sample);
        } else {
            *sample = sample.clamp(-1., 1.);
        }
    }
    clipped
}
