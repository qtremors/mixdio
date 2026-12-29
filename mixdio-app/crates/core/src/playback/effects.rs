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
        let mut stages = Vec::new();
        if self.enabled {
            match self.mode {
                EqMode::Graphic => {
                    let active = self.bands.iter().filter(|g| g.abs() >= 0.05).count();
                    if active > 0 {
                        stages.push(format!("10-Band Graphic EQ ({active} active, 64-bit)"));
                    }
                }
                EqMode::Parametric => {
                    let active = self.parametric.iter().filter(|b| b.enabled).count();
                    if active > 0 {
                        let name = if self.parametric_profile.is_empty() {
                            format!("Parametric EQ ({active} filters, 64-bit)")
                        } else {
                            format!(
                                "PEQ: {} ({active} filters, 64-bit)",
                                self.parametric_profile
                            )
                        };
                        stages.push(name);
                    }
                }
            }
        }
        if self.preamp_db.abs() >= 0.05 {
            stages.push(format!("Preamp {:+.1} dB", self.preamp_db));
        }
        if self.balance.abs() >= 0.01 {
            let pct = (self.balance.abs() * 100.).round() as i32;
            let side = if self.balance < 0. { "L" } else { "R" };
            stages.push(format!("Balance {pct}% {side}"));
        }
        if self.crossfeed != CrossfeedMode::Off {
            stages.push(format!("Crossfeed ({})", self.crossfeed.short_label()));
        }
        if !stages.is_empty() && self.soft_limiter {
            stages.push("Soft-Knee Limiter".into());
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
}
