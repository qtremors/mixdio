// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Tracks in True Audio, a lossless format: every sample is predicted from those before it, and
//! only the difference is stored.

use super::*;
use std::io::{Read, Seek, SeekFrom};

/// The header, with its checksum.
const HEADER: u64 = 22;
/// Longer frames than any encoder writes only come from damage.
const MAX_FRAME: u32 = 16 << 20;

/// Bits of a frame, the lowest of each byte first.
struct Bits<'a> {
    bytes: &'a [u8],
    held: u64,
    count: u32,
}

impl Bits<'_> {
    fn fill(&mut self) {
        while self.count <= 56
            && let Some((byte, rest)) = self.bytes.split_first()
        {
            self.held |= u64::from(*byte) << self.count;
            self.count += 8;
            self.bytes = rest;
        }
    }

    /// Ones up to the next zero.
    fn ones(&mut self) -> Option<u32> {
        let mut found = 0;
        loop {
            self.fill();
            let ones = self.held.trailing_ones().min(self.count);
            found += ones;
            if ones < self.count {
                self.skip(ones + 1);
                return Some(found);
            }
            if self.count == 0 {
                return None;
            }
            self.skip(ones);
        }
    }

    fn skip(&mut self, count: u32) {
        self.held = self.held.checked_shr(count).unwrap_or(0);
        self.count -= count;
    }

    fn number(&mut self, bits: u32) -> Option<u32> {
        self.fill();
        if bits > self.count || bits > 32 {
            return None;
        }
        let number = (self.held & ((1 << bits) - 1)) as u32;
        self.skip(bits);
        Some(number)
    }
}

/// How many bits the next differences are likely to take.
struct Size {
    bits: u32,
    sum: u32,
}

impl Size {
    fn new() -> Self {
        Self {
            bits: 10,
            sum: 1 << 14,
        }
    }

    fn learn(&mut self, value: u32) {
        let limit = |bits: u32| 1_u32.checked_shl(bits + 4).unwrap_or(u32::MAX);
        self.sum = self.sum.wrapping_add(value).wrapping_sub(self.sum >> 4);
        if self.bits > 0 && self.sum < limit(self.bits) {
            self.bits -= 1;
        } else if self.sum > limit(self.bits + 1) {
            self.bits += 1;
        }
    }
}

/// Learns how a channel moves, to predict its next sample.
struct Filter {
    shift: u32,
    error: i32,
    weights: [i32; 8],
    signs: [i32; 8],
    past: [i32; 8],
}

impl Filter {
    fn new(shift: u32) -> Self {
        Self {
            shift,
            error: 0,
            weights: [0; 8],
            signs: [0; 8],
            past: [0; 8],
        }
    }

    fn restore(&mut self, difference: i32) -> i32 {
        let direction = self.error.signum();
        for (weight, sign) in self.weights.iter_mut().zip(&self.signs) {
            *weight = weight.wrapping_add(sign * direction);
        }
        let sum = self
            .weights
            .iter()
            .zip(&self.past)
            .fold(1 << (self.shift - 1), |sum: i32, (weight, past)| {
                sum.wrapping_add(weight.wrapping_mul(*past))
            });
        self.signs.copy_within(1..5, 0);
        self.past.copy_within(1..5, 0);
        let [.., fourth, fifth, sixth, seventh] = self.past;
        self.signs[4] = (fourth >> 30) | 1;
        self.signs[5] = ((fifth >> 30) | 2) & !1;
        self.signs[6] = ((sixth >> 30) | 2) & !1;
        self.signs[7] = ((seventh >> 30) | 4) & !3;
        self.error = difference;
        let sample = difference.wrapping_add(sum >> self.shift);
        self.past[4] = fifth.wrapping_neg();
        self.past[5] = sixth.wrapping_neg();
        self.past[6] = sample.wrapping_sub(seventh);
        self.past[7] = sample;
        self.past[5] = self.past[5].wrapping_add(self.past[6]);
        self.past[4] = self.past[4].wrapping_add(self.past[5]);
        sample
    }
}

struct Channel {
    small: Size,
    large: Size,
    filter: Filter,
    last: i32,
}

impl Channel {
    fn new(bytes: u16) -> Self {
        Self {
            small: Size::new(),
            large: Size::new(),
            filter: Filter::new(match bytes {
                1 | 3 => 10,
                _ => 9,
            }),
            last: 0,
        }
    }

    fn sample(&mut self, bits: &mut Bits<'_>, bytes: u16) -> Option<i32> {
        let ones = bits.ones()?;
        let mut value = if ones == 0 {
            bits.number(self.small.bits)?
        } else {
            let size = self.large.bits;
            let above = (ones - 1).checked_shl(size).unwrap_or(0);
            let value = above.wrapping_add(bits.number(size)?);
            self.large.learn(value);
            value.wrapping_add(1_u32.checked_shl(self.small.bits).unwrap_or(0))
        };
        self.small.learn(value);
        // Odd numbers are above zero, and even ones below.
        let odd = value & 1 == 1;
        value >>= 1;
        let difference = match odd {
            true => (value as i32).wrapping_add(1),
            false => (value as i32).wrapping_neg(),
        };
        let sample = self.filter.restore(difference);
        let share = if bytes == 1 { 4 } else { 5 };
        let last = i64::from(self.last);
        let predicted = ((last << share) - last) >> share;
        self.last = sample.wrapping_add(predicted as i32);
        Some(self.last)
    }
}

pub(super) struct TtaStream {
    file: BufReader<File>,
    /// Where each frame begins, and how long it is.
    frames: Vec<(u64, u32)>,
    frame_length: u64,
    total: u64,
    channels: u16,
    rate: u32,
    bits: u16,
    next: usize,
    sound: Vec<f32>,
    taken: usize,
}

/// Where the sound begins, after a tag at the start.
pub(super) fn after_tag(file: &mut (impl Read + Seek)) -> Result<u64> {
    file.rewind()?;
    let mut header = [0; 10];
    if file.read_exact(&mut header).is_err() || !header.starts_with(b"ID3") {
        return Ok(0);
    }
    let length = header[6..]
        .iter()
        .fold(0, |length, byte| (length << 7) | u64::from(byte & 0x7f));
    let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
    Ok(10 + length + footer)
}

impl TtaStream {
    pub fn open(path: &Path) -> Result<(Self, AudioStreamInfo)> {
        let file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        let size = file.metadata()?.len();
        let mut file = BufReader::with_capacity(64 * 1024, file);
        let start = after_tag(&mut file)?;
        file.seek(SeekFrom::Start(start))?;
        let mut header = [0; HEADER as usize];
        file.read_exact(&mut header)?;
        if !header.starts_with(b"TTA1") {
            bail!("This is not a TTA file");
        }
        let two = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
        let four = |at: usize| u32::from(two(at)) | u32::from(two(at + 2)) << 16;
        match two(4) {
            1 => {}
            2 => bail!("This TTA file is protected with a password"),
            other => bail!("TTA files of kind {other} are not supported"),
        }
        let (channels, bits, rate, total) = (two(6), two(8), four(10), u64::from(four(14)));
        validate_stream_params(rate, channels)?;
        if !(8..=24).contains(&bits) {
            bail!("TTA files with {bits} bits are not supported");
        }
        let frame_length = u64::from(rate) * 256 / 245;
        let count = total.div_ceil(frame_length);
        if count * 4 > size {
            bail!("This file is damaged");
        }
        let mut at = start + HEADER + count * 4 + 4;
        let mut frames = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let mut length = [0; 4];
            file.read_exact(&mut length)?;
            let length = u32::from_le_bytes(length);
            if length > MAX_FRAME {
                bail!("This file is damaged");
            }
            frames.push((at, length));
            at += u64::from(length);
        }
        let duration = total as f64 / f64::from(rate);
        let info = AudioStreamInfo {
            codec: "TTA".into(),
            sample_rate: rate,
            channels,
            bit_depth: Some(bits as u8),
            bitrate_kbps: (duration > 0.)
                .then(|| ((at - start) as f64 * 8. / duration / 1000.) as u32),
            duration_secs: Some(duration),
            is_dsd: false,
            dsd_rate: None,
        };
        let stream = Self {
            file,
            frames,
            frame_length,
            total,
            channels,
            rate,
            bits,
            next: 0,
            sound: Vec::new(),
            taken: 0,
        };
        Ok((stream, info))
    }

    /// Where the sound ends, and tags may follow.
    pub fn end(&self) -> u64 {
        self.frames
            .last()
            .map_or(u64::MAX, |(start, length)| start + u64::from(*length))
    }

    /// The samples of one frame. What is damaged is left silent, so that the rest stays in time.
    fn decode(&mut self, frame: usize) -> Result<()> {
        let (start, length) = self.frames[frame];
        self.file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::with_capacity(length as usize);
        (&mut self.file)
            .take(u64::from(length))
            .read_to_end(&mut bytes)?;
        if bytes.is_empty() {
            bail!("The end is missing");
        }
        // A checksum ends every frame.
        let coded = bytes.len().saturating_sub(4);
        let mut bits = Bits {
            bytes: &bytes[..coded],
            held: 0,
            count: 0,
        };
        let length = (self.total - frame as u64 * self.frame_length).min(self.frame_length);
        let width = self.bits.div_ceil(8);
        let mut channels: Vec<_> = (0..self.channels).map(|_| Channel::new(width)).collect();
        let mut samples = vec![0_i32; channels.len()];
        let scale = 1. / (1_u32 << (self.bits - 1)) as f32;
        self.sound.clear();
        self.sound.reserve(length as usize * channels.len());
        for _ in 0..length {
            for (channel, sample) in channels.iter_mut().zip(&mut samples) {
                let Some(read) = channel.sample(&mut bits, width) else {
                    self.sound.resize(length as usize * samples.len(), 0.);
                    return Ok(());
                };
                *sample = read;
            }
            // All but the last channel are stored as the difference to the next one.
            if let [.., second, last] = &mut samples[..] {
                *last = last.wrapping_add(*second / 2);
                for at in (0..channels.len() - 1).rev() {
                    samples[at] = samples[at + 1].wrapping_sub(samples[at]);
                }
            }
            self.sound
                .extend(samples.iter().map(|sample| *sample as f32 * scale));
        }
        Ok(())
    }

    pub fn seek(&mut self, to: Duration) -> Result<()> {
        let frame = (to.as_secs_f64() * f64::from(self.rate)).round() as u64;
        self.sound.clear();
        self.taken = 0;
        self.next = (frame / self.frame_length).min(self.frames.len() as u64) as usize;
        if self.next < self.frames.len() {
            self.decode(self.next)?;
            self.next += 1;
            let skipped = (frame % self.frame_length) as usize * usize::from(self.channels);
            self.taken = skipped.min(self.sound.len());
        }
        Ok(())
    }

    /// Up to `limit` decoded samples, or none at the end.
    pub fn take(&mut self, limit: usize) -> &[f32] {
        if self.taken >= self.sound.len() {
            self.sound.clear();
            self.taken = 0;
            if self.next < self.frames.len() {
                if let Err(error) = self.decode(self.next) {
                    log::warn!("Stopped reading a TTA file early: {error:#}");
                    self.sound.clear();
                }
                self.next += 1;
            }
        }
        let start = self.taken;
        self.taken = self.sound.len().min(start + limit);
        &self.sound[start..self.taken]
    }
}
