// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Parametric presets as text, in the format of AutoEq and Equalizer APO.

use super::{FilterType, ParametricBand};

/// Parse an AutoEQ / Equalizer APO `.txt` preset file (`Preamp:` and `Filter N:` lines).
pub fn parse_autoeq_txt(content: &str) -> Result<(f32, Vec<ParametricBand>), String> {
    let mut preamp_db = 0.0f32;
    let mut bands = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("Preamp:")
            .or_else(|| line.strip_prefix("preamp:"))
        {
            if let Some(val) = rest
                .split_whitespace()
                .next()
                .and_then(|t| {
                    t.trim_end_matches("dB")
                        .trim_end_matches("db")
                        .parse::<f32>()
                        .ok()
                })
                .filter(|v| v.is_finite())
            {
                preamp_db = val.clamp(-24., 12.);
            }
            continue;
        }
        if line.to_ascii_lowercase().starts_with("filter")
            && let Some((_, spec)) = line.split_once(':')
        {
            let tokens: Vec<&str> = spec.split_whitespace().collect();
            if tokens.len() < 4 {
                continue;
            }
            let enabled = tokens[0].eq_ignore_ascii_case("ON");
            let filter_type = match tokens[1].to_ascii_uppercase().as_str() {
                "PK" | "PEQ" | "PEAKING" => FilterType::Peak,
                "LSC" | "LS" | "LOWSHELF" => FilterType::LowShelf,
                "HSC" | "HS" | "HIGHSHELF" => FilterType::HighShelf,
                "LP" | "LPQ" | "LOWPASS" => FilterType::LowPass,
                "HP" | "HPQ" | "HIGHPASS" => FilterType::HighPass,
                _ => continue,
            };
            let mut freq_hz = None;
            let mut gain_db = 0.0f32;
            let mut q = 1.41f32;
            let mut i = 2;
            while i + 1 < tokens.len() {
                match tokens[i].to_ascii_uppercase().as_str() {
                    "FC" => {
                        freq_hz = tokens[i + 1].parse::<f32>().ok();
                        i += 2;
                    }
                    "GAIN" => {
                        if let Ok(g) = tokens[i + 1].parse::<f32>() {
                            gain_db = g;
                        }
                        i += 2;
                    }
                    "Q" => {
                        if let Ok(qv) = tokens[i + 1].parse::<f32>() {
                            q = qv;
                        }
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            if let Some(fc) = freq_hz {
                bands.push(
                    ParametricBand {
                        enabled,
                        filter_type,
                        freq_hz: fc,
                        gain_db,
                        q,
                    }
                    .sanitized(),
                );
            }
        }
    }
    if bands.is_empty() {
        return Err("No valid Equalizer APO / AutoEQ filter lines found.".into());
    }
    Ok((preamp_db, bands))
}
