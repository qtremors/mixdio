// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Tracks in the formats that Symphonia and its additions read.

use super::{span::Span, *};
use ::symphonia::core::{
    codecs::audio::{AudioCodecId, AudioCodecParameters, well_known::*},
    formats::Track,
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
            .map_err(|error| {
                log::debug!("{}: {error}", path.display());
                anyhow!("It holds no music that Mixdio knows, or is damaged")
            })?;
        let track = playable_track(&*format).context("It holds no sound")?;
        let track_id = track.id;
        let mut params = sound_of(track)
            .context("Missing audio codec parameters")?
            .clone();
        // The header of an MP4 file has no room for rates above 65535 Hz, and leaves them at 0.
        let sample_rate = params
            .sample_rate
            .filter(|rate| *rate > 0)
            .or_else(|| {
                let base = track.time_base?;
                (base.numer.get() == 1).then_some(base.denom.get())
            })
            .unwrap_or(44_100);
        params.sample_rate = Some(sample_rate);
        let channels = params
            .channels
            .as_ref()
            .map_or(2, |channels| channels.count() as u16);
        validate_stream_params(sample_rate, channels)?;
        if params.codec == CODEC_ID_OPUS
            && !(params.extra_data.as_deref()).is_some_and(|head| head.starts_with(b"OpusHead"))
        {
            // Files from Apple describe Opus in a way of their own.
            params.extra_data = Some(opus_head(channels, sample_rate));
        }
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
        // Files written in pieces, such as from a stream, say how long nothing or one piece is.
        let measured = (format.format_info().short_name == "isomp4" && span::is_in_pieces(path))
            .then(|| measure(path, track_id))
            .flatten();
        let duration_secs = measured
            .or_else(|| span.len().and_then(|length| seconds(time_base, length)))
            .or_else(|| Some(frames? as f64 / f64::from(sample_rate)))
            .or_else(|| seconds(time_base, length?.get()))
            .or_else(|| {
                // Some formats only know how long everything in the file is.
                let all = format.media_info();
                seconds(all.time_base?, all.duration?.get())
            })
            .filter(|seconds| *seconds > 0.);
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

/// What people call the sound that nothing here plays.
fn kind_of(codec: AudioCodecId) -> &'static str {
    match codec {
        CODEC_ID_AC3 => "Dolby Digital (AC-3)",
        CODEC_ID_EAC3 => "Dolby Digital Plus (E-AC-3)",
        CODEC_ID_AC4 => "Dolby AC-4",
        CODEC_ID_TRUEHD => "Dolby TrueHD",
        CODEC_ID_DCA => "DTS",
        CODEC_ID_WMA => "Windows Media Audio",
        CODEC_ID_SPEEX => "Speex",
        CODEC_ID_MUSEPACK => "Musepack",
        CODEC_ID_ATRAC1 | CODEC_ID_ATRAC3 | CODEC_ID_ATRAC3PLUS | CODEC_ID_ATRAC9 => "ATRAC",
        CODEC_ID_AAC => "a rare kind of AAC",
        _ => "of an unknown kind or protected against copying",
    }
}

fn sound_of(track: &Track) -> Option<&AudioCodecParameters> {
    track.codec_params.as_ref()?.audio()
}

/// The track of a file to play. Films can start with one in a format that nothing here reads.
fn playable_track(format: &dyn FormatReader) -> Option<&Track> {
    let first = format
        .default_track(TrackType::Audio)
        .or_else(|| format.first_track(TrackType::Audio))?;
    let readable = |track: &&Track| {
        sound_of(track)
            .is_some_and(|params| global_codecs().get_audio_decoder(params.codec).is_some())
    };
    Some(first)
        .filter(readable)
        .or_else(|| format.tracks().iter().find(readable))
        .or(Some(first))
}

/// What an Opus file starts with, for one in two channels at most.
fn opus_head(channels: u16, sample_rate: u32) -> Box<[u8]> {
    let mut head = b"OpusHead\x01".to_vec();
    head.push(channels.clamp(1, 2) as u8);
    head.extend(0u16.to_le_bytes());
    head.extend(sample_rate.to_le_bytes());
    head.extend([0; 3]);
    head.into()
}

/// How long a track is, from looking at every packet of it without decoding any.
fn measure(path: &Path, track_id: u32) -> Option<f64> {
    let mss = MediaSourceStream::new(Box::new(File::open(path).ok()?), Default::default());
    let mut format = global_probe()
        .probe(
            &Hint::new(),
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .ok()?;
    let base = (format.tracks().iter())
        .find(|track| track.id == track_id)?
        .time_base?;
    let mut length = 0u64;
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id == track_id {
            length = length.saturating_add(packet.dur.get());
        }
    }
    Some(base.calc_duration(length.into())?.as_secs_f64())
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
    /// Packets that end before this time are not worth decoding.
    skip_until: i64,
    /// Rate and channels of everything given out, whatever the file changes to on its way.
    shape: Option<(u32, usize)>,
    /// The reader for WAV loses its way in sound that is stored in blocks.
    blocks: bool,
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
            .map_err(|error| {
                log::debug!("{}: {error}", path.display());
                anyhow!(
                    "Its sound is {}, which Mixdio cannot play",
                    kind_of(params.codec)
                )
            })?;
        let blocks = params.frames_per_block.is_some_and(|frames| frames > 1);
        let mut stream = Self {
            path: path.to_owned(),
            format,
            decoder,
            track_id,
            time_base,
            span,
            from: Some(span.start),
            skip_until: i64::MIN,
            shape: None,
            blocks,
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
            stream.shape = Some((info.sample_rate, usize::from(info.channels)));
        } else if info.duration_secs.is_some_and(|seconds| seconds > 1.) {
            // Better skipped with a reason than played as silence.
            bail!("No sound could be read from {}", path.display());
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
            if packet.track_id != self.track_id
                || packet.pts.get().saturating_add(ticks(packet.dur)) <= self.skip_until
            {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                // The sound goes on after a packet that is damaged, or cannot be read.
                Err(_) => continue,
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
            let spec = decoded.spec();
            if let Some(shape) = self.shape
                && shape != (spec.rate(), channels)
            {
                let sound = reshape(&self.buf[self.pos..], (spec.rate(), channels), shape);
                self.buf = sound;
                self.pos = 0;
            }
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
        if self.blocks && self.format.format_info().short_name == "wave" {
            self.format = Opened::open(&self.path)?.format;
            self.ended = false;
            self.start_from(wanted, start);
            return Ok(());
        }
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
        self.start_from(wanted, i64::MIN);
        Ok(())
    }

    fn start_from(&mut self, wanted: i64, skip_until: i64) {
        self.decoder.reset();
        self.buf.clear();
        self.pos = 0;
        self.from = Some(wanted);
        self.skip_until = skip_until;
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

/// Bring interleaved sound to another rate and number of channels. Streams recorded one after the
/// other can differ, and the device is set up for the first of them.
fn reshape(sound: &[f32], from: (u32, usize), to: (u32, usize)) -> Vec<f32> {
    let ((rate, channels), (new_rate, new_channels)) = (from, to);
    let frames = sound.len() / channels.max(1);
    if frames == 0 || new_channels == 0 {
        return Vec::new();
    }
    let at = |frame: usize, channel: usize| {
        let frame = &sound[frame.min(frames - 1) * channels..][..channels];
        match (channels, new_channels) {
            (1, _) => frame[0],
            (2, 1) => (frame[0] + frame[1]) / 2.,
            _ => frame.get(channel).copied().unwrap_or_default(),
        }
    };
    let step = f64::from(rate) / f64::from(new_rate.max(1));
    let count = (frames as f64 / step).round() as usize;
    let mut out = Vec::with_capacity(count * new_channels);
    for index in 0..count {
        let place = index as f64 * step;
        let (frame, part) = (place as usize, place.fract() as f32);
        for channel in 0..new_channels {
            let (one, other) = (at(frame, channel), at(frame + 1, channel));
            out.push(one + (other - one) * part);
        }
    }
    out
}

fn ticks(duration: ::symphonia::core::units::Duration) -> i64 {
    i64::try_from(duration.get()).unwrap_or(i64::MAX)
}

fn to_frames(base: TimeBase, rate: u32, time: i64) -> i64 {
    let (numer, denom) = (i128::from(base.numer.get()), i128::from(base.denom.get()));
    let frames = i128::from(time) * numer * i128::from(rate);
    ((frames + denom / 2).div_euclid(denom)) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_of_another_shape_keeps_its_length_and_level() {
        let stereo = [0.5, -0.5].repeat(441);
        let mono = reshape(&stereo, (44_100, 2), (44_100, 1));
        assert_eq!(mono, vec![0.; 441]);
        let louder = reshape(&[0.25; 220], (22_050, 1), (44_100, 2));
        assert_eq!(louder.len(), 440 * 2);
        assert!(louder.iter().all(|sample| *sample == 0.25));
        let surround = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6].repeat(10);
        let stereo = reshape(&surround, (48_000, 6), (48_000, 2));
        assert_eq!(stereo, [0.1, 0.2].repeat(10));
        assert!(reshape(&[], (48_000, 2), (44_100, 2)).is_empty());
    }
}
