// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Notices when outputs come and go, and when another one becomes the default. An open stream
//! stays with its device on Windows, so playback has to move by itself. Elsewhere the sound
//! system moves it.

#[cfg(windows)]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Reports changes for as long as it exists.
pub(super) struct DeviceWatch {
    #[cfg(windows)]
    changed: Arc<AtomicBool>,
    #[cfg(windows)]
    _registration: Option<wasapi::DeviceEventRegistration>,
}

#[cfg(not(windows))]
impl DeviceWatch {
    pub fn new() -> Self {
        Self {}
    }

    pub fn has_changed(&self) -> bool {
        false
    }
}

#[cfg(windows)]
impl DeviceWatch {
    pub fn new() -> Self {
        let changed = Arc::new(AtomicBool::new(false));
        let registration = register(&changed);
        if let Err(error) = &registration {
            log::warn!("Changes of the output will not be noticed: {error}");
        }
        Self {
            changed,
            _registration: registration.ok(),
        }
    }

    /// Whether anything changed since the last call.
    pub fn has_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

#[cfg(windows)]
fn register(
    changed: &Arc<AtomicBool>,
) -> Result<wasapi::DeviceEventRegistration, wasapi::WasapiError> {
    use wasapi::{DeviceEnumerator, DeviceEventCallbacks, DeviceState, Direction, Role};

    let _ = wasapi::initialize_mta();
    // These run on a thread of the system, which must not have to wait.
    let mut callbacks = DeviceEventCallbacks::new();
    let mark = changed.clone();
    callbacks.set_default_device_callback(move |direction, role, _| {
        if direction == Direction::Render && role == Role::Console {
            mark.store(true, Ordering::Relaxed);
        }
    });
    let mark = changed.clone();
    callbacks.set_device_state_callback(move |_, state| {
        // The device that was chosen may be back. One that is gone reports that by itself.
        if state == DeviceState::Active {
            mark.store(true, Ordering::Relaxed);
        }
    });
    DeviceEnumerator::new()?.register_notification_callback(callbacks)
}
