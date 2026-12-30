// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The audio devices to choose from. Asking all of them what they can do takes a while, so it
//! happens on a thread of its own, and only when the list is about to be shown.

use super::*;
use audio::output::{OutputDeviceInfo, list_output_devices};

pub(super) struct Devices {
    list: Vec<OutputDeviceInfo>,
    /// The list is being made.
    looking: bool,
    /// It was made at least once.
    known: bool,
    found: signal::Sender<Vec<OutputDeviceInfo>>,
    finds: mpsc::Receiver<Vec<OutputDeviceInfo>>,
}

impl Devices {
    pub fn new(signal: &Signal) -> Self {
        let (found, finds) = signal.channel();
        Self {
            list: Vec::new(),
            looking: false,
            known: false,
            found,
            finds,
        }
    }

    pub fn list(&self) -> &[OutputDeviceInfo] {
        &self.list
    }

    pub fn looking(&self) -> bool {
        self.looking
    }

    /// Look which devices there are now. Until that is known, the list stays as it was.
    pub fn look(&mut self) {
        if self.looking {
            return;
        }
        let found = self.found.clone();
        let thread = std::thread::Builder::new().name("mixdio-devices".into());
        let started = thread.spawn(move || {
            let _ = found.send(list_output_devices());
        });
        self.looking = started.is_ok();
    }

    /// Take in what was found. Returns whether there was something.
    pub fn receive(&mut self) -> bool {
        let Some(list) = self.finds.try_iter().last() else {
            return false;
        };
        self.list = list;
        self.known = true;
        self.looking = false;
        true
    }

    /// Whether a device that was chosen is not there at the moment.
    pub fn lacks(&self, name: &str) -> bool {
        self.known && !self.list.iter().any(|device| device.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn devices_are_only_missed_once_they_were_looked_for() {
        let mut devices = Devices::new(&Signal::default());
        assert!(!devices.lacks("DAC"));
        assert!(!devices.receive());
        let dac = OutputDeviceInfo {
            name: "DAC".into(),
            is_default: false,
            min_rate: 44_100,
            max_rate: 192_000,
            max_channels: 2,
        };
        devices.looking = true;
        let _ = devices.found.send(vec![dac]);
        assert!(devices.receive() && !devices.looking());
        assert!(!devices.lacks("DAC"));
        assert!(devices.lacks("Headphones"));
    }
}
