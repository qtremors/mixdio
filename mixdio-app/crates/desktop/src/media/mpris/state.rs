// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What the desktop is told, and which parts of it a change concerns.

use crate::media::{Playback, Track};
use std::{
    ops::BitOr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

/// Seconds between the expected and actual position that count as a jump.
const JUMP: f64 = 1.;

/// The parts of the state a change has to announce.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Changes {
    pub(super) track: bool,
    pub(super) status: bool,
    pub(super) repeat: bool,
    pub(super) shuffle: bool,
    pub(super) volume: bool,
    pub(super) speed: bool,
    pub(super) can_go_next: bool,
    pub(super) jumped: bool,
}

impl BitOr for Changes {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self {
            track: self.track | other.track,
            status: self.status | other.status,
            repeat: self.repeat | other.repeat,
            shuffle: self.shuffle | other.shuffle,
            volume: self.volume | other.volume,
            speed: self.speed | other.speed,
            can_go_next: self.can_go_next | other.can_go_next,
            jumped: self.jumped | other.jumped,
        }
    }
}

pub(super) struct State {
    pub(super) track: Option<Track>,
    pub(super) playback: Playback,
    /// When `playback` was current.
    pub(super) since: Instant,
}

impl State {
    pub(super) fn position(&self, now: Instant) -> f64 {
        let elapsed = if self.playback.playing {
            now.saturating_duration_since(self.since).as_secs_f64() * self.playback.speed
        } else {
            0.
        };
        let end = self.track.as_ref().map_or(0., |track| track.duration);
        (self.playback.position + elapsed).clamp(0., end.max(0.))
    }

    pub(super) fn set_playback(&mut self, playback: Playback, now: Instant) -> Changes {
        let old = self.playback;
        let speed_changed = old.speed != playback.speed;
        let jumped = self.track.is_some()
            && ((self.position(now) - playback.position).abs() > JUMP || speed_changed);
        self.playback = playback;
        self.since = now;
        Changes {
            track: false,
            status: old.playing != playback.playing || old.stopped != playback.stopped,
            repeat: old.repeat != playback.repeat,
            shuffle: old.shuffle != playback.shuffle,
            volume: old.volume != playback.volume,
            speed: speed_changed,
            can_go_next: old.can_go_next != playback.can_go_next,
            jumped,
        }
    }
}

pub(super) type Shared = Arc<Mutex<State>>;

pub(super) fn lock(state: &Shared) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn playing(position: f64) -> Playback {
        Playback {
            playing: true,
            position,
            speed: 2.,
            volume: 1.,
            ..Playback::default()
        }
    }

    fn state(now: Instant) -> State {
        State {
            track: Some(Track {
                id: 7,
                title: "Night Drive".into(),
                duration: 100.,
                ..Track::default()
            }),
            playback: playing(10.),
            since: now,
        }
    }

    #[test]
    fn position_advances_with_speed_and_stops_at_the_end() {
        let now = Instant::now();
        let mut state = state(now);
        assert_eq!(state.position(now + Duration::from_secs(5)), 20.);
        assert_eq!(state.position(now + Duration::from_secs(500)), 100.);
        state.playback.playing = false;
        assert_eq!(state.position(now + Duration::from_secs(5)), 10.);
    }

    #[test]
    fn steady_playback_announces_nothing_and_jumps_are_noticed() {
        let now = Instant::now();
        let mut state = state(now);
        let later = now + Duration::from_secs(5);
        assert_eq!(state.set_playback(playing(20.3), later), Changes::default());
        assert!(state.set_playback(playing(60.), later).jumped);
        let paused = Playback {
            playing: false,
            ..playing(60.)
        };
        assert_eq!(
            state.set_playback(paused, later),
            Changes {
                status: true,
                ..Changes::default()
            }
        );
        let stopped = Playback {
            stopped: true,
            ..paused
        };
        assert_eq!(
            state.set_playback(stopped, later),
            Changes {
                status: true,
                ..Changes::default()
            }
        );
        let faster = Playback {
            playing: true,
            stopped: false,
            speed: 1.5,
            ..stopped
        };
        assert_eq!(
            state.set_playback(faster, later),
            Changes {
                status: true,
                speed: true,
                jumped: true,
                ..Changes::default()
            }
        );
    }
}
