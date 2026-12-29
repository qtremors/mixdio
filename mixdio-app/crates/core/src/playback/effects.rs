// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Audiophile 64-bit DSP engine:
//! - 10-band Graphic EQ + arbitrary Parametric EQ (with AutoEQ / Equalizer APO `.txt` import)
//! - BS2B / Meier headphone crossfeed
//! - Preamp, stereo balance, optional soft-knee peak limiter, clipped sample counter
//! - True zero-touch bit-perfect bypass when disabled

mod autoeq;
mod processor;

use processor::Biquad;
use serde::{Deserialize, Serialize};

pub use autoeq::parse_autoeq_txt;
pub use processor::{Processor, limit};

pub const FREQUENCIES: [f32; 10] = [
    31., 62., 125., 250., 500., 1000., 2000., 4000., 8000., 16000.,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqMode {
    #[default]
    Graphic,
    Parametric,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterType {
    #[default]
    Peak,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

impl FilterType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Peak => "Peak",
            Self::LowShelf => "Low shelf",
            Self::HighShelf => "High shelf",
            Self::LowPass => "Low pass",
            Self::HighPass => "High pass",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParametricBand {
    pub enabled: bool,
    pub filter_type: FilterType,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

impl Default for ParametricBand {
    fn default() -> Self {
        Self {
            enabled: true,
            filter_type: FilterType::Peak,
            freq_hz: 1000.,
            gain_db: 0.,
            q: 1.41,
        }
    }
}

impl ParametricBand {
    pub fn sanitized(mut self) -> Self {
        self.freq_hz = finite(self.freq_hz, 1000.).clamp(10., 24_000.);
        self.gain_db = finite(self.gain_db, 0.).clamp(-24., 24.);
        self.q = finite(self.q, 1.41).clamp(0.1, 20.);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrossfeedMode {
    #[default]
    Off,
    Subtle,
    ChuMoy,
    JanMeier,
}

impl CrossfeedMode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Subtle, Self::ChuMoy, Self::JanMeier];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Subtle => "Subtle (700 Hz · 6 dB)",
            Self::ChuMoy => "Chu Moy (700 Hz · 4.5 dB)",
            Self::JanMeier => "Jan Meier (650 Hz · 9.5 dB)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Subtle => "Subtle",
            Self::ChuMoy => "Chu Moy",
            Self::JanMeier => "Jan Meier",
        }
    }

    /// Returns `(cutoff_hz, feed_db)` matching standard BS2B profiles.
    fn params(self) -> Option<(f64, f64)> {
        match self {
            Self::Off => None,
            Self::Subtle => Some((700.0, 6.0)),
            Self::ChuMoy => Some((700.0, 4.5)),
            Self::JanMeier => Some((650.0, 9.5)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub enabled: bool,
    pub mode: EqMode,
    pub bands: [f32; 10],
    pub parametric: Vec<ParametricBand>,
    pub parametric_profile: String,
    pub preamp_db: f32,
    pub balance: f32,
    pub crossfeed: CrossfeedMode,
    pub soft_limiter: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: EqMode::Graphic,
            bands: [0.; 10],
            parametric: default_parametric_bands(),
            parametric_profile: String::new(),
            preamp_db: 0.,
            balance: 0.,
            crossfeed: CrossfeedMode::Off,
            soft_limiter: true,
        }
    }
}

pub fn default_parametric_bands() -> Vec<ParametricBand> {
    vec![
        ParametricBand {
            enabled: true,
            filter_type: FilterType::LowShelf,
            freq_hz: 105.,
            gain_db: 0.,
            q: 0.71,
        },
        ParametricBand {
            enabled: true,
            filter_type: FilterType::Peak,
            freq_hz: 250.,
            gain_db: 0.,
            q: 1.4,
        },
        ParametricBand {
            enabled: true,
            filter_type: FilterType::Peak,
            freq_hz: 1000.,
            gain_db: 0.,
            q: 1.4,
        },
        ParametricBand {
            enabled: true,
            filter_type: FilterType::Peak,
            freq_hz: 3000.,
            gain_db: 0.,
            q: 2.0,
        },
        ParametricBand {
            enabled: true,
            filter_type: FilterType::HighShelf,
            freq_hz: 10_000.,
            gain_db: 0.,
            q: 0.71,
        },
    ]
}

impl Effects {
    pub fn sanitized(mut self) -> Self {
        for gain in &mut self.bands {
            *gain = finite(*gain, 0.).clamp(-12., 12.);
        }
        self.parametric = self
            .parametric
            .into_iter()
            .take(32)
            .map(ParametricBand::sanitized)
            .collect();
        self.preamp_db = finite(self.preamp_db, 0.).clamp(-24., 12.);
        self.balance = finite(self.balance, 0.).clamp(-1., 1.);
        self
    }

    /// True when no DSP alters samples at all (allows zero-touch bit-perfect passthrough).
    pub fn is_bit_perfect_bypass(&self) -> bool {
        let eq_active = self.enabled
            && match self.mode {
                EqMode::Graphic => self.bands.iter().any(|g| g.abs() >= 0.001),
                EqMode::Parametric => self.parametric.iter().any(|b| {
                    b.enabled
                        && (b.gain_db.abs() >= 0.001
                            || matches!(b.filter_type, FilterType::LowPass | FilterType::HighPass))
                }),
            };
        !eq_active
            && self.preamp_db.abs() < 0.001
            && self.balance.abs() < 0.001
            && self.crossfeed == CrossfeedMode::Off
    }

    /// Human-readable active DSP stage labels for the Signal Path inspector.
    pub fn active_stages(&self) -> Vec<String> {
        if self.is_bit_perfect_bypass() {
            return Vec::new();
        }
        let mut stages = Vec::new();
        if self.enabled {
            match self.mode {
                EqMode::Graphic => {
                    let active = self.bands.iter().filter(|g| g.abs() >= 0.001).count();
                    if active > 0 {
                        stages.push(format!("10-band equalizer ({active} in use)"));
                    }
                }
                EqMode::Parametric => {
                    let active = self
                        .parametric
                        .iter()
                        .filter(|b| {
                            b.enabled
                                && (b.gain_db.abs() >= 0.001
                                    || matches!(
                                        b.filter_type,
                                        FilterType::LowPass | FilterType::HighPass
                                    ))
                        })
                        .count();
                    if active > 0 {
                        let name = if self.parametric_profile.is_empty() {
                            format!("Parametric equalizer ({active} filters)")
                        } else {
                            format!("{} ({active} filters)", self.parametric_profile)
                        };
                        stages.push(name);
                    }
                }
            }
        }
        if self.preamp_db.abs() >= 0.001 {
            stages.push(format!("Preamp {:+.1} dB", self.preamp_db));
        }
        if self.balance.abs() >= 0.001 {
            let pct = (self.balance.abs() * 100.).round().max(1.) as i32;
            let side = if self.balance < 0. { "L" } else { "R" };
            stages.push(format!("Balance {pct}% {side}"));
        }
        if self.crossfeed != CrossfeedMode::Off {
            stages.push(format!("Crossfeed ({})", self.crossfeed.short_label()));
        }
        if !stages.is_empty() && self.soft_limiter {
            stages.push("Soft limiter".into());
        }
        stages
    }

    /// The filters of the equalizer, with nothing for a band that is switched off.
    fn filters(&self) -> impl Iterator<Item = Option<Filter>> {
        let graphic = (self.mode == EqMode::Graphic).then(|| {
            let bands = FREQUENCIES.iter().zip(&self.bands);
            bands.map(|(&frequency, &gain)| {
                Some(Filter {
                    kind: FilterType::Peak,
                    frequency: frequency.into(),
                    gain_db: gain.into(),
                    q: 1.,
                })
            })
        });
        let parametric = (self.mode == EqMode::Parametric).then(|| {
            self.parametric.iter().map(|band| {
                band.enabled.then(|| Filter {
                    kind: band.filter_type,
                    frequency: band.freq_hz.into(),
                    gain_db: band.gain_db.into(),
                    q: band.q.into(),
                })
            })
        });
        graphic
            .into_iter()
            .flatten()
            .chain(parametric.into_iter().flatten())
    }

    /// How much the equalizer changes each of these frequencies, in dB, for audio at 48 kHz.
    pub fn response(&self, frequencies: &[f64]) -> Vec<f64> {
        const RATE: f64 = 48_000.;
        let filters: Vec<_> = self
            .filters()
            .filter(|_| self.enabled)
            .map(|filter| {
                let mut biquad = Biquad::default();
                biquad.set(filter, RATE);
                biquad
            })
            .collect();
        frequencies
            .iter()
            .map(|&frequency| {
                let gain: f64 = filters
                    .iter()
                    .map(|filter| filter.magnitude_at(frequency, RATE))
                    .product();
                20. * gain.max(1e-6).log10()
            })
            .collect()
    }
}

/// What one filter of the equalizer does.
#[derive(Clone, Copy)]
struct Filter {
    kind: FilterType,
    frequency: f64,
    gain_db: f64,
    q: f64,
}

fn finite(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_is_bit_exact_and_balance_works() {
        let mut p = Processor::new(2, 48_000, Effects::default());
        assert!(Effects::default().is_bit_perfect_bypass());
        let mut buf = [0.25f32, -0.375];
        p.process(&mut buf);
        assert_eq!(buf, [0.25, -0.375]);

        p.update(Effects {
            balance: 1.0,
            ..Effects::default()
        });
        let mut bal = [0.25f32, 0.25];
        p.process(&mut bal);
        assert_eq!(bal[0], 0.0);
        assert!((bal[1] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn parses_autoeq_equalizer_apo_preset() {
        let text = r#"
# Sennheiser HD 650 Harman Over-Ear 2018
Preamp: -6.2 dB
Filter 1: ON LSC Fc 105 Hz Gain 5.8 dB Q 0.70
Filter 2: ON PK Fc 240 Hz Gain -1.5 dB Q 1.20
Filter 3: OFF PK Fc 1000 Hz Gain 3.0 dB Q 2.00
Filter 4: ON HSC Fc 10000 Hz Gain 2.1 dB Q 0.71
"#;
        let (preamp, bands) = parse_autoeq_txt(text).unwrap();
        assert!((preamp - (-6.2)).abs() < 1e-4);
        assert_eq!(bands.len(), 4);
        assert_eq!(bands[0].filter_type, FilterType::LowShelf);
        assert!(bands[0].enabled);
        assert!(!bands[2].enabled);
        assert_eq!(bands[3].filter_type, FilterType::HighShelf);
    }

    #[test]
    fn parametric_peak_filter_attenuates_target_frequency() {
        let mut fx = Effects {
            enabled: true,
            mode: EqMode::Parametric,
            parametric: vec![ParametricBand {
                enabled: true,
                filter_type: FilterType::Peak,
                freq_hz: 1000.,
                gain_db: -12.,
                q: 1.4,
            }],
            ..Effects::default()
        };
        let mut p = Processor::new(1, 48_000, fx.clone());
        let mut buf: Vec<f32> = (0..48_000)
            .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 1000. / 48_000.).sin() * 0.2)
            .collect();
        let in_energy: f32 = buf[24_000..].iter().map(|s| s * s).sum();
        p.process(&mut buf);
        let out_energy: f32 = buf[24_000..].iter().map(|s| s * s).sum();
        assert!(out_energy < in_energy * 0.12);
        let response = fx.response(&[20., 1000.]);
        assert!(response[0].abs() < 0.1 && (response[1] + 12.).abs() < 0.1);
        fx.crossfeed = CrossfeedMode::JanMeier;
        assert!(!fx.is_bit_perfect_bypass());
    }

    #[test]
    fn bs2b_crossfeed_keeps_mono_flat_and_crossfeeds_low_stereo() {
        const RATE: u32 = 48_000;
        for (mode, expected_feed_db) in [
            (CrossfeedMode::Subtle, 6.0),
            (CrossfeedMode::ChuMoy, 4.5),
            (CrossfeedMode::JanMeier, 9.5),
        ] {
            let fx = Effects {
                crossfeed: mode,
                ..Effects::default()
            };
            // 1. Mono DC and multi-frequency sine response must stay flat (~0 dB).
            let mut p = Processor::new(2, RATE, fx.clone());
            let mut dc = [0.5f32, 0.5].repeat(4000);
            p.process(&mut dc);
            let last_l = dc[dc.len() - 2];
            let last_r = dc[dc.len() - 1];
            assert!((last_l - 0.5).abs() < 1e-4, "{mode:?} DC left {last_l}");
            assert!((last_r - 0.5).abs() < 1e-4, "{mode:?} DC right {last_r}");

            for freq in [100.0f64, 1000.0, 10_000.0] {
                p.reset();
                let frames = 4800;
                let mut mono: Vec<f32> = (0..frames)
                    .flat_map(|i| {
                        let s = (2.0 * std::f64::consts::PI * freq * i as f64 / RATE as f64).sin()
                            as f32
                            * 0.5;
                        [s, s]
                    })
                    .collect();
                let in_rms = (mono[frames..]
                    .iter()
                    .step_by(2)
                    .map(|s| (*s as f64).powi(2))
                    .sum::<f64>()
                    / (frames as f64 / 2.0))
                    .sqrt();
                p.process(&mut mono);
                let out_rms = (mono[frames..]
                    .iter()
                    .step_by(2)
                    .map(|s| (*s as f64).powi(2))
                    .sum::<f64>()
                    / (frames as f64 / 2.0))
                    .sqrt();
                let db = 20.0 * (out_rms / in_rms).log10();
                assert!(db.abs() < 0.2, "{mode:?} mono {freq} Hz gain {db:.3} dB");
            }

            // 2. Stereo (1, 0) at DC: left stays louder than right by expected_feed_db.
            p.reset();
            let mut stereo_dc = [1.0f32, 0.0].repeat(4000);
            p.process(&mut stereo_dc);
            let l = stereo_dc[stereo_dc.len() - 2] as f64;
            let r = stereo_dc[stereo_dc.len() - 1] as f64;
            assert!(l > r && r > 0.1, "{mode:?} stereo DC l={l}, r={r}");
            assert!(((l + r) - 1.0).abs() < 1e-4, "{mode:?} sum {}", l + r);
            let sep_db = 20.0 * (l / r).log10();
            assert!(
                (sep_db - expected_feed_db).abs() < 0.05,
                "{mode:?} DC sep {sep_db:.3} dB vs {expected_feed_db}"
            );

            // 3. Stereo (sin(10kHz), 0): treble stays crisp in left with minimal bleed to right.
            p.reset();
            let frames = 4800;
            let mut stereo_hf: Vec<f32> = (0..frames)
                .flat_map(|i| {
                    let s = (2.0 * std::f64::consts::PI * 10_000.0 * i as f64 / RATE as f64).sin()
                        as f32
                        * 0.5;
                    [s, 0.0]
                })
                .collect();
            let in_rms = (stereo_hf[frames..]
                .iter()
                .step_by(2)
                .map(|s| (*s as f64).powi(2))
                .sum::<f64>()
                / (frames as f64 / 2.0))
                .sqrt();
            p.process(&mut stereo_hf);
            let l_rms = (stereo_hf[frames..]
                .iter()
                .step_by(2)
                .map(|s| (*s as f64).powi(2))
                .sum::<f64>()
                / (frames as f64 / 2.0))
                .sqrt();
            let r_rms = (stereo_hf[frames + 1..]
                .iter()
                .step_by(2)
                .map(|s| (*s as f64).powi(2))
                .sum::<f64>()
                / (frames as f64 / 2.0))
                .sqrt();
            assert!(
                l_rms / in_rms > 0.95,
                "{mode:?} 10kHz L ratio {}",
                l_rms / in_rms
            );
            assert!(
                r_rms / in_rms < 0.06,
                "{mode:?} 10kHz R bleed {}",
                r_rms / in_rms
            );
        }
    }

    #[test]
    fn active_stages_never_contradicts_bit_perfect_bypass() {
        // Default parametric bands are all enabled at 0 dB (flat) -> bit-perfect bypass.
        let flat_peq = Effects {
            enabled: true,
            mode: EqMode::Parametric,
            ..Effects::default()
        };
        assert!(flat_peq.is_bit_perfect_bypass());
        assert!(flat_peq.active_stages().is_empty());

        // Enabling a non-zero band turns off bypass and reports stages.
        let mut active_peq = flat_peq.clone();
        active_peq.parametric[0].gain_db = 3.0;
        assert!(!active_peq.is_bit_perfect_bypass());
        assert!(!active_peq.active_stages().is_empty());

        // Small non-zero preamp below 0.05 dB still matches bypass state.
        let small_preamp = Effects {
            preamp_db: 0.02,
            ..Effects::default()
        };
        assert!(!small_preamp.is_bit_perfect_bypass());
        assert!(!small_preamp.active_stages().is_empty());
    }
}
