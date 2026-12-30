// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The MPRIS D-Bus interface used by Linux desktops, media keys, and `playerctl`.
//!
//! The interface answers from shared state, and its thread sleeps until something the desktop is
//! told about changes. Clients work out the position themselves, so it is only announced when it
//! jumps.

mod player;
mod state;

use super::{Event, Playback, Track};
use gpui_kit::Window;
use mixdio_core::signal::{Sender, Signal};
use player::Player;
use state::{Changes, Shared, State, lock};
use std::{
    ops::BitOr,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver},
    },
    time::Instant,
};
use zbus::blocking::connection::Builder;

const BUS_NAME: &str = "org.mpris.MediaPlayer2.mixdio";
const PATH: &str = "/org/mpris/MediaPlayer2";
pub struct Controls {
    state: Shared,
    changes: mpsc::Sender<Changes>,
}

pub fn open(_: &Window, signal: &Signal) -> (Option<Controls>, Receiver<Event>) {
    let (events, event_rx) = signal.channel();
    let (changes, change_rx) = mpsc::channel();
    let state = Arc::new(Mutex::new(State {
        track: None,
        playback: Playback {
            stopped: true,
            speed: 1.,
            ..Playback::default()
        },
        since: Instant::now(),
    }));
    let shared = state.clone();
    let spawned = std::thread::Builder::new()
        .name("mixdio-media".into())
        .spawn(move || {
            if let Err(error) = serve(&shared, &events, &change_rx) {
                log::info!("Desktop media controls unavailable: {error}");
            }
        });
    let controls = spawned.is_ok().then_some(Controls { state, changes });
    (controls, event_rx)
}

impl Controls {
    pub fn set_track(&mut self, track: Option<Track>) {
        lock(&self.state).track = track;
        self.announce(Changes {
            track: true,
            status: true,
            ..Changes::default()
        });
    }

    /// Record the state, waking the desktop only for what it is told about. Safe to call often.
    pub fn set_playback(&mut self, playback: Playback) {
        let changes = lock(&self.state).set_playback(playback, Instant::now());
        if changes != Changes::default() {
            self.announce(changes);
        }
    }

    fn announce(&self, changes: Changes) {
        // Without a session bus nothing listens, which is not an error.
        let _ = self.changes.send(changes);
    }
}

fn serve(state: &Shared, events: &Sender<Event>, changes: &Receiver<Changes>) -> zbus::Result<()> {
    let connect = |name: &str| {
        Builder::session()?
            .serve_at(
                PATH,
                Root {
                    events: events.clone(),
                },
            )?
            .serve_at(
                PATH,
                Player {
                    state: state.clone(),
                    events: events.clone(),
                },
            )?
            .name(name)?
            .build()
    };
    let connection = match connect(BUS_NAME) {
        Err(zbus::Error::NameTaken) => {
            connect(&format!("{BUS_NAME}.instance{}", std::process::id()))?
        }
        other => other?,
    };
    let player = connection.object_server().interface::<_, Player>(PATH)?;
    while let Ok(first) = changes.recv() {
        let change = changes.try_iter().fold(first, BitOr::bitor);
        zbus::block_on(player.get().announce(change, player.signal_emitter()))?;
    }
    Ok(())
}

struct Root {
    events: Sender<Event>,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        let _ = self.events.send(Event::Raise);
    }

    fn quit(&self) {
        let _ = self.events.send(Event::Quit);
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Mixdio"
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "mixdio"
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}
