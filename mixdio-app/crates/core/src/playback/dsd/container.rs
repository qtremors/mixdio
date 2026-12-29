// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Reads what DSF and DSDIFF files say about their audio, and where it is.

use anyhow::{Context, Result, bail};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub(super) const DSD64_RATE: u32 = 2_822_400;
/// Files use blocks of 4 KiB. A much larger one is damage.
const MAX_BLOCK: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DsdFormat {
    Dsf,
    Dff,
}

#[derive(Clone, Debug)]
pub struct DsdInfo {
    pub format: DsdFormat,
    pub dsd_rate: u32,
    pub pcm_rate: u32,
    pub decimation: usize,
    pub channels: u16,
    pub total_dsd_samples_per_channel: u64,
    pub duration_secs: f64,
    pub data_offset: u64,
    pub data_bytes: u64,
    pub block_size_per_channel: usize,
    pub lsb_first: bool,
    pub id3_offset: Option<u64>,
    pub dff_artist: Option<String>,
    pub dff_title: Option<String>,
}

impl DsdInfo {
    pub fn dsd_label(&self) -> String {
        let mult = (self.dsd_rate + DSD64_RATE / 2) / DSD64_RATE;
        match mult {
            1 => "DSD64".into(),
            2 => "DSD128".into(),
            4 => "DSD256".into(),
            8 => "DSD512".into(),
            _ => format!("DSD ({:.2} MHz)", self.dsd_rate as f64 / 1_000_000.),
        }
    }
}

fn read_u32_le(r: &mut impl Read) -> Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64_le(r: &mut impl Read) -> Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_u16_be(r: &mut impl Read) -> Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_be_bytes(b))
}

fn read_u32_be(r: &mut impl Read) -> Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_be_bytes(b))
}

fn read_u64_be(r: &mut impl Read) -> Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_be_bytes(b))
}

fn choose_decimation(dsd_rate: u32) -> (usize, u32) {
    // Target 88.2 kHz for DSD64, 176.4 kHz for DSD128/256/512 so high-res detail is preserved.
    let target = if dsd_rate <= DSD64_RATE + 100_000 {
        88_200
    } else {
        176_400
    };
    let mut dec = (dsd_rate / target).max(8) as usize;
    // Decimation must be a multiple of 8 (1 DSD byte = 8 bits) for fast byte-table FIR.
    dec = (dec / 8).max(1) * 8;
    let pcm_rate = (dsd_rate as usize / dec).max(44_100) as u32;
    (dec, pcm_rate)
}

pub fn probe_dsd(path: &Path) -> Result<DsdInfo> {
    let mut file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)?;
    file.seek(SeekFrom::Start(0))?;
    match &magic {
        b"DSD " => parse_dsf(&mut file),
        b"FRM8" => parse_dff(&mut file),
        _ => bail!("Not a valid DSF or DSDIFF file: {}", path.display()),
    }
}

fn parse_dsf(file: &mut File) -> Result<DsdInfo> {
    let file_len = file.metadata()?.len();
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)?;
    if &magic != b"DSD " {
        bail!("Invalid DSF header");
    }
    let dsd_chunk_size = read_u64_le(file)?;
    let _total_size = read_u64_le(file)?;
    let id3_ptr = read_u64_le(file)?;
    if dsd_chunk_size > 28 {
        file.seek(SeekFrom::Start(dsd_chunk_size))?;
    }

    // fmt chunk
    file.read_exact(&mut magic)?;
    if &magic != b"fmt " {
        bail!("Missing DSF fmt chunk");
    }
    let fmt_size = read_u64_le(file)?;
    let fmt_start = file.stream_position()? - 12;
    let _format_version = read_u32_le(file)?;
    let format_id = read_u32_le(file)?;
    if format_id != 0 {
        bail!("Unsupported DSF format id {format_id} (expected raw DSD)");
    }
    let _channel_type = read_u32_le(file)?;
    let channels = read_u32_le(file)?;
    if channels == 0 || channels > 8 {
        bail!("Unsupported DSF channel count {channels}");
    }
    let dsd_rate = read_u32_le(file)?;
    let bits_per_sample = read_u32_le(file)?;
    let sample_count = read_u64_le(file)?;
    let block_size = read_u32_le(file)? as usize;
    let _reserved = read_u32_le(file)?;
    if dsd_rate < 1_000_000 || block_size == 0 || block_size > MAX_BLOCK {
        bail!("Invalid DSF stream parameters");
    }

    // Seek to data chunk
    file.seek(SeekFrom::Start(fmt_start.saturating_add(fmt_size)))?;
    file.read_exact(&mut magic)?;
    if &magic != b"data" {
        bail!("Missing DSF data chunk");
    }
    let data_chunk_size = read_u64_le(file)?;
    let data_offset = file.stream_position()?;
    let data_bytes = data_chunk_size
        .saturating_sub(12)
        .min(file_len.saturating_sub(data_offset));
    // An incomplete file ends where it ends.
    let sample_count = sample_count.min(data_bytes / u64::from(channels) * 8);
    let (decimation, pcm_rate) = choose_decimation(dsd_rate);
    let duration_secs = sample_count as f64 / dsd_rate as f64;
    let id3_offset = (id3_ptr > data_offset && id3_ptr < file_len).then_some(id3_ptr);

    Ok(DsdInfo {
        format: DsdFormat::Dsf,
        dsd_rate,
        pcm_rate,
        decimation,
        channels: channels as u16,
        total_dsd_samples_per_channel: sample_count,
        duration_secs,
        data_offset,
        data_bytes,
        block_size_per_channel: block_size,
        lsb_first: bits_per_sample == 1,
        id3_offset,
        dff_artist: None,
        dff_title: None,
    })
}

fn parse_dff(file: &mut File) -> Result<DsdInfo> {
    let file_len = file.metadata()?.len();
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)?;
    if &magic != b"FRM8" {
        bail!("Invalid DSDIFF header");
    }
    let form_size = read_u64_be(file)?;
    let form_end = form_size.saturating_add(12).min(file_len);
    file.read_exact(&mut magic)?;
    if &magic != b"DSD " {
        bail!("Unsupported DSDIFF form type");
    }

    let mut dsd_rate = 0u32;
    let mut channels = 0u16;
    let mut data_offset = 0u64;
    let mut data_bytes = 0u64;
    let mut dff_artist = None;
    let mut dff_title = None;
    let mut id3_offset = None;

    while file.stream_position()? + 12 <= form_end {
        let mut id = [0u8; 4];
        if file.read_exact(&mut id).is_err() {
            break;
        }
        let size = read_u64_be(file)?;
        let chunk_data = file.stream_position()?;
        let next = chunk_data.saturating_add(size).saturating_add(size & 1);
        match &id {
            b"PROP" => {
                let mut prop_type = [0u8; 4];
                file.read_exact(&mut prop_type)?;
                if &prop_type == b"SND " {
                    let prop_end = chunk_data.saturating_add(size).min(form_end);
                    while file.stream_position()? + 12 <= prop_end {
                        let mut sub_id = [0u8; 4];
                        if file.read_exact(&mut sub_id).is_err() {
                            break;
                        }
                        let sub_size = read_u64_be(file)?;
                        let sub_data = file.stream_position()?;
                        let sub_next = sub_data
                            .saturating_add(sub_size)
                            .saturating_add(sub_size & 1);
                        match &sub_id {
                            b"FS  " if sub_size >= 4 => dsd_rate = read_u32_be(file)?,
                            b"CHNL" if sub_size >= 2 => channels = read_u16_be(file)?,
                            b"CMPR" if sub_size >= 4 => {
                                let mut cmpr = [0u8; 4];
                                file.read_exact(&mut cmpr)?;
                                if &cmpr != b"DSD " {
                                    bail!(
                                        "DST-compressed DSDIFF is not supported (only uncompressed DSD)"
                                    );
                                }
                            }
                            _ => {}
                        }
                        file.seek(SeekFrom::Start(sub_next.min(prop_end)))?;
                    }
                }
            }
            b"DSD " => {
                data_offset = chunk_data;
                data_bytes = size.min(file_len.saturating_sub(chunk_data));
            }
            b"DIIN" => {
                let diin_end = chunk_data.saturating_add(size).min(form_end);
                while file.stream_position()? + 12 <= diin_end {
                    let mut sub_id = [0u8; 4];
                    if file.read_exact(&mut sub_id).is_err() {
                        break;
                    }
                    let sub_size = read_u64_be(file)?;
                    let sub_data = file.stream_position()?;
                    let sub_next = sub_data
                        .saturating_add(sub_size)
                        .saturating_add(sub_size & 1);
                    if matches!(&sub_id, b"DIAR" | b"DITI") && sub_size >= 4 {
                        let text_len = read_u32_be(file)? as usize;
                        let mut buf = vec![0u8; text_len.min(sub_size as usize - 4)];
                        if file.read_exact(&mut buf).is_ok() {
                            let text = String::from_utf8_lossy(&buf).trim().to_owned();
                            if !text.is_empty() {
                                if &sub_id == b"DIAR" {
                                    dff_artist = Some(text);
                                } else {
                                    dff_title = Some(text);
                                }
                            }
                        }
                    }
                    file.seek(SeekFrom::Start(sub_next.min(diin_end)))?;
                }
            }
            b"ID3 " => {
                id3_offset = Some(chunk_data);
            }
            _ => {}
        }
        if next >= form_end || next <= chunk_data {
            break;
        }
        file.seek(SeekFrom::Start(next))?;
    }

    if dsd_rate < 1_000_000 || channels == 0 || channels > 8 || data_offset == 0 {
        bail!("Incomplete DSDIFF audio properties");
    }
    let total_dsd_samples_per_channel = (data_bytes / u64::from(channels)) * 8;
    let (decimation, pcm_rate) = choose_decimation(dsd_rate);
    let duration_secs = total_dsd_samples_per_channel as f64 / dsd_rate as f64;

    Ok(DsdInfo {
        format: DsdFormat::Dff,
        dsd_rate,
        pcm_rate,
        decimation,
        channels,
        total_dsd_samples_per_channel,
        duration_secs,
        data_offset,
        data_bytes,
        block_size_per_channel: 1,
        lsb_first: false,
        id3_offset,
        dff_artist,
        dff_title,
    })
}

/// Read embedded ID3v2 tag bytes from a DSF/DFF file if present.
pub fn read_dsd_id3_bytes(path: &Path, info: &DsdInfo) -> Option<Vec<u8>> {
    let offset = info.id3_offset?;
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if offset >= len {
        return None;
    }
    let max_len = (len - offset).min(16 * 1024 * 1024) as usize;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = vec![0u8; max_len];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}
