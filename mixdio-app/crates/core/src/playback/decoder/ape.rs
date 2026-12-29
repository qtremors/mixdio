// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Tracks in Monkey's Audio.

use super::*;

pub(super) struct ApeStream {
    decoder: ApeDecoder<BufReader<File>>,
    next_frame: u32,
    total_frames: u32,
    bits_per_sample: u16,
    channels: u16,
    sample_rate: u32,
    buf: Vec<f32>,
    pos: usize,
}

impl ApeStream {
    pub(super) fn open(path: &Path) -> Result<(Self, AudioStreamInfo)> {
        let file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        let file_size = file.metadata().map(|m| m.len()).unwrap_or(0);
        let decoder = ApeDecoder::new(BufReader::new(file))
            .map_err(|e| anyhow!("Cannot open APE {}: {e}", path.display()))?;
        let info = decoder.info().clone();
        let total_frames = decoder.total_frames();
        let duration = if info.sample_rate > 0 {
            Some(info.total_samples as f64 / info.sample_rate as f64)
        } else {
            None
        };
        let bitrate = duration
            .filter(|d| *d > 0.0)
            .map(|d| ((file_size as f64 * 8.0) / (d * 1000.0)) as u32);
        let stream_info = AudioStreamInfo {
            codec: "APE".into(),
            sample_rate: info.sample_rate,
            channels: info.channels,
            bit_depth: Some(info.bits_per_sample as u8),
            bitrate_kbps: bitrate,
            duration_secs: duration,
            is_dsd: false,
            dsd_rate: None,
        };
        Ok((
            Self {
                decoder,
                next_frame: 0,
                total_frames,
                bits_per_sample: info.bits_per_sample,
                channels: info.channels,
                sample_rate: info.sample_rate,
                buf: Vec::new(),
                pos: 0,
            },
            stream_info,
        ))
    }

    fn push_pcm_bytes(&mut self, bytes: &[u8]) {
        self.buf.clear();
        self.pos = 0;
        match self.bits_per_sample {
            8 => {
                self.buf.reserve(bytes.len());
                for &b in bytes {
                    self.buf.push((b as f32 - 128.0) / 128.0);
                }
            }
            16 => {
                self.buf.reserve(bytes.len() / 2);
                for chunk in bytes.as_chunks::<2>().0 {
                    let s = i16::from_le_bytes(*chunk);
                    self.buf.push(s as f32 / 32768.0);
                }
            }
            24 => {
                self.buf.reserve(bytes.len() / 3);
                for chunk in bytes.as_chunks::<3>().0 {
                    let raw =
                        (chunk[0] as i32) | ((chunk[1] as i32) << 8) | ((chunk[2] as i32) << 16);
                    let signed = (raw << 8) >> 8;
                    self.buf.push(signed as f32 / 8_388_608.0);
                }
            }
            32 => {
                self.buf.reserve(bytes.len() / 4);
                for chunk in bytes.as_chunks::<4>().0 {
                    let s = i32::from_le_bytes(*chunk);
                    self.buf.push(s as f32 / 2_147_483_648.0);
                }
            }
            _ => {}
        }
    }

    fn refill(&mut self) -> Result<bool> {
        if self.next_frame >= self.total_frames {
            return Ok(false);
        }
        let bytes = self
            .decoder
            .decode_frame(self.next_frame)
            .map_err(|e| anyhow!("APE decode error: {e}"))?;
        self.next_frame += 1;
        self.push_pcm_bytes(&bytes);
        Ok(!self.buf.is_empty())
    }

    pub(super) fn seek(&mut self, to: Duration) -> Result<()> {
        let target_block = (to.as_secs_f64() * self.sample_rate as f64).round() as u64;
        let seeked = self
            .decoder
            .seek(target_block)
            .map_err(|e| anyhow!("APE seek error: {e}"))?;
        self.next_frame = seeked.frame_index;
        self.buf.clear();
        self.pos = 0;
        if seeked.skip_samples > 0 && self.refill()? {
            let skip = (seeked.skip_samples as usize) * (self.channels as usize);
            self.pos = skip.min(self.buf.len());
        }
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
