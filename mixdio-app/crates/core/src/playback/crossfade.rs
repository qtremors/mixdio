// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The end of one track under the beginning of the next.

use std::f32::consts::FRAC_PI_2;

/// Frames of a fade that were mixed, out of all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Crossfade {
    done: u64,
    all: u64,
}

impl Crossfade {
    pub fn new(frames: u64) -> Self {
        Self {
            done: 0,
            all: frames.max(1),
        }
    }

    pub fn is_over(self) -> bool {
        self.done >= self.all
    }

    /// Mix the leaving track into samples of the entering one. Where the leaving track has nothing
    /// left, it is silent. Both together stay about as loud as one, because loudness follows the
    /// squares of the two factors.
    pub fn mix(&mut self, entering: &mut [f32], leaving: &[f32], channels: usize) {
        let mut leaving = leaving.chunks_exact(channels);
        for frame in entering.chunks_exact_mut(channels) {
            if self.is_over() {
                return;
            }
            let angle = self.done as f32 / self.all as f32 * FRAC_PI_2;
            let (rise, fall) = angle.sin_cos();
            self.done += 1;
            match leaving.next() {
                Some(old) => {
                    for (sample, old) in frame.iter_mut().zip(old) {
                        *sample = *sample * rise + old * fall;
                    }
                }
                None => frame.iter_mut().for_each(|sample| *sample *= rise),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_track_takes_over_from_the_other_without_a_dip() {
        let mut fade = Crossfade::new(100);
        // Two different sounds, so their energies add up.
        let mut mixed = Vec::new();
        for _ in 0..3 {
            let mut entering = [1., 0.].repeat(50);
            fade.mix(&mut entering, &[0., 1.].repeat(50), 2);
            mixed.extend(entering);
        }
        assert!(fade.is_over());
        assert_eq!(mixed[..2], [0., 1.]);
        for [left, right] in mixed.as_chunks::<2>().0 {
            let energy = left * left + right * right;
            assert!((energy - 1.).abs() < 1e-5);
        }
        assert!((mixed[100] - 0.707).abs() < 0.01);
        // After the fade, the entering track stays exactly as it is.
        assert_eq!(mixed[200..202], [1., 0.]);
    }

    #[test]
    fn a_track_that_ends_early_is_silent_for_the_rest() {
        let mut fade = Crossfade::new(4);
        let mut entering = [1.; 4];
        fade.mix(&mut entering, &[1.; 2], 1);
        assert_eq!(entering[0], 1.);
        assert!(entering[1] > 1.);
        assert!(entering[2] < 1. && entering[3] < 1.);
        assert!(fade.is_over());
    }
}
