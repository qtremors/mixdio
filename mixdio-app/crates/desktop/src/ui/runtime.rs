// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! How the interface works together with the other threads.

mod audio_events;
mod clock;
mod desktop;
mod library_events;
mod startup;

pub(in crate::ui) use startup::Arrival;

use super::*;

impl MusicApp {
    pub(in crate::ui) fn send_library(&mut self, command: LibraryCommand) {
        if self.library.commands.send(command).is_err() {
            self.status = "Library worker stopped. Restart the app.".into();
            self.status_error = Some(self.status.clone());
        }
    }

    pub(in crate::ui) fn send_audio(&mut self, command: AudioCommand) {
        if self.audio.commands.send(command).is_err() {
            self.status = "Audio worker stopped. Restart the app.".into();
            self.status_error = Some(self.status.clone());
            self.is_playing = false;
        }
    }
}

impl Drop for MusicApp {
    fn drop(&mut self) {
        if let Some(placement) = &self.placement
            && let Err(error) = placement.save(&self.paths.data)
        {
            log::warn!("Could not remember the window: {error}");
        }
        if !self.initialized {
            return;
        }
        self.library.cancel.store(true, Ordering::Relaxed);
        self.track_finished();
        let session = self.queue.state(self.position);
        let preferences = self.preferences.clone();
        let (ack_tx, ack_rx) = mpsc::channel();
        let sent = self
            .library
            .commands
            .send(LibraryCommand::Shutdown {
                session: session.clone(),
                preferences: preferences.clone(),
                ack: ack_tx,
            })
            .is_ok();
        if sent {
            match ack_rx.recv_timeout(Duration::from_secs(2)) {
                Ok(Ok(())) => return,
                Ok(Err(error)) => {
                    log::error!("Could not save playback state at shutdown: {error}");
                    return;
                }
                Err(_) => {}
            }
        }
        // Fallback if the worker already stopped or timed out.
        let result = mixdio_core::library::Library::open(&self.paths.database)
            .and_then(|mut library| library.save_shutdown_state(&session, &preferences));
        if let Err(error) = result {
            log::error!("Could not save playback state at shutdown: {error:#}");
        }
    }
}
