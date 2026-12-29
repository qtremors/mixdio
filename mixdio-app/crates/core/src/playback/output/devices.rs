// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The audio devices there are, and which of them music belongs on.

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub min_rate: u32,
    pub max_rate: u32,
    pub max_channels: u16,
}

impl OutputDeviceInfo {
    /// Readable capability summary. Software outputs such as PulseAudio report sentinel limits
    /// because they convert anything, so those read as flexible instead of as huge numbers.
    pub fn summary(&self) -> String {
        const LOWEST_REAL_RATE: u32 = 4_000;
        const HIGHEST_REAL_RATE: u32 = 1_536_000;
        const MOST_REAL_CHANNELS: u16 = 64;
        let rates = if self.max_rate > HIGHEST_REAL_RATE {
            "Any sample rate".to_owned()
        } else if self.min_rate < LOWEST_REAL_RATE {
            format!("Up to {:.1} kHz", f64::from(self.max_rate) / 1000.)
        } else if self.min_rate == self.max_rate {
            format!("{:.1} kHz", f64::from(self.max_rate) / 1000.)
        } else {
            format!(
                "{:.1} – {:.1} kHz",
                f64::from(self.min_rate) / 1000.,
                f64::from(self.max_rate) / 1000.
            )
        };
        if self.max_channels > MOST_REAL_CHANNELS {
            rates
        } else {
            format!("{rates} · up to {} ch", self.max_channels)
        }
    }
}

/// ALSA lists conversion plugins and a silent sink beside real outputs. They are not places music
/// can usefully play to.
fn is_utility_device(driver: Option<&str>) -> bool {
    driver.is_some_and(|id| {
        matches!(
            id.split(':').next().unwrap_or_default(),
            "null"
                | "lavrate"
                | "samplerate"
                | "speexrate"
                | "speex"
                | "upmix"
                | "vdownmix"
                | "oss"
                | "usbstream"
        )
    })
}

/// Enumerate all available local audio output devices.
pub fn list_output_devices() -> Vec<OutputDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|d| d.description().ok().map(|desc| desc.name().to_owned()));
    let mut out: Vec<OutputDeviceInfo> = Vec::new();
    let Ok(devices) = host.output_devices() else {
        return out;
    };
    for dev in devices {
        let Ok(desc) = dev.description() else {
            continue;
        };
        let name = desc.name().to_owned();
        // Devices are chosen by name and the first match wins, so later duplicates are unreachable.
        if is_utility_device(desc.driver()) || out.iter().any(|known| known.name == name) {
            continue;
        }
        let is_default = default_name.as_deref() == Some(name.as_str());
        let mut min_rate = u32::MAX;
        let mut max_rate = 0u32;
        let mut max_channels = 2u16;
        if let Ok(configs) = dev.supported_output_configs() {
            for c in configs {
                min_rate = min_rate.min(c.min_sample_rate());
                max_rate = max_rate.max(c.max_sample_rate());
                max_channels = max_channels.max(c.channels());
            }
        }
        if min_rate == u32::MAX {
            if let Ok(def) = dev.default_output_config() {
                min_rate = def.sample_rate();
                max_rate = def.sample_rate();
                max_channels = def.channels();
            } else {
                min_rate = 44_100;
                max_rate = 48_000;
            }
        }
        out.push(OutputDeviceInfo {
            name,
            is_default,
            min_rate,
            max_rate,
            max_channels,
        });
    }
    out.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// How the open output compares with the devices there are now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    /// It is the one to play to.
    Right,
    /// It is still there, but music belongs on another one now.
    Elsewhere,
    Gone,
}

/// Compare the open output with the preferred one, or with the default one of the system.
pub fn standing(open: &str, preferred: Option<&str>) -> Standing {
    let wanted = find(preferred).map(|(_, name)| name).ok();
    compare(open, wanted.as_deref(), || {
        cpal::default_host()
            .output_devices()
            .into_iter()
            .flatten()
            .filter_map(|device| Some(device.description().ok()?.name().to_owned()))
            .collect()
    })
}

fn compare(open: &str, wanted: Option<&str>, present: impl FnOnce() -> Vec<String>) -> Standing {
    if wanted == Some(open) {
        Standing::Right
    } else if present().iter().any(|name| name == open) {
        Standing::Elsewhere
    } else {
        Standing::Gone
    }
}

pub(super) fn find(preferred_device: Option<&str>) -> Result<(cpal::Device, String)> {
    let host = cpal::default_host();
    if let Some(wanted) = preferred_device.filter(|s| !s.trim().is_empty())
        && let Ok(devices) = host.output_devices()
    {
        for dev in devices {
            if let Ok(desc) = dev.description()
                && desc.name() == wanted
            {
                return Ok((dev, wanted.to_owned()));
            }
        }
    }
    let dev = host
        .default_output_device()
        .context("No audio output device available")?;
    let name = dev
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_else(|_| "System Default".into());
    Ok((dev, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_is_compared_with_the_devices_there_are() {
        let present = || vec!["Speakers".to_owned(), "Headphones".to_owned()];
        let headphones = |wanted| compare("Headphones", wanted, present);
        assert_eq!(headphones(Some("Headphones")), Standing::Right);
        assert_eq!(headphones(Some("Speakers")), Standing::Elsewhere);
        assert_eq!(compare("DAC", Some("Speakers"), present), Standing::Gone);
        assert_eq!(compare("DAC", None, Vec::new), Standing::Gone);
        // The default output of some systems is not listed under its own name.
        assert_eq!(
            compare("Default", Some("Default"), Vec::new),
            Standing::Right
        );
    }

    fn device(min_rate: u32, max_rate: u32, max_channels: u16) -> OutputDeviceInfo {
        OutputDeviceInfo {
            name: "Device".into(),
            is_default: false,
            min_rate,
            max_rate,
            max_channels,
        }
    }

    #[test]
    fn summaries_never_show_sentinel_limits() {
        assert_eq!(
            device(44_100, 192_000, 2).summary(),
            "44.1 – 192.0 kHz · up to 2 ch"
        );
        assert_eq!(device(48_000, 48_000, 8).summary(), "48.0 kHz · up to 8 ch");
        assert_eq!(
            device(1, u32::MAX, 32).summary(),
            "Any sample rate · up to 32 ch"
        );
        assert_eq!(
            device(1, 384_000, 32).summary(),
            "Up to 384.0 kHz · up to 32 ch"
        );
        assert_eq!(device(4_000, u32::MAX, 10_000).summary(), "Any sample rate");
    }

    #[test]
    fn conversion_plugins_are_not_outputs() {
        for id in ["null", "samplerate", "usbstream:CARD=PCH"] {
            assert!(is_utility_device(Some(id)), "{id}");
        }
        for id in ["default", "pipewire", "hw:CARD=PCH,DEV=0", "jack"] {
            assert!(!is_utility_device(Some(id)), "{id}");
        }
        assert!(!is_utility_device(None));
    }
}
