// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What the interface is told about the track being heard.

use super::{
    super::{AudioEvent, SignalPath, output::AudioOutput},
    Player,
    source::{Source, is_changed},
};
use std::time::{Duration, Instant};

impl Player {
    pub(super) fn report_position(&mut self) {
        let Some(heard) = &self.heard else {
            return;
        };
        self.reported_position = Instant::now();
        let position = Duration::try_from_secs_f64(heard.seconds).unwrap_or_default();
        let _ = self.events.send_quietly(AudioEvent::Position {
            generation: self.generation,
            position: heard.duration.map_or(position, |all| position.min(all)),
            paused: !self.is_playing(),
        });
    }

    /// Describe how the track being heard reaches the device, if that changed.
    pub(super) fn report_path(&mut self) {
        // The next track is described as soon as it is heard.
        let (Some(source), Some(out), None) = (&self.source, &self.output, &self.handover) else {
            return;
        };
        let path = self.signal_path(source, out);
        if path != self.reported_path {
            self.reported_path = path.clone();
            self.send(AudioEvent::SignalPath(path));
        }
    }

    fn signal_path(&self, source: &Source, out: &AudioOutput) -> SignalPath {
        let info = source.decoder.info();
        let resampled = source.resampler.is_some();
        let resampler = resampled.then(|| {
            let from = f64::from(info.sample_rate) / 1000.;
            let to = f64::from(out.info.sample_rate) / 1000.;
            let label = self.quality.short_label();
            if is_changed(self.speed) {
                format!("{label} ({from:.1} → {to:.1} kHz · {:.2}×)", self.speed)
            } else {
                format!("{label} ({from:.1} → {to:.1} kHz)")
            }
        });
        let mut dsp_stages = self.effects.active_stages();
        if info.is_dsd {
            let rate = f64::from(info.sample_rate) / 1000.;
            dsp_stages.insert(0, format!("64-bit FIR DSD→PCM ({rate:.1} kHz)"));
        }
        let bit_perfect = !info.is_dsd
            && self.leaving.is_none()
            && !resampled
            && info.channels == out.info.channels
            && (source.track.gain - 1.).abs() < 1e-4
            && self.gain() == 1.
            && self.effects.is_bit_perfect_bypass()
            && out.info.exclusive_active;
        SignalPath {
            source_codec: info.codec.clone(),
            source_sample_rate: info.sample_rate,
            source_bit_depth: info.bit_depth,
            source_channels: info.channels,
            source_bitrate_kbps: info.bitrate_kbps,
            is_dsd: info.is_dsd,
            dsd_rate: info.dsd_rate,
            replay_gain_db: source.track.replay_gain_db,
            dsp_stages,
            resampler,
            output_device: out.info.device_name.clone(),
            output_mode: out.info.mode_label.clone(),
            output_sample_rate: out.info.sample_rate,
            output_channels: out.info.channels,
            output_bit_depth: out.info.bit_depth,
            bit_perfect,
            exclusive: out.info.exclusive_active,
            clipped_samples: out.ring.clipped_samples(),
        }
    }
}
