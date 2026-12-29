// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

#[cfg(any(windows, target_os = "linux"))]
mod crossfade;
pub mod decoder;
pub mod dsd;
pub mod effects;
#[cfg(windows)]
mod exclusive;
pub mod holding;
pub mod output;
pub mod replaygain;
pub mod resampler;
#[cfg(any(windows, target_os = "linux"))]
mod ring;
#[cfg(any(windows, target_os = "linux"))]
mod watch;
#[cfg(any(windows, target_os = "linux"))]
mod worker;

use crate::signal::{self, Signal};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

/// What to play, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub song_id: i64,
    pub path: PathBuf,
    pub gain: f32,
    pub replay_gain_db: Option<f32>,
    pub segment_start: Duration,
    pub segment_end: Option<Duration>,
    /// How long the track before fades into this one. Zero joins them without a gap.
    pub crossfade: Duration,
    pub token: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignalPath {
    pub source_codec: String,
    pub source_sample_rate: u32,
    pub source_bit_depth: Option<u8>,
    pub source_channels: u16,
    pub source_bitrate_kbps: Option<u32>,
    pub is_dsd: bool,
    pub dsd_rate: Option<u32>,
    pub replay_gain_db: Option<f32>,
    pub dsp_stages: Vec<String>,
    pub resampler: Option<String>,
    pub output_device: String,
    pub output_mode: String,
    pub output_sample_rate: u32,
    pub output_channels: u16,
    pub output_bit_depth: u8,
    pub bit_perfect: bool,
    pub exclusive: bool,
    pub clipped_samples: u64,
}

impl SignalPath {
    /// Compact badge text for the bottom dock (e.g. `FLAC 24/96`, `DSD64`, `OPUS 48k`).
    pub fn short_badge(&self) -> String {
        if self.source_codec.is_empty() {
            return String::new();
        }
        if self.is_dsd {
            return format!(
                "{} · {}k",
                self.source_codec,
                self.output_sample_rate / 1000
            );
        }
        let rate_str = if self.source_sample_rate.is_multiple_of(1000) {
            format!("{}k", self.source_sample_rate / 1000)
        } else {
            format!("{:.1}k", self.source_sample_rate as f64 / 1000.0)
        };
        if let Some(bits) = self.source_bit_depth {
            format!("{} {bits}/{rate_str}", self.source_codec)
        } else {
            format!("{} {rate_str}", self.source_codec)
        }
    }

    pub fn is_hires(&self) -> bool {
        self.is_dsd
            || self.source_sample_rate > 48_000
            || self.source_bit_depth.is_some_and(|b| b >= 24)
    }
}

#[derive(Debug)]
pub enum AudioCommand {
    Load {
        generation: u64,
        track: Track,
        start: Duration,
    },
    PrepareNext {
        generation: u64,
        track: Option<Track>,
    },
    Effects(effects::Effects),
    OutputConfig {
        device: Option<String>,
        #[cfg(any(windows, target_os = "linux"))]
        mode: output::OutputMode,
        resampler: resampler::ResamplerQuality,
    },
    Speed(f32),
    /// Another loudness for the track being heard.
    TrackGain {
        song_id: i64,
        gain: f32,
        replay_gain_db: Option<f32>,
    },
    Pause,
    Resume,
    Seek(Duration),
    Volume(f32),
    Stop,
    /// Close a file until `returned` hangs up, because it is being replaced. `closed` is told
    /// whether it was open at all.
    PutDown {
        path: PathBuf,
        closed: Sender<bool>,
        returned: Receiver<()>,
    },
    Fade(f32),
}

#[derive(Debug)]
pub enum AudioEvent {
    Advanced {
        generation: u64,
        track: Track,
        duration: Option<Duration>,
    },
    Loaded {
        song_id: i64,
        generation: u64,
        duration: Option<Duration>,
    },
    SignalPath(SignalPath),
    Position {
        generation: u64,
        position: Duration,
        paused: bool,
    },
    Finished {
        generation: u64,
    },
    /// The track of the last `Load` is missing or damaged. Others may still play.
    Unplayable {
        generation: u64,
        reason: String,
    },
    Error {
        generation: u64,
        message: String,
        fatal: bool,
    },
}

pub struct AudioHandle {
    pub commands: Sender<AudioCommand>,
    pub events: Receiver<AudioEvent>,
}

impl AudioHandle {
    /// For those who change files that may be playing.
    pub fn holder(&self) -> holding::Holder {
        holding::Holder::new(self.commands.clone())
    }
}

/// Start the audio thread. It raises `signal` for everything but the position, which moves all the
/// time.
pub fn spawn(signal: &Signal) -> AudioHandle {
    let (commands, rx) = mpsc::channel();
    let (tx, events) = signal.channel();
    std::thread::Builder::new()
        .name("mixdio-audio".into())
        .spawn(move || worker(rx, tx))
        .expect("Could not start audio worker");
    AudioHandle { commands, events }
}

#[cfg(any(windows, target_os = "linux"))]
fn worker(rx: Receiver<AudioCommand>, tx: signal::Sender<AudioEvent>) {
    worker::run(rx, tx);
}

#[cfg(not(any(windows, target_os = "linux")))]
fn worker(rx: Receiver<AudioCommand>, tx: signal::Sender<AudioEvent>) {
    while let Ok(command) = rx.recv() {
        if let AudioCommand::PutDown { closed, .. } = &command {
            let _ = closed.send(false);
        }
        if let AudioCommand::Load { generation, .. } = command {
            let _ = tx.send(AudioEvent::Error {
                generation,
                message: "Audio output requires Windows or Linux".into(),
                fatal: true,
            });
        }
    }
}

/// Track ReplayGain with peak limiting; invalid/missing tags leave the gain unchanged.
pub fn track_gain(details: &crate::model::TrackDetails, enabled: bool) -> f32 {
    replay_gain(details, enabled, false)
}

fn parse_gain_db(value: &str) -> Option<f32> {
    let token = value.split_whitespace().next()?;
    let bytes = token.as_bytes();
    let trimmed = if bytes.len() >= 2 && bytes[bytes.len() - 2..].eq_ignore_ascii_case(b"db") {
        &token[..bytes.len() - 2]
    } else {
        token
    };
    trimmed.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn parse_peak(value: &str) -> Option<f32> {
    value
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.)
}

pub fn replay_gain_info(
    details: &crate::model::TrackDetails,
    enabled: bool,
    album: bool,
) -> (f32, Option<f32>) {
    if !enabled {
        return (1., None);
    }
    let album_db = album
        .then(|| {
            details
                .tags
                .get("ReplayGain album")
                .and_then(|s| parse_gain_db(s))
        })
        .flatten();
    let (db, used_album) = match album_db {
        Some(db) => (db, true),
        None => match details
            .tags
            .get("ReplayGain track")
            .and_then(|s| parse_gain_db(s))
        {
            Some(db) => (db, false),
            None => return (1., None),
        },
    };
    let mut gain = 10_f32.powf(db.clamp(-60., 12.) / 20.).min(4.);
    let peak = used_album
        .then(|| {
            details
                .tags
                .get("ReplayGain album peak")
                .and_then(|s| parse_peak(s))
        })
        .flatten()
        .or_else(|| {
            details
                .tags
                .get("ReplayGain peak")
                .and_then(|s| parse_peak(s))
        });
    if let Some(peak) = peak {
        gain = gain.min(1. / peak);
    }
    let effective_db = 20. * gain.max(1e-6).log10();
    (gain, Some(effective_db))
}

pub fn replay_gain(details: &crate::model::TrackDetails, enabled: bool, album: bool) -> f32 {
    replay_gain_info(details, enabled, album).0
}
