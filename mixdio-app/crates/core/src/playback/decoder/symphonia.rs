// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Tracks in the formats that Symphonia and its additions read.

use super::{span::Span, *};
use ::symphonia::core::{
    codecs::audio::AudioCodecParameters,
    units::{TimeBase, Timestamp},
};

/// Decoded before the position that was asked for, and thrown away. Lossy formats build on what
/// came before and need this long until they sound right.
const RUN_UP: f64 = 0.1;

/// A file whose format is known, before anything is decoded.
struct Opened {
    format: Box<dyn FormatReader>,
    params: AudioCodecParameters,
    track_id: u32,
    time_base: TimeBase,
    span: Span,
    info: AudioStreamInfo,
}

impl Opened {
    fn open(path: &Path) -> Result<Self> {
        let ext = ext_lower(path);
        let file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        let file_size = file.metadata().map(|m| m.len()).unwrap_or(0);
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if !ext.is_empty() {
            hint.with_extension(&ext);
        }
        let mut format = global_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .with_context(|| format!("Unsupported audio format: {}", path.display()))?;
        let track = format
            .default_track(TrackType::Audio)
            .or_else(|| format.first_track(TrackType::Audio))
            .context("No audio track found")?;
        let track_id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .context("Missing audio codec parameters")?
            .clone();
        let sample_rate = params.sample_rate.unwrap_or(44_100);
        let channels = params
            .channels
            .as_ref()
            .map_or(2, |channels| channels.count() as u16);
        validate_stream_params(sample_rate, channels)?;
        let time_base = track
            .time_base
            .or_else(|| TimeBase::try_from_recip(sample_rate))
            .context("Missing time base")?;
        let frames = track.num_frames;
        let length = track.duration;
        let span = Span::find(path, &mut *format, track_id);
        let seconds = |base: TimeBase, length: u64| {
            let time = base.calc_duration(length.into())?;
            Some(time.as_secs_f64())
        };
        let duration_secs = span
            .len()
            .and_then(|length| seconds(time_base, length))
            .or_else(|| Some(frames? as f64 / f64::from(sample_rate)))
            .or_else(|| seconds(time_base, length?.get()))
            .or_else(|| {
                // Some formats only know how long everything in the file is.
                let all = format.media_info();
                seconds(all.time_base?, all.duration?.get())
            });
        let bitrate_kbps = duration_secs
            .filter(|seconds| *seconds > 0.0)
            .map(|seconds| ((file_size as f64 * 8.0) / (seconds * 1000.0)) as u32);
        let codec = global_codecs()
            .get_audio_decoder(params.codec)
            .map_or("", |decoder| decoder.codec.info.short_name);
        let info = AudioStreamInfo {
            codec: codec_display_name(&ext, codec),
            sample_rate,
            channels,
            bit_depth: params
                .bits_per_sample
                .or(params.bits_per_coded_sample)
                .and_then(|bits| u8::try_from(bits).ok())
                .filter(|bits| *bits > 0),
            bitrate_kbps,
            duration_secs,
            is_dsd: false,
            dsd_rate: None,
        };
        Ok(Self {
            format,
            params,
            track_id,
            time_base,
            span,
            info,
        })
    }
}

pub(super) fn probe(path: &Path) -> Result<AudioStreamInfo> {
    Opened::open(path).map(|opened| opened.info)
}

pub(super) struct SymphoniaStream {
    path: PathBuf,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: TimeBase,
    span: Span,
    /// Everything before this time in the stream is left out.
    from: Option<i64>,
    /// The reader gave everything it had, or failed. Not every one goes back after that.
    ended: bool,
    buf: Vec<f32>,
    pos: usize,
}

impl SymphoniaStream {
    pub(super) fn open(path: &Path) -> Result<(Self, AudioStreamInfo)> {
        let Opened {
            format,
            params,
            track_id,
            time_base,
            span,
            mut info,
        } = Opened::open(path)?;
        let decoder = global_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(true))
            .with_context(|| format!("Unsupported audio codec in {}", path.display()))?;
        let mut stream = Self {
            path: path.to_owned(),
            format,
            decoder,
            track_id,
            time_base,
            span,
            from: Some(span.start),
            ended: false,
            buf: Vec::new(),
            pos: 0,
        };
        // Only the sound itself tells the rate and the channels for sure.
        if stream.refill()? {
            let decoded = stream.decoder.last_decoded();
            let spec = decoded.spec();
            if spec.rate() > 0 {
                info.sample_rate = spec.rate();
            }
            if spec.channels().count() > 0 {
                info.channels = spec.channels().count() as u16;
            }
            validate_stream_params(info.sample_rate, info.channels)?;
        }
        Ok((stream, info))
    }

    /// Decode the next packet that belongs to the track. Returns whether there was one.
    fn refill(&mut self) -> Result<bool> {
        self.buf.clear();
        self.pos = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                other => {
                    self.ended = true;
                    return match other {
                        Err(SymphoniaError::IoError(error))
                            if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                        {
                            Ok(false)
                        }
                        Err(error) => Err(error.into()),
                        Ok(_) => Ok(false),
                    };
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(err) => return Err(err.into()),
            };
            let count = decoded.frames() as i64;
            let channels = decoded.spec().channels().count();
            if count == 0 || channels == 0 {
                continue;
            }
            let frames = {
                let (base, rate) = (self.time_base, decoded.spec().rate());
                move |time: i64| to_frames(base, rate, time)
            };
            // The packet says when its sound starts and ends.
            let first = frames(packet.pts.get().saturating_add(ticks(packet.trim_start)));
            let mut skip = 0;
            if let Some(from) = self.from {
                skip = (frames(from) - first).max(0);
                if skip >= count {
                    continue;
                }
                self.from = None;
            }
            let mut end = count;
            if let Some(last) = self.span.end {
                end = end.min(frames(last) - first);
                if end <= skip {
                    return Ok(false);
                }
            }
            decoded.copy_to_vec_interleaved(&mut self.buf);
            self.buf.truncate(end as usize * channels);
            self.pos = skip as usize * channels;
            return Ok(true);
        }
    }

    /// Go to a time in the track.
    pub(super) fn seek(&mut self, to: Duration) -> Result<()> {
        let per_second =
            f64::from(self.time_base.denom.get()) / f64::from(self.time_base.numer.get());
        let units = |seconds: f64| (seconds * per_second).round() as i64;
        let wanted = self.span.start.saturating_add(units(to.as_secs_f64()));
        let mut start = wanted.saturating_sub(units(RUN_UP)).max(0);
        // Some formats can only go to certain places, or end up at the one after. Go back until
        // nothing is missed.
        let mut back = units(1.).max(1);
        // The reader for Matroska keeps packets from before, and leaves out the block of a few
        // seconds that the index points to.
        let afresh = self.format.format_info().short_name == "matroska";
        loop {
            if afresh || self.ended {
                self.format = Opened::open(&self.path)?.format;
                self.ended = false;
            }
            let result = self.format.seek(
                SeekMode::Accurate,
                SeekTo::Timestamp {
                    ts: Timestamp::new(start),
                    track_id: self.track_id,
                },
            );
            match result {
                Ok(seeked) if seeked.actual_ts.get() <= wanted || start == 0 => break,
                Err(error) if start == 0 => return Err(error.into()),
                _ => {
                    start = start.saturating_sub(back).max(0);
                    back = back.saturating_mul(2);
                }
            }
        }
        self.decoder.reset();
        self.buf.clear();
        self.pos = 0;
        self.from = Some(wanted);
        Ok(())
    }

    /// Up to `limit` decoded samples, or none at the end.
    pub(super) fn take(&mut self, limit: usize) -> &[f32] {
        if self.pos >= self.buf.len() && !matches!(self.refill(), Ok(true)) {
            return &[];
        }
        let start = self.pos;
        self.pos = self.buf.len().min(start + limit);
        &self.buf[start..self.pos]
    }
}

fn ticks(duration: ::symphonia::core::units::Duration) -> i64 {
    i64::try_from(duration.get()).unwrap_or(i64::MAX)
}

fn to_frames(base: TimeBase, rate: u32, time: i64) -> i64 {
    let (numer, denom) = (i128::from(base.numer.get()), i128::from(base.denom.get()));
    let frames = i128::from(time) * numer * i128::from(rate);
    ((frames + denom / 2).div_euclid(denom)) as i64
}
