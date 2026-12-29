// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Playing through the system's own sound output, which other apps can use at the same time.

use super::{
    super::ring::RingQueue, ActiveOutputInfo, AudioOutput, OutputMode, Sound, StreamHandle,
    devices::find,
};
use anyhow::{Context, Result, anyhow};
use cpal::{
    FromSample, I24, SampleFormat, SizedSample, Stream, StreamConfig, SupportedStreamConfig,
    traits::{DeviceTrait, StreamTrait},
};
use std::sync::{Arc, mpsc};

fn select_config(
    device: &cpal::Device,
    mode: OutputMode,
    desired_rate: u32,
    desired_channels: u16,
) -> Result<(SupportedStreamConfig, bool)> {
    let default_cfg = device
        .default_output_config()
        .context("Audio device has no default output configuration")?;

    if mode == OutputMode::Exclusive
        && let Ok(ranges) = device.supported_output_configs()
    {
        let mut best: Option<SupportedStreamConfig> = None;
        for range in ranges {
            if range.min_sample_rate() <= desired_rate
                && range.max_sample_rate() >= desired_rate
                && range.channels() == desired_channels
            {
                let candidate = range.with_sample_rate(desired_rate);
                let rank = format_rank(candidate.sample_format());
                let known = best
                    .as_ref()
                    .map_or(0, |best| format_rank(best.sample_format()));
                if rank > known {
                    best = Some(candidate);
                }
            }
        }
        if let Some(matched) = best {
            return Ok((matched, true));
        }
    }
    Ok((default_cfg, false))
}

/// How well a format keeps the sound. Those that `open` cannot write have no rank.
fn format_rank(format: SampleFormat) -> u8 {
    match format {
        SampleFormat::F32 => 5,
        SampleFormat::I32 => 4,
        SampleFormat::I24 => 3,
        SampleFormat::I16 => 2,
        SampleFormat::U8 => 1,
        _ => 0,
    }
}

/// A busy system can starve the device for a moment. The stream recovers from that by itself, so
/// only other errors stop playback.
fn ends_stream(error: &cpal::StreamError) -> bool {
    !matches!(error, cpal::StreamError::BufferUnderrun)
}

/// Turn a sample into what a device takes. Full scale itself is just outside of what integers can
/// hold, and would come out as its opposite.
fn convert<T: FromSample<f32>>(sample: f32) -> T {
    const LOUDEST: f32 = 1. - f32::EPSILON / 2.;
    T::from_sample_(sample.clamp(-1., LOUDEST))
}

const CHUNK_SAMPLES: usize = 512;

fn chunk_len(channels: usize) -> usize {
    let channels = channels.max(1);
    (CHUNK_SAMPLES / channels).max(1) * channels
}

fn pull_converting<T: FromSample<f32>>(ring: &RingQueue, channels: usize, data: &mut [T]) {
    let step = chunk_len(channels);
    let mut stack = [0.0f32; CHUNK_SAMPLES];
    let mut heap = Vec::new();
    let scratch: &mut [f32] = if step <= stack.len() {
        &mut stack[..step]
    } else {
        heap.resize(step, 0.0);
        &mut heap
    };
    for chunk in data.chunks_mut(step) {
        let samples = &mut scratch[..chunk.len()];
        ring.pull_f32(samples);
        for (to, sample) in chunk.iter_mut().zip(samples) {
            *to = convert(*sample);
        }
    }
}

/// Only raw ALSA hardware drivers bypass software mixing/resampling on Linux.
fn is_direct_hardware_driver(driver: Option<&str>) -> bool {
    driver.is_some_and(|id| id.starts_with("hw:"))
}

/// A stream for a device that takes another kind of samples than those in the ring.
fn converting<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    ring: Arc<RingQueue>,
    failed: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<Stream> {
    let channels = usize::from(config.channels.max(1));
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _| pull_converting(&ring, channels, data),
        failed,
        None,
    )?;
    Ok(stream)
}

pub(super) fn open(
    preferred_device: Option<&str>,
    mode: OutputMode,
    fallback: bool,
    desired_rate: u32,
    desired_channels: u16,
    sound: Sound,
) -> Result<AudioOutput> {
    let (device, device_name) = find(preferred_device)?;
    let (supported, direct_rate) = select_config(&device, mode, desired_rate, desired_channels)?;
    let sample_rate = supported.sample_rate();
    let channels = supported.channels();
    let sample_format = supported.sample_format();
    let bit_depth = sample_format.bits_per_sample() as u8;
    let config: StreamConfig = supported.into();
    let ring = Arc::new(sound.ring(channels, sample_rate));
    let pull_ring = ring.clone();
    let (err_tx, failures) = mpsc::channel();
    let failed = move |error: cpal::StreamError| {
        if ends_stream(&error) {
            let _ = err_tx.send(error.to_string());
        }
    };
    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            &config,
            move |data: &mut [f32], _| pull_ring.pull_f32(data),
            failed,
            None,
        )?,
        SampleFormat::I32 => converting::<i32>(&device, &config, pull_ring, failed)?,
        SampleFormat::I24 => converting::<I24>(&device, &config, pull_ring, failed)?,
        SampleFormat::I16 => converting::<i16>(&device, &config, pull_ring, failed)?,
        SampleFormat::U8 => converting::<u8>(&device, &config, pull_ring, failed)?,
        other => {
            return Err(anyhow!("Unsupported audio output sample format: {other:?}"));
        }
    };
    stream.play()?;

    let direct_hw = !fallback
        && mode == OutputMode::Exclusive
        && direct_rate
        && device
            .description()
            .ok()
            .is_some_and(|desc| is_direct_hardware_driver(desc.driver()));

    let mode_label = if direct_hw {
        "Direct Native Rate".into()
    } else if fallback {
        "Shared (Fallback)".into()
    } else if mode == OutputMode::Exclusive {
        if direct_rate {
            "Shared (Native Rate)".into()
        } else {
            "Shared (Fallback)".into()
        }
    } else {
        "Shared".into()
    };

    Ok(AudioOutput {
        stream: StreamHandle::Cpal(stream),
        resting: false,
        failures,
        ring,
        info: ActiveOutputInfo {
            device_name,
            mode_label,
            exclusive_active: direct_hw,
            sample_rate,
            channels,
            bit_depth,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::effects::Effects;
    use super::*;

    #[test]
    fn a_starved_device_does_not_stop_playback() {
        assert!(!ends_stream(&cpal::StreamError::BufferUnderrun));
        assert!(ends_stream(&cpal::StreamError::DeviceNotAvailable));
        assert!(ends_stream(&cpal::StreamError::StreamInvalidated));
    }

    #[test]
    fn full_scale_stays_full_scale_in_every_format() {
        assert_eq!(convert::<I24>(1.).inner(), 8_388_607);
        assert_eq!(convert::<I24>(-1.).inner(), -8_388_608);
        assert_eq!(convert::<I24>(0.).inner(), 0);
        assert_eq!(convert::<i16>(1.), i16::MAX);
        assert_eq!(convert::<i16>(-2.), i16::MIN);
        assert!(convert::<i32>(1.) > i32::MAX / 100 * 99);
        assert_eq!((convert::<u8>(0.), convert::<u8>(1.)), (128, 255));
    }

    #[test]
    fn only_formats_that_can_be_written_are_chosen() {
        assert!(format_rank(SampleFormat::I24) > format_rank(SampleFormat::I16));
        assert_eq!(format_rank(SampleFormat::U64), 0);
    }

    #[test]
    fn converting_keeps_5_1_and_wide_channel_frames_aligned() {
        assert_eq!(chunk_len(6), 510);
        assert_eq!(chunk_len(6) % 6, 0);
        assert_eq!(chunk_len(600), 600);

        let ring = RingQueue::new(6, 48_000, 1.0, Effects::default());
        let frame = [0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6];
        let input: Vec<f32> = (0..120).flat_map(|_| frame).collect();
        assert_eq!(ring.push(&input), input.len());

        let mut out = vec![0i16; input.len()];
        pull_converting(&ring, 6, &mut out);
        let expected: Vec<i16> = frame.iter().map(|&s| convert::<i16>(s)).collect();
        for (idx, got) in out.as_chunks::<6>().0.iter().enumerate() {
            assert_eq!(
                got.as_slice(),
                expected.as_slice(),
                "channel drift at frame {idx}"
            );
        }

        // More than 512 channels must not panic.
        let wide = RingQueue::new(600, 48_000, 1.0, Effects::default());
        let wide_in = vec![0.25f32; 600];
        assert_eq!(wide.push(&wide_in), 600);
        let mut wide_out = vec![0i16; 600];
        pull_converting(&wide, 600, &mut wide_out);
        assert!(wide_out.iter().all(|&s| s == convert::<i16>(0.25)));
    }

    #[test]
    fn direct_hardware_driver_detection() {
        assert!(is_direct_hardware_driver(Some("hw:CARD=DAC,DEV=0")));
        assert!(!is_direct_hardware_driver(Some("default")));
        assert!(!is_direct_hardware_driver(Some("pipewire")));
        assert!(!is_direct_hardware_driver(Some("plughw:CARD=DAC,DEV=0")));
        assert!(!is_direct_hardware_driver(None));
    }
}
