// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Universal pure-Rust audio decoder covering:
//! - Symphonia 0.6 (`FLAC`, `ALAC`, `WAV`, `AIFF`, `CAF`, `MP1/MP2/MP3`, `AAC/M4A/MP4`,
//!   `Ogg Vorbis`, `Matroska/WebM`, `PCM`, `ADPCM`)
//! - Pure-Rust AAC in all its kinds (`rusty_aac`: HE-AAC, surround, Main, LTP, low delay)
//! - Pure-Rust Opus (`symphonia-opus`: `.opus`, `.ogg`, `.mka`, `.webm`)
//! - Pure-Rust WavPack (`symphonia-codec-wavpack`: `.wv`)
//! - Pure-Rust Monkey's Audio (`ape-decoder`: `.ape`)
//! - True Audio (`.tta`), and plain sound in AU, Wave64, and RF64 files
//! - Pure-Rust DSD (`dsd`: `.dsf`, `.dff` via 64-bit Blackman-Harris FIR decimation)
//! - Sample-accurate CUE sheet segment bounds (`start` / `end`)

mod aac;
mod ape;
mod pcm;
mod span;
mod symphonia;
mod tta;

use super::dsd::{DsdDecoder, DsdInfo, probe_dsd};
use aac::AacDecoder;
use anyhow::{Context, Result, anyhow, bail};
use ape::ApeStream;
use ape_decoder::ApeDecoder;
use pcm::PcmStream;
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use symphonia::SymphoniaStream;
use symphonia_codec_wavpack::{WavPackDecoder, WavPackReader};
use symphonia_core::{
    codecs::{
        audio::{AudioDecoder, AudioDecoderOptions},
        registry::CodecRegistry,
    },
    common::Tier,
    errors::Error as SymphoniaError,
    formats::{
        FormatOptions, FormatReader, SeekMode, SeekTo, TrackType, probe::Hint, probe::Probe,
    },
    io::MediaSourceStream,
    meta::MetadataOptions,
};
use symphonia_opus::OpusDecoder;
use tta::TtaStream;

/// Normalized audio stream metadata returned by probing or opening a track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioStreamInfo {
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub duration_secs: Option<f64>,
    pub is_dsd: bool,
    pub dsd_rate: Option<u32>,
}

fn global_probe() -> &'static Probe {
    static PROBE: OnceLock<Probe> = OnceLock::new();
    PROBE.get_or_init(|| {
        let mut probe = Probe::default();
        ::symphonia::default::register_enabled_formats(&mut probe);
        probe.register_format::<WavPackReader<'_>>();
        probe
    })
}

fn global_codecs() -> &'static CodecRegistry {
    static CODECS: OnceLock<CodecRegistry> = OnceLock::new();
    CODECS.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        ::symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder_at_tier::<AacDecoder>(Tier::Preferred);
        registry.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
        registry.register_audio_decoder::<WavPackDecoder>();
        registry
    })
}

fn codec_display_name(ext: &str, symphonia_short: &str) -> String {
    let lower = symphonia_short.to_ascii_lowercase();
    if lower.contains("flac") {
        "FLAC".into()
    } else if lower.contains("alac") {
        "ALAC".into()
    } else if lower.contains("opus") {
        "OPUS".into()
    } else if lower.contains("vorbis") {
        "OGG".into()
    } else if lower.contains("wavpack") || ext == "wv" {
        "WV".into()
    } else if lower.contains("aac") {
        "AAC".into()
    } else if lower.contains("mp3") {
        "MP3".into()
    } else if lower.contains("mp2") {
        "MP2".into()
    } else if lower.contains("mp1") {
        "MP1".into()
    } else if lower.contains("pcm") || lower.contains("adpcm") {
        match ext {
            "aif" | "aiff" | "aifc" => "AIFF".into(),
            "caf" => "CAF".into(),
            _ => "WAV".into(),
        }
    } else if !ext.is_empty() {
        ext.to_ascii_uppercase()
    } else {
        symphonia_short.to_ascii_uppercase()
    }
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

pub(super) const MIN_SAMPLE_RATE: u32 = 4_000;
pub(super) const MAX_SAMPLE_RATE: u32 = 1_536_000;
pub(super) const MAX_CHANNELS: u16 = 16;

pub(super) fn validate_stream_params(sample_rate: u32, channels: u16) -> Result<()> {
    if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&sample_rate) {
        bail!("Unsupported sample rate {sample_rate} Hz");
    }
    if channels == 0 || channels > MAX_CHANNELS {
        bail!("Unsupported channel count {channels}");
    }
    Ok(())
}

/// Longer tags than this only come from damage.
const MAX_TAG: u64 = 16 << 20;

/// Who can read a file. Its first bytes tell, because names are sometimes wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Dsd,
    Ape,
    Tta,
    Pcm(pcm::Container),
    Symphonia,
}

impl Kind {
    fn of(path: &Path) -> Result<Self> {
        let open = || format!("Cannot open {}", path.display());
        let mut file = File::open(path).with_context(open)?;
        let mut start = Vec::new();
        file.by_ref().take(16).read_to_end(&mut start)?;
        if start.starts_with(b"ID3") {
            // Some programs put a tag before the sound of any file.
            let after = tta::after_tag(&mut file)?;
            file.seek(SeekFrom::Start(after))?;
            start.clear();
            file.take(16).read_to_end(&mut start)?;
        }
        Ok(
            if start.starts_with(b"DSD ") || start.starts_with(b"FRM8") {
                Self::Dsd
            } else if start.starts_with(b"MAC ") {
                Self::Ape
            } else if start.starts_with(b"TTA1") {
                Self::Tta
            } else {
                pcm::Container::of(&start).map_or(Self::Symphonia, Self::Pcm)
            },
        )
    }
}

pub fn is_dsd(path: &Path) -> bool {
    matches!(Kind::of(path), Ok(Kind::Dsd))
}

/// The bytes of the tags in files whose tags no library looks for, as if they were in an MP3.
pub fn stray_tags(path: &Path) -> Option<Vec<u8>> {
    let read = || -> Result<Option<Vec<u8>>> {
        let mut file = File::open(path)?;
        match Kind::of(path)? {
            Kind::Pcm(container) => pcm::tag(&mut BufReader::new(file), container),
            Kind::Tta => {
                let mut tags = Vec::new();
                let start = tta::after_tag(&mut file)?;
                if start <= MAX_TAG {
                    file.rewind()?;
                    file.by_ref().take(start).read_to_end(&mut tags)?;
                }
                let end = TtaStream::open(path)?.0.end();
                let size = file.seek(SeekFrom::End(0))?;
                if (1..=MAX_TAG).contains(&size.saturating_sub(end)) {
                    file.seek(SeekFrom::Start(end))?;
                    file.read_to_end(&mut tags)?;
                }
                Ok(Some(tags).filter(|tags| !tags.is_empty()))
            }
            _ => Ok(None),
        }
    };
    read().ok().flatten()
}

/// Probe technical audio properties of any supported file without decoding the entire file.
pub fn probe_audio_info(path: &Path) -> Result<AudioStreamInfo> {
    safely(|| probe_audio_info_of(path))
}

fn probe_audio_info_of(path: &Path) -> Result<AudioStreamInfo> {
    let info = match Kind::of(path)? {
        Kind::Dsd => dsd_info(&probe_dsd(path)?),
        Kind::Ape => ApeStream::open(path)?.1,
        Kind::Tta => TtaStream::open(path)?.1,
        Kind::Pcm(container) => PcmStream::open(path, container)?.1,
        Kind::Symphonia => symphonia::probe(path)?,
    };
    Ok(info)
}

fn dsd_info(info: &DsdInfo) -> AudioStreamInfo {
    AudioStreamInfo {
        codec: info.dsd_label(),
        sample_rate: info.pcm_rate,
        channels: info.channels,
        bit_depth: Some(1),
        bitrate_kbps: (info.duration_secs > 0.)
            .then(|| ((u64::from(info.dsd_rate) * u64::from(info.channels)) / 1000) as u32),
        duration_secs: Some(info.duration_secs),
        is_dsd: true,
        dsd_rate: Some(info.dsd_rate),
    }
}

enum Backend {
    Symphonia(Box<SymphoniaStream>),
    Ape(Box<ApeStream>),
    Tta(Box<TtaStream>),
    Pcm(Box<PcmStream>),
    Dsd(Box<DsdDecoder>),
}

impl Backend {
    fn seek(&mut self, to: Duration) -> Result<()> {
        match self {
            Self::Symphonia(stream) => stream.seek(to),
            Self::Ape(stream) => stream.seek(to),
            Self::Tta(stream) => stream.seek(to),
            Self::Pcm(stream) => stream.seek(to),
            Self::Dsd(stream) => stream.seek(to),
        }
    }

    fn take(&mut self, limit: usize) -> &[f32] {
        match self {
            Self::Symphonia(stream) => stream.take(limit),
            Self::Ape(stream) => stream.take(limit),
            Self::Tta(stream) => stream.take(limit),
            Self::Pcm(stream) => stream.take(limit),
            Self::Dsd(stream) => stream.take(limit),
        }
    }
}

/// Damaged files can hit bugs in format libraries. That ends the track, not all playback.
fn safely<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| bail!("This file is damaged"))
}

/// Unified streaming audio decoder with optional CUE segment boundaries (`start`..`end`).
pub struct UniversalDecoder {
    backend: Backend,
    info: AudioStreamInfo,
    segment_start: Duration,
    segment_end: Option<Duration>,
    emitted_samples: u64,
    max_segment_frames: Option<u64>,
}

impl UniversalDecoder {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_segment(path, Duration::ZERO, None)
    }

    /// Open the part of a file between two times.
    pub fn open_segment(
        path: &Path,
        segment_start: Duration,
        segment_end: Option<Duration>,
    ) -> Result<Self> {
        safely(|| Self::open_segment_of(path, segment_start, segment_end))
    }

    fn open_segment_of(
        path: &Path,
        segment_start: Duration,
        segment_end: Option<Duration>,
    ) -> Result<Self> {
        let (mut backend, info) = match Kind::of(path)? {
            Kind::Dsd => {
                let stream = DsdDecoder::open(path)?;
                let info = dsd_info(stream.info());
                (Backend::Dsd(Box::new(stream)), info)
            }
            Kind::Ape => {
                let (stream, info) = ApeStream::open(path)?;
                (Backend::Ape(Box::new(stream)), info)
            }
            Kind::Tta => {
                let (stream, info) = TtaStream::open(path)?;
                (Backend::Tta(Box::new(stream)), info)
            }
            Kind::Pcm(container) => {
                let (stream, info) = PcmStream::open(path, container)?;
                (Backend::Pcm(Box::new(stream)), info)
            }
            Kind::Symphonia => {
                let (stream, info) = SymphoniaStream::open(path)?;
                (Backend::Symphonia(Box::new(stream)), info)
            }
        };

        if segment_start > Duration::ZERO {
            backend.seek(segment_start)?;
        }
        let max_segment_frames = segment_end.map(|end| {
            let seg = end.saturating_sub(segment_start);
            (seg.as_secs_f64() * info.sample_rate as f64).round() as u64
        });
        Ok(Self {
            backend,
            info,
            segment_start,
            segment_end,
            emitted_samples: 0,
            max_segment_frames,
        })
    }

    pub fn info(&self) -> &AudioStreamInfo {
        &self.info
    }

    pub fn channels(&self) -> u16 {
        self.info.channels.max(1)
    }

    pub fn sample_rate(&self) -> u32 {
        self.info.sample_rate.max(1)
    }

    pub fn total_duration(&self) -> Option<Duration> {
        if let Some(end) = self.segment_end {
            return Some(end.saturating_sub(self.segment_start));
        }
        self.info
            .duration_secs
            .filter(|d| d.is_finite())
            .and_then(|d| Duration::try_from_secs_f64(d.max(0.0)).ok())
            .map(|d| d.saturating_sub(self.segment_start))
    }

    pub fn seek(&mut self, relative: Duration) -> Result<()> {
        let clamped = if let Some(end) = self.segment_end {
            relative.min(end.saturating_sub(self.segment_start))
        } else {
            relative
        };
        let absolute = self.segment_start.saturating_add(clamped);
        safely(|| self.backend.seek(absolute))?;
        let frames = (clamped.as_secs_f64() * self.info.sample_rate as f64).round() as u64;
        self.emitted_samples = frames * u64::from(self.channels());
        Ok(())
    }

    pub fn position(&self) -> Duration {
        let frames = self.emitted_samples / u64::from(self.channels());
        Duration::try_from_secs_f64(frames as f64 / f64::from(self.sample_rate()))
            .unwrap_or(Duration::MAX)
    }

    /// Up to `limit` interleaved samples straight from the decoder, or none at the end.
    fn take(&mut self, limit: usize) -> &[f32] {
        let limit = match self.max_segment_frames {
            Some(frames) => {
                let end = frames * u64::from(self.channels());
                let left = end.saturating_sub(self.emitted_samples);
                limit.min(usize::try_from(left).unwrap_or(usize::MAX))
            }
            None => limit,
        };
        if limit == 0 {
            return &[];
        }
        let samples = safely(|| Ok(self.backend.take(limit))).unwrap_or_default();
        self.emitted_samples += samples.len() as u64;
        samples
    }

    /// Fill `out` with up to `max_samples` interleaved `f32` samples. Returns count read.
    pub fn read_samples(&mut self, out: &mut Vec<f32>, max_samples: usize) -> usize {
        out.clear();
        let channels = usize::from(self.channels());
        let wanted = max_samples / channels * channels;
        out.reserve(wanted);
        while out.len() < wanted {
            let samples = self.take(wanted - out.len());
            if samples.is_empty() {
                break;
            }
            out.extend_from_slice(samples);
        }
        out.len()
    }
}

impl Iterator for UniversalDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        self.take(1).first().copied()
    }
}
