// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Pure-Rust DSD (`.dsf` and `.dff` / DSDIFF) parser, metadata reader, and
//! 64-bit windowed-sinc FIR decimation decoder to high-resolution PCM.

mod container;
mod filter;

use anyhow::Result;
use filter::Filter;
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
    time::Duration,
};

pub use container::{DsdFormat, DsdInfo, probe_dsd, read_dsd_id3_bytes};

/// Bits that alternate evenly are silence.
const SILENCE: u8 = 0x69;
/// Samples of each channel decoded at once.
const FRAMES: u64 = 512;

pub struct DsdDecoder {
    reader: BufReader<File>,
    info: DsdInfo,
    filter: Filter,
    bytes_per_pcm_step: usize,
    total_pcm_frames: u64,
    pcm_frame_pos: u64,
    /// The bytes of each channel that the next samples are made of.
    windows: Vec<Vec<u8>>,
    /// How many bytes of each channel are left before the end, where only padding follows.
    unread: u64,
    // Raw channel buffers for the current DSF block or DFF chunk.
    block_buf: Vec<u8>,
    block_pos: usize,
    block_valid: usize,
    // Decoded PCM staging buffer (interleaved f32).
    pcm_buf: Vec<f32>,
    pcm_idx: usize,
}

impl DsdDecoder {
    pub fn open(path: &Path) -> Result<Self> {
        let info = probe_dsd(path)?;
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(info.data_offset))?;
        let filter = Filter::new(info.dsd_rate, info.pcm_rate, info.lsb_first);
        let bytes_per_pcm_step = (info.decimation / 8).max(1);
        let total_pcm_frames = info.total_dsd_samples_per_channel / info.decimation as u64;
        let channels = info.channels as usize;
        let chunk_bytes = match info.format {
            DsdFormat::Dsf => info.block_size_per_channel * channels,
            DsdFormat::Dff => 4096 * channels,
        };
        let mut decoder = Self {
            reader: BufReader::with_capacity(64 * 1024, file),
            info,
            filter,
            bytes_per_pcm_step,
            total_pcm_frames,
            pcm_frame_pos: 0,
            windows: vec![Vec::new(); channels],
            unread: 0,
            block_buf: vec![0u8; chunk_bytes],
            block_pos: 0,
            block_valid: 0,
            pcm_buf: Vec::with_capacity(4096 * channels),
            pcm_idx: 0,
        };
        decoder.seek(Duration::ZERO)?;
        Ok(decoder)
    }

    pub fn info(&self) -> &DsdInfo {
        &self.info
    }

    pub fn channels(&self) -> u16 {
        self.info.channels
    }

    pub fn sample_rate(&self) -> u32 {
        self.info.pcm_rate
    }

    pub fn total_duration(&self) -> Duration {
        if self.info.duration_secs.is_finite() {
            Duration::try_from_secs_f64(self.info.duration_secs.max(0.0)).unwrap_or(Duration::MAX)
        } else {
            Duration::ZERO
        }
    }

    pub fn seek(&mut self, to: Duration) -> Result<()> {
        let target_pcm = ((to.as_secs_f64() * self.info.pcm_rate as f64).round() as u64)
            .min(self.total_pcm_frames);
        // Half of the window lies ahead of the sample, and the other half is what came before.
        let ahead = (self.filter.bytes() / 2) as u64;
        let middle = target_pcm.saturating_mul(self.bytes_per_pcm_step as u64);
        let target_dsd_byte = middle.saturating_sub(ahead);
        let channels = self.info.channels as u64;

        match self.info.format {
            DsdFormat::Dsf => {
                let bsz = self.info.block_size_per_channel as u64;
                let block_idx = target_dsd_byte / bsz;
                let within_block = (target_dsd_byte % bsz) as usize;
                let file_off = self
                    .info
                    .data_offset
                    .saturating_add(block_idx.saturating_mul(bsz).saturating_mul(channels));
                self.reader.seek(SeekFrom::Start(file_off))?;
                self.block_valid = 0;
                self.block_pos = 0;
                if within_block > 0 && self.refill_block()? {
                    self.block_pos = within_block.min(self.block_valid);
                }
            }
            DsdFormat::Dff => {
                let file_off = self
                    .info
                    .data_offset
                    .saturating_add(target_dsd_byte.saturating_mul(channels));
                self.reader.seek(SeekFrom::Start(file_off))?;
                self.block_valid = 0;
                self.block_pos = 0;
            }
        }
        let length = self.info.total_dsd_samples_per_channel / 8;
        self.unread = length.saturating_sub(target_dsd_byte);
        let missing = ahead.saturating_sub(middle) as usize;
        for window in &mut self.windows {
            window.clear();
            window.resize(missing, SILENCE);
        }
        self.pcm_buf.clear();
        self.pcm_idx = 0;
        self.pcm_frame_pos = target_pcm;
        Ok(())
    }

    fn refill_block(&mut self) -> Result<bool> {
        let pos = self.reader.stream_position()?;
        let data_end = self.info.data_offset + self.info.data_bytes;
        if pos >= data_end {
            return Ok(false);
        }
        let remaining = (data_end - pos) as usize;
        let channels = self.info.channels as usize;
        let want = self.block_buf.len().min(remaining);
        let aligned = match self.info.format {
            DsdFormat::Dsf => {
                let full_block = self.info.block_size_per_channel * channels;
                if want < full_block {
                    return Ok(false);
                }
                full_block
            }
            DsdFormat::Dff => (want / channels) * channels,
        };
        if aligned == 0 {
            return Ok(false);
        }
        self.reader.read_exact(&mut self.block_buf[..aligned])?;
        self.block_pos = 0;
        self.block_valid = match self.info.format {
            DsdFormat::Dsf => self.info.block_size_per_channel,
            DsdFormat::Dff => aligned / channels,
        };
        Ok(true)
    }

    /// Extend the window of every channel to a number of bytes, with silence after the end.
    fn fill_windows(&mut self, bytes: usize) -> Result<()> {
        let channels = self.windows.len();
        loop {
            let missing = bytes.saturating_sub(self.windows[0].len());
            if missing == 0 {
                return Ok(());
            }
            if self.unread == 0 || (self.block_pos >= self.block_valid && !self.refill_block()?) {
                for window in &mut self.windows {
                    window.resize(bytes, SILENCE);
                }
                return Ok(());
            }
            let from = self.block_pos;
            let count = missing
                .min(self.block_valid - from)
                .min(usize::try_from(self.unread).unwrap_or(usize::MAX));
            for (channel, window) in self.windows.iter_mut().enumerate() {
                match self.info.format {
                    DsdFormat::Dsf => {
                        let start = channel * self.info.block_size_per_channel + from;
                        window.extend_from_slice(&self.block_buf[start..start + count]);
                    }
                    DsdFormat::Dff => {
                        let frames = &self.block_buf[from * channels..(from + count) * channels];
                        window.extend(frames.iter().skip(channel).step_by(channels));
                    }
                }
            }
            self.block_pos += count;
            self.unread -= count as u64;
        }
    }

    fn decode_chunk(&mut self) -> Result<bool> {
        self.pcm_buf.clear();
        self.pcm_idx = 0;
        let frames = FRAMES.min(self.total_pcm_frames.saturating_sub(self.pcm_frame_pos)) as usize;
        if frames == 0 {
            return Ok(false);
        }
        let step = self.bytes_per_pcm_step;
        let length = self.filter.bytes();
        self.fill_windows(length + (frames - 1) * step)?;
        for frame in 0..frames {
            let start = frame * step;
            for window in &self.windows {
                self.pcm_buf
                    .push(self.filter.apply(&window[start..start + length]));
            }
        }
        for window in &mut self.windows {
            window.drain(..frames * step);
        }
        self.pcm_frame_pos += frames as u64;
        Ok(true)
    }

    /// Up to `limit` decoded samples, or none at the end.
    pub fn take(&mut self, limit: usize) -> &[f32] {
        if self.pcm_idx >= self.pcm_buf.len() && !matches!(self.decode_chunk(), Ok(true)) {
            return &[];
        }
        let start = self.pcm_idx;
        self.pcm_idx = self.pcm_buf.len().min(start + limit);
        &self.pcm_buf[start..self.pcm_idx]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use container::DSD64_RATE;
    use std::f64::consts::TAU;

    const TONE: f64 = 1000.;
    const BLOCK: usize = 4096;

    /// A tone at half level from a second-order modulator, which moves its noise above the range
    /// of hearing as real recordings do. The first bit is the lowest of a byte.
    fn tone(rate: u32, seconds: f64) -> Vec<u8> {
        let turn = TAU * TONE / f64::from(rate);
        let (mut first, mut second) = (0., 0.);
        let mut time = 0.;
        (0..(f64::from(rate) * seconds) as usize / 8)
            .map(|_| {
                (0..8).fold(0, |byte, bit| {
                    let out = if second >= 0. { 1. } else { -1. };
                    first += (turn * time).sin() * 0.5 - out;
                    second += first - out;
                    time += 1.;
                    byte | u8::from(out > 0.) << bit
                })
            })
            .collect()
    }

    fn dsf(rate: u32, channels: &[Vec<u8>]) -> Vec<u8> {
        let count = channels.len() as u32;
        let blocks = channels[0].len().div_ceil(BLOCK);
        let data = (12 + blocks * BLOCK * channels.len()) as u64;
        let mut file = Vec::new();
        file.extend(b"DSD ");
        for size in [28, 28 + 52 + data, 0] {
            file.extend(size.to_le_bytes());
        }
        file.extend(b"fmt ");
        file.extend(52u64.to_le_bytes());
        for value in [1, 0, 2, count, rate, 1] {
            file.extend(value.to_le_bytes());
        }
        file.extend((channels[0].len() as u64 * 8).to_le_bytes());
        for value in [BLOCK as u32, 0] {
            file.extend(value.to_le_bytes());
        }
        file.extend(b"data");
        file.extend(data.to_le_bytes());
        for block in 0..blocks {
            for channel in channels {
                let mut part = channel.chunks(BLOCK).nth(block).unwrap().to_vec();
                part.resize(BLOCK, 0);
                file.extend(part);
            }
        }
        file
    }

    fn dff(rate: u32, channels: &[Vec<u8>]) -> Vec<u8> {
        let chunk = |id: &[u8; 4], body: &[u8]| {
            let mut chunk = id.to_vec();
            chunk.extend((body.len() as u64).to_be_bytes());
            chunk.extend(body);
            chunk
        };
        let mut sound = b"SND ".to_vec();
        sound.extend(chunk(b"FS  ", &rate.to_be_bytes()));
        sound.extend(chunk(b"CHNL", &(channels.len() as u16).to_be_bytes()));
        let audio: Vec<u8> = (0..channels[0].len())
            .flat_map(|at| {
                channels
                    .iter()
                    .map(move |channel| channel[at].reverse_bits())
            })
            .collect();
        let mut form = b"DSD ".to_vec();
        form.extend(chunk(b"PROP", &sound));
        form.extend(chunk(b"DSD ", &audio));
        chunk(b"FRM8", &form)
    }

    fn open(file: &[u8], name: &str) -> (tempfile::TempDir, DsdDecoder) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        std::fs::write(&path, file).unwrap();
        let decoder = DsdDecoder::open(&path).unwrap();
        (folder, decoder)
    }

    fn read(decoder: &mut DsdDecoder) -> Vec<f32> {
        let mut samples = Vec::new();
        loop {
            let block = decoder.take(1000);
            if block.is_empty() {
                return samples;
            }
            samples.extend_from_slice(block);
        }
    }

    /// Level of everything audible except the tone, relative to the tone, in decibels.
    fn audible_noise(samples: &[f32], rate: u32) -> f64 {
        let length = samples.len() as f64;
        let level = |frequency: f64| {
            let turn = TAU * frequency / f64::from(rate);
            let (mut re, mut im) = (0., 0.);
            for (n, sample) in samples.iter().enumerate() {
                let n = n as f64;
                let sample = f64::from(*sample) * (0.5 - 0.5 * (TAU * n / length).cos());
                let (sin, cos) = (turn * n).sin_cos();
                re += sample * cos;
                im += sample * sin;
            }
            re * re + im * im
        };
        let bin = f64::from(rate) / length;
        let (mut tone, mut noise) = (0., 0.);
        for index in 1..(20_000. / bin) as usize {
            let frequency = index as f64 * bin;
            if (frequency - TONE).abs() < 4. * bin {
                tone += level(frequency);
            } else {
                noise += level(frequency);
            }
        }
        10. * (noise / tone).log10()
    }

    #[test]
    fn noise_above_hearing_stays_out_of_the_audible_range() {
        // What the modulator itself leaves in that range is just below these levels.
        for (times, allowed) in [(1, -70.), (2, -85.), (4, -100.)] {
            let rate = DSD64_RATE * times;
            let (_folder, mut decoder) = open(&dsf(rate, &[tone(rate, 0.1)]), "tone.dsf");
            let samples = read(&mut decoder);
            let noise = audible_noise(&samples[2000..][..4410], decoder.sample_rate());
            assert!(noise < allowed, "{noise} dB at {rate}");
        }
    }

    #[test]
    fn samples_are_at_their_time_from_the_first_to_the_last() {
        let (_folder, mut decoder) = open(&dsf(DSD64_RATE, &[tone(DSD64_RATE, 0.1)]), "a.dsf");
        let samples = read(&mut decoder);
        assert_eq!(samples.len(), 8820);
        for (at, sample) in samples.iter().enumerate() {
            let expected = 0.75 * (TAU * TONE * at as f64 / 88_200.).sin();
            let apart = (f64::from(*sample) - expected).abs();
            assert!(apart < 0.02, "sample {at} is {apart} off");
        }
    }

    #[test]
    fn seeking_continues_with_the_same_samples() {
        let bits = tone(DSD64_RATE, 0.2);
        let other = bits.iter().map(|byte| !byte).collect();
        let channels = [bits, other];
        let (_folder, mut decoder) = open(&dsf(DSD64_RATE, &channels), "a.dsf");
        assert_eq!(decoder.info().dsd_label(), "DSD64");
        let all = read(&mut decoder);
        // Away from the ends, where both fade into the same silence.
        let (frames, _) = all[200..all.len() - 200].as_chunks::<2>();
        assert!(frames.iter().all(|[a, b]| (a + b).abs() < 1e-6));
        for frame in [0, 1, 3000, 17_000] {
            // A little later than the frame, because times are rounded down.
            let time = Duration::from_secs_f64((frame as f64 + 0.1) / 88_200.);
            decoder.seek(time).unwrap();
            assert!(read(&mut decoder) == all[frame * 2..], "after {frame}");
        }
        // The other container stores the bits the other way around, and silence with them.
        let (_folder, mut same) = open(&dff(DSD64_RATE, &channels), "a.dff");
        let alike = |a: &[f32], b: &[f32]| {
            let middle = 200..a.len() - 200;
            a.len() == b.len()
                && a[middle.clone()]
                    .iter()
                    .zip(&b[middle])
                    .all(|(a, b)| (a - b).abs() < 1e-6)
        };
        assert!(alike(&read(&mut same), &all));
        same.seek(Duration::from_millis(100)).unwrap();
        assert!(alike(&read(&mut same), &all[8820 * 2..]));
    }

    #[test]
    fn damaged_headers_neither_crash_nor_go_on_forever() {
        let folder = tempfile::tempdir().unwrap();
        let bits = vec![tone(DSD64_RATE, 0.01)];
        let mut seed = 1_u32;
        let mut random = move |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % below
        };
        for (name, file) in [
            ("a.dsf", dsf(DSD64_RATE, &bits)),
            ("a.dff", dff(DSD64_RATE, &bits)),
        ] {
            let path = folder.path().join(name);
            for _ in 0..400 {
                let mut damaged = file.clone();
                for _ in 0..=random(3) {
                    damaged[random(100)] = [0, 1, 127, 128, 255][random(5)];
                }
                damaged.truncate(file.len() - random(2) * random(file.len()));
                std::fs::write(&path, &damaged).unwrap();
                let Ok(mut decoder) = DsdDecoder::open(&path) else {
                    continue;
                };
                assert!(decoder.pcm_buf.capacity() < 1 << 24);
                let blocks = (0..5000).take_while(|_| !decoder.take(1000).is_empty());
                assert!(blocks.count() < 5000);
                let _ = decoder.seek(Duration::from_secs(1));
                decoder.take(1000);
            }
        }
    }
}
