// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The open audio output: a device that asks for samples, shared with other apps or not.

mod devices;
#[cfg(windows)]
mod exclusive;
mod shared;

pub use devices::{OutputDeviceInfo, Standing, list_output_devices, standing};

use super::{effects::Effects, ring::RingQueue};
use anyhow::Result;
use cpal::{Stream, traits::StreamTrait};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc::Receiver};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputMode {
    #[default]
    Shared,
    Exclusive,
}

impl OutputMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shared => "Shared",
            Self::Exclusive => "Exclusive",
        }
    }
}

/// What a newly opened device starts with.
#[derive(Clone)]
pub struct Sound {
    pub gain: f32,
    pub effects: Effects,
}

impl Sound {
    fn ring(self, channels: u16, rate: u32) -> RingQueue {
        RingQueue::new(channels, rate, self.gain, self.effects)
    }
}

#[derive(Clone, Debug)]
pub struct ActiveOutputInfo {
    pub device_name: String,
    pub mode_label: String,
    pub exclusive_active: bool,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u8,
}

enum StreamHandle {
    Cpal(Stream),
    #[cfg(windows)]
    WasapiExclusive {
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    },
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Self::WasapiExclusive { stop, thread } = self {
            stop.store(true, Ordering::Relaxed);
            if let Some(handle) = thread.take() {
                let _ = handle.join();
            }
        }
    }
}

pub struct AudioOutput {
    stream: StreamHandle,
    resting: bool,
    failures: Receiver<String>,
    pub ring: Arc<RingQueue>,
    pub info: ActiveOutputInfo,
}

impl AudioOutput {
    /// What went wrong with the device since the last call.
    pub fn failure(&self) -> Option<String> {
        self.failures.try_iter().last()
    }

    pub fn is_resting(&self) -> bool {
        self.resting
    }

    /// Let the device stop asking for audio while there is none, or start it again. Devices that
    /// cannot pause keep receiving silence.
    pub fn set_resting(&mut self, resting: bool) -> Result<()> {
        if self.resting == resting {
            return Ok(());
        }
        match &self.stream {
            StreamHandle::Cpal(stream) if resting => {
                if let Err(error) = stream.pause() {
                    log::debug!("Could not pause idle output stream: {error}");
                }
                self.resting = true;
                Ok(())
            }
            StreamHandle::Cpal(stream) => {
                stream.play()?;
                self.resting = false;
                Ok(())
            }
            #[cfg(windows)]
            StreamHandle::WasapiExclusive { .. } => {
                self.resting = resting;
                Ok(())
            }
        }
    }

    pub fn open(
        preferred_device: Option<&str>,
        mode: OutputMode,
        desired_rate: u32,
        desired_channels: u16,
        sound: Sound,
    ) -> Result<Self> {
        #[cfg(windows)]
        if mode == OutputMode::Exclusive {
            match exclusive::open(
                preferred_device,
                desired_rate,
                desired_channels,
                sound.clone(),
            ) {
                Ok(output) => return Ok(output),
                Err(error) => log::warn!("Sharing the output instead: {error:#}"),
            }
            return shared::open(
                preferred_device,
                OutputMode::Shared,
                true,
                desired_rate,
                desired_channels,
                sound,
            );
        }

        shared::open(
            preferred_device,
            mode,
            false,
            desired_rate,
            desired_channels,
            sound,
        )
    }
}
