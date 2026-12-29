// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Playing through a Windows device that no other app can use meanwhile.

use super::{ActiveOutputInfo, AudioOutput, Sound, StreamHandle};
use crate::playback::exclusive::ExclusiveStream;
use anyhow::{Context, Result};
use std::sync::{Arc, atomic::AtomicBool, mpsc};

pub(super) fn open(
    preferred_device: Option<&str>,
    desired_rate: u32,
    desired_channels: u16,
    sound: Sound,
) -> Result<AudioOutput> {
    let ring = Arc::new(sound.ring(desired_channels, desired_rate));
    let stop = Arc::new(AtomicBool::new(false));
    let wanted = preferred_device
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned);
    let (pull_ring, stop_flag) = (ring.clone(), stop.clone());
    let (opened, opening) = mpsc::channel();
    let (errors, failures) = mpsc::channel();
    // The device's objects belong to the thread that made them, so it does everything.
    let thread = std::thread::Builder::new()
        .name("mixdio-wasapi-excl".into())
        .spawn(move || {
            match ExclusiveStream::open(wanted.as_deref(), desired_rate, desired_channels) {
                Ok(stream) => {
                    let _ = opened.send(Ok((stream.device_name.clone(), stream.bit_depth)));
                    if let Err(error) =
                        stream.run(&stop_flag, |samples| pull_ring.pull_f32(samples))
                    {
                        let _ = errors.send(format!("{error:#}"));
                    }
                }
                Err(error) => {
                    let _ = opened.send(Err(error));
                }
            }
        })
        .context("Cannot spawn WASAPI exclusive thread")?;
    let (device_name, bit_depth) = opening.recv().context("WASAPI exclusive thread ended")??;

    Ok(AudioOutput {
        stream: StreamHandle::WasapiExclusive {
            stop,
            thread: Some(thread),
        },
        resting: false,
        failures,
        ring,
        info: ActiveOutputInfo {
            device_name,
            mode_label: "WASAPI Exclusive".into(),
            exclusive_active: true,
            sample_rate: desired_rate,
            channels: desired_channels,
            bit_depth,
        },
    })
}
