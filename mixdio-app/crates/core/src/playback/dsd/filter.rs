// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Turns the single bits of DSD into samples.
//!
//! DSD moves its noise above the range of hearing, where it is much louder than the music. A filter
//! too short to remove all of it would let it fold back into the music at the lower sample rate.

use std::f64::consts::{PI, TAU};

/// Everything up to here is kept, and nothing may fold back below it.
const AUDIBLE: f64 = 20_000.;
/// DSD at half its range is as loud as other music is at two thirds of its own.
const GAIN: f64 = 1.5;

pub(super) struct Filter {
    /// What each value of each byte in the window adds to a sample.
    parts: Vec<[f32; 256]>,
}

impl Filter {
    pub fn new(dsd_rate: u32, pcm_rate: u32, lsb_first: bool) -> Self {
        const MIN_BYTES: usize = 2;
        const MAX_BYTES: usize = 1024;
        let (dsd_rate, pcm_rate) = (f64::from(dsd_rate.max(1)), f64::from(pcm_rate.max(1)));
        // The window needs this many bits to fall from what is kept to what is removed.
        let fall = ((pcm_rate - 2. * AUDIBLE) / dsd_rate).max(1e-6);
        // An even number of bytes puts the middle between two of them.
        let raw_bytes = (8. / fall / 8.).ceil();
        let bytes = if raw_bytes.is_finite() {
            (raw_bytes as usize)
                .clamp(MIN_BYTES, MAX_BYTES)
                .next_multiple_of(2)
        } else {
            MAX_BYTES
        };
        let taps = bytes * 8;
        let middle = (taps as f64 - 1.) / 2.;
        let cutoff = (pcm_rate / 2. / dsd_rate).clamp(1e-6, 0.495);
        let mut weights: Vec<f64> = (0..taps)
            .map(|tap| {
                // Never zero, because the middle lies between two taps.
                let away = tap as f64 - middle;
                let turn = TAU * tap as f64 / (taps - 1) as f64;
                // A Blackman-Harris window, which removes about 92 dB.
                let window = 0.35875 - 0.48829 * turn.cos() + 0.14128 * (2. * turn).cos()
                    - 0.01168 * (3. * turn).cos();
                (TAU * cutoff * away).sin() / (PI * away) * window
            })
            .collect();
        let weight_sum = weights.iter().sum::<f64>();
        let scale = if weight_sum.is_finite() && weight_sum.abs() > 1e-12 {
            GAIN / weight_sum
        } else {
            0.
        };
        weights.iter_mut().for_each(|weight| *weight *= scale);
        let parts = weights
            .chunks(8)
            .map(|weights| {
                std::array::from_fn(|byte| {
                    let sum: f64 = weights
                        .iter()
                        .enumerate()
                        .map(|(place, weight)| {
                            let bit = if lsb_first { place } else { 7 - place };
                            if byte >> bit & 1 == 1 {
                                *weight
                            } else {
                                -weight
                            }
                        })
                        .sum();
                    sum as f32
                })
            })
            .collect();
        Self { parts }
    }

    /// How many bytes of one channel a sample is made of.
    pub fn bytes(&self) -> usize {
        self.parts.len()
    }

    /// The sample in the middle of a window of that many bytes.
    pub fn apply(&self, window: &[u8]) -> f32 {
        self.parts
            .iter()
            .zip(window)
            .map(|(part, byte)| f64::from(part[usize::from(*byte)]))
            .sum::<f64>() as f32
    }
}
