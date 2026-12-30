// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Plain sound in files that Symphonia does not read: AU, Wave64, and WAV beyond 4 GB.

use super::*;
use std::io::{Read, Seek, SeekFrom};

/// Frames read at once.
const FRAMES: u64 = 2048;
const RIFF64: [u8; 16] = *b"riff\x2e\x91\xcf\x11\xa5\xd6\x28\xdb\x04\xc1\x00\x00";
const WAVE64: [u8; 16] = *b"wave\xf3\xac\xd3\x11\x8c\xd1\x00\xc0\x4f\x8e\xdb\x8a";
/// The end of every other chunk name in Wave64.
const CHUNK64: [u8; 12] = *b"\xf3\xac\xd3\x11\x8c\xd1\x00\xc0\x4f\x8e\xdb\x8a";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Container {
    Au,
    Wave64,
    Rf64,
}

impl Container {
    /// What a file is by its first bytes.
    pub fn of(start: &[u8]) -> Option<Self> {
        if start.starts_with(b".snd") || start.starts_with(b"dns.") {
            Some(Self::Au)
        } else if start.starts_with(&RIFF64) {
            Some(Self::Wave64)
        } else if start.starts_with(b"RF64") || start.starts_with(b"BW64") {
            Some(Self::Rf64)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sample {
    Unsigned8,
    Signed(u8),
    Float32,
    Float64,
    MuLaw,
    ALaw,
}

impl Sample {
    fn bytes(self) -> usize {
        match self {
            Self::Unsigned8 | Self::MuLaw | Self::ALaw => 1,
            Self::Signed(bytes) => usize::from(bytes),
            Self::Float32 => 4,
            Self::Float64 => 8,
        }
    }

    /// Read one sample whose most significant byte is first.
    fn read(self, bytes: &[u8]) -> f32 {
        let number = |size: usize| {
            let mut whole = [0; 8];
            whole[..size].copy_from_slice(&bytes[..size]);
            u64::from_be_bytes(whole)
        };
        match self {
            Self::Unsigned8 => (f32::from(bytes[0]) - 128.) / 128.,
            Self::Signed(size) => {
                (number(usize::from(size)) as i64 as f64 / 9_223_372_036_854_775_808.) as f32
            }
            Self::Float32 => f32::from_bits((number(4) >> 32) as u32),
            Self::Float64 => f64::from_bits(number(8)) as f32,
            Self::MuLaw => f32::from(mu_law(bytes[0])) / 32_768.,
            Self::ALaw => f32::from(a_law(bytes[0])) / 32_768.,
        }
    }
}

fn mu_law(code: u8) -> i16 {
    let code = !code;
    let size = ((i16::from(code & 0x0f) << 3) + 0x84) << ((code & 0x70) >> 4);
    if code & 0x80 != 0 {
        0x84 - size
    } else {
        size - 0x84
    }
}

fn a_law(code: u8) -> i16 {
    let code = code ^ 0x55;
    let step = (code & 0x70) >> 4;
    let size = (i16::from(code & 0x0f) << 4) + 8;
    let size = match step {
        0 => size,
        _ => (size + 0x100) << (step - 1),
    };
    if code & 0x80 != 0 { size } else { -size }
}

/// Where the sound of a file is, and how it is written.
#[derive(Clone, Copy, Debug)]
struct Layout {
    sample: Sample,
    big_endian: bool,
    channels: u16,
    rate: u32,
    start: u64,
    frames: u64,
}

impl Layout {
    fn frame_bytes(&self) -> u64 {
        self.sample.bytes() as u64 * u64::from(self.channels)
    }
}

fn read_array<const N: usize>(file: &mut impl Read) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)
        .context("The start of this file is damaged")?;
    Ok(bytes)
}

fn au(file: &mut (impl Read + Seek), size: u64) -> Result<Layout> {
    file.rewind()?;
    let header: [u8; 24] = read_array(file)?;
    let little = header.starts_with(b"dns.");
    let field = |index: usize| {
        let bytes = [0, 1, 2, 3].map(|at| header[index * 4 + at]);
        if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        }
    };
    let sample = match field(3) {
        1 => Sample::MuLaw,
        2 => Sample::Signed(1),
        3 => Sample::Signed(2),
        4 => Sample::Signed(3),
        5 => Sample::Signed(4),
        6 => Sample::Float32,
        7 => Sample::Float64,
        27 => Sample::ALaw,
        other => bail!("AU files of kind {other} are not supported"),
    };
    let start = u64::from(field(1)).max(24);
    // A file written on the fly does not know its length.
    let length = match field(2) {
        u32::MAX => u64::MAX,
        length => u64::from(length),
    };
    let channels = u16::try_from(field(5)).unwrap_or(u16::MAX);
    validate_stream_params(field(4), channels)?;
    let layout = Layout {
        sample,
        big_endian: !little,
        channels,
        rate: field(4),
        start,
        frames: 0,
    };
    Ok(Layout {
        frames: length.min(size.saturating_sub(start)) / layout.frame_bytes(),
        ..layout
    })
}

/// The `fmt ` chunk of WAV and its relatives.
fn wave_format(chunk: &[u8]) -> Result<Layout> {
    let two = |at: usize| u16::from_le_bytes([chunk[at], chunk[at + 1]]);
    if chunk.len() < 16 {
        bail!("The start of this file is damaged");
    }
    let bits = two(14);
    let kind = match two(0) {
        // The real kind begins the name of a longer list.
        0xfffe if chunk.len() >= 26 => two(24),
        kind => kind,
    };
    let bytes = u8::try_from(bits.div_ceil(8)).unwrap_or(0);
    let sample = match (kind, bytes) {
        (1, 1) => Sample::Unsigned8,
        (1, 2..=4) => Sample::Signed(bytes),
        (3, 4) => Sample::Float32,
        (3, 8) => Sample::Float64,
        (6, 1) => Sample::ALaw,
        (7, 1) => Sample::MuLaw,
        _ => bail!("WAV files of kind {kind} with {bits} bits are not supported"),
    };
    let rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
    validate_stream_params(rate, two(2))?;
    Ok(Layout {
        sample,
        big_endian: false,
        channels: two(2),
        rate,
        start: 0,
        frames: 0,
    })
}

/// A chunk by its short name, with the place and length of what is in it.
struct Chunk {
    name: [u8; 4],
    start: u64,
    length: u64,
}

/// Goes from chunk to chunk.
struct Chunks {
    container: Container,
    at: u64,
    size: u64,
    /// The length of the sound in an RF64 file, where the chunk itself has no room for it.
    long: Option<u64>,
}

impl Chunks {
    fn new(file: &mut (impl Read + Seek), container: Container, size: u64) -> Result<Self> {
        let at = match container {
            Container::Wave64 => {
                file.seek(SeekFrom::Start(24))?;
                if read_array::<16>(file)? != WAVE64 {
                    bail!("This Wave64 file has no sound");
                }
                40
            }
            _ => {
                file.seek(SeekFrom::Start(8))?;
                if &read_array::<4>(file)? != b"WAVE" {
                    bail!("This WAV file has no sound");
                }
                12
            }
        };
        Ok(Self {
            container,
            at,
            size,
            long: None,
        })
    }

    fn next(&mut self, file: &mut (impl Read + Seek)) -> Result<Option<Chunk>> {
        let wide = self.container == Container::Wave64;
        let header = if wide { 24 } else { 8 };
        if self.at.saturating_add(header) > self.size {
            return Ok(None);
        }
        file.seek(SeekFrom::Start(self.at))?;
        let start = self.at + header;
        let chunk = if wide {
            let name: [u8; 16] = read_array(file)?;
            // The length counts the header.
            let length = u64::from_le_bytes(read_array(file)?).saturating_sub(header);
            Chunk {
                name: match name.ends_with(&CHUNK64) {
                    true => [name[0], name[1], name[2], name[3]],
                    false => [0; 4],
                },
                start,
                length,
            }
        } else {
            let name = read_array(file)?;
            let length = u32::from_le_bytes(read_array(file)?);
            if &name == b"ds64" && length >= 16 {
                let _whole: [u8; 8] = read_array(file)?;
                self.long = Some(u64::from_le_bytes(read_array(file)?));
            }
            let length = match (&name, length, self.long) {
                (b"data", u32::MAX, Some(long)) => long,
                _ => u64::from(length),
            };
            Chunk {
                name,
                start,
                length,
            }
        };
        let step = if wide { 8 } else { 2 };
        self.at = chunk
            .length
            .checked_next_multiple_of(step)
            .and_then(|length| start.checked_add(length))
            .unwrap_or(u64::MAX);
        Ok(Some(chunk))
    }
}

fn wave(file: &mut (impl Read + Seek), container: Container, size: u64) -> Result<Layout> {
    let mut chunks = Chunks::new(file, container, size)?;
    let mut layout = None;
    while let Some(chunk) = chunks.next(file)? {
        match &chunk.name {
            b"fmt " => {
                file.seek(SeekFrom::Start(chunk.start))?;
                let mut format = Vec::new();
                file.take(chunk.length.min(64)).read_to_end(&mut format)?;
                layout = Some(wave_format(&format)?);
            }
            b"data" => {
                let layout = layout.context("The start of this file is damaged")?;
                let length = chunk.length.min(size.saturating_sub(chunk.start));
                return Ok(Layout {
                    start: chunk.start,
                    frames: length / layout.frame_bytes(),
                    ..layout
                });
            }
            _ => {}
        }
    }
    bail!("This file has no sound")
}

/// The ID3 tag some programs put into a chunk of these files.
pub(super) fn tag(file: &mut (impl Read + Seek), container: Container) -> Result<Option<Vec<u8>>> {
    if container == Container::Au {
        return Ok(None);
    }
    let size = file.seek(SeekFrom::End(0))?;
    let mut chunks = Chunks::new(file, container, size)?;
    while let Some(chunk) = chunks.next(file)? {
        if chunk.name.eq_ignore_ascii_case(b"id3 ") && chunk.length <= MAX_TAG {
            file.seek(SeekFrom::Start(chunk.start))?;
            let mut tag = Vec::new();
            file.take(chunk.length).read_to_end(&mut tag)?;
            return Ok(Some(tag));
        }
    }
    Ok(None)
}

pub(super) struct PcmStream {
    file: BufReader<File>,
    layout: Layout,
    /// The next frame to read.
    next: u64,
    bytes: Vec<u8>,
    sound: Vec<f32>,
    taken: usize,
}

impl PcmStream {
    pub fn open(path: &Path, container: Container) -> Result<(Self, AudioStreamInfo)> {
        let file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        let size = file.metadata()?.len();
        let mut file = BufReader::with_capacity(64 * 1024, file);
        let layout = match container {
            Container::Au => au(&mut file, size)?,
            _ => wave(&mut file, container, size)?,
        };
        let info = AudioStreamInfo {
            codec: match container {
                Container::Au => "AU".into(),
                Container::Wave64 => "W64".into(),
                Container::Rf64 => "WAV".into(),
            },
            sample_rate: layout.rate,
            channels: layout.channels,
            bit_depth: Some(layout.sample.bytes() as u8 * 8),
            bitrate_kbps: Some(
                (layout.frame_bytes() * 8 * u64::from(layout.rate) / 1000)
                    .try_into()
                    .unwrap_or(u32::MAX),
            ),
            duration_secs: Some(layout.frames as f64 / f64::from(layout.rate)),
            is_dsd: false,
            dsd_rate: None,
        };
        let mut stream = Self {
            file,
            layout,
            next: 0,
            bytes: Vec::new(),
            sound: Vec::new(),
            taken: 0,
        };
        stream.seek(Duration::ZERO)?;
        Ok((stream, info))
    }

    pub fn seek(&mut self, to: Duration) -> Result<()> {
        let frame = (to.as_secs_f64() * f64::from(self.layout.rate)).round() as u64;
        self.next = frame.min(self.layout.frames);
        let offset = self.next * self.layout.frame_bytes();
        self.file
            .seek(SeekFrom::Start(self.layout.start + offset))?;
        self.sound.clear();
        self.taken = 0;
        Ok(())
    }

    fn refill(&mut self) -> std::io::Result<()> {
        let frames = FRAMES.min(self.layout.frames - self.next);
        self.sound.clear();
        self.taken = 0;
        self.bytes
            .resize((frames * self.layout.frame_bytes()) as usize, 0);
        self.file.read_exact(&mut self.bytes)?;
        self.next += frames;
        let sample = self.layout.sample;
        for bytes in self.bytes.chunks_exact_mut(sample.bytes()) {
            if !self.layout.big_endian {
                bytes.reverse();
            }
            self.sound.push(sample.read(bytes));
        }
        Ok(())
    }

    /// Up to `limit` decoded samples, or none at the end.
    pub fn take(&mut self, limit: usize) -> &[f32] {
        if self.taken >= self.sound.len()
            && let Err(error) = self.refill()
        {
            log::warn!("Stopped reading a file early: {error}");
            self.sound.clear();
        }
        let start = self.taken;
        self.taken = self.sound.len().min(start + limit);
        &self.sound[start..self.taken]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_of_every_kind_reach_their_full_level() {
        let near = |value: f32, wanted: f32| assert!((value - wanted).abs() < 0.03, "{value}");
        near(Sample::Unsigned8.read(&[0]), -1.);
        near(Sample::Signed(1).read(&[0x80]), -1.);
        near(Sample::Signed(2).read(&[0x40, 0]), 0.5);
        near(Sample::Signed(3).read(&[0xc0, 0, 0]), -0.5);
        near(Sample::Signed(4).read(&[0x7f, 0xff, 0xff, 0xff]), 1.);
        near(Sample::Float32.read(&0.25_f32.to_be_bytes()), 0.25);
        near(Sample::Float64.read(&(-0.25_f64).to_be_bytes()), -0.25);
        near(Sample::MuLaw.read(&[0x80]), 1.);
        near(Sample::MuLaw.read(&[0x00]), -1.);
        near(Sample::MuLaw.read(&[0xff]), 0.);
        near(Sample::ALaw.read(&[0xaa]), 1.);
        near(Sample::ALaw.read(&[0x2a]), -1.);
        near(Sample::ALaw.read(&[0xd5]), 0.);
    }
}
