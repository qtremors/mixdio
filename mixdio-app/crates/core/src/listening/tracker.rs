// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Decides what counts as a play.

/// Shorter encounters, such as skipping through a queue, are not worth remembering.
const MINIMUM_SECONDS: f64 = 5.;
/// Playback positions arrive several times a second, so a larger step is a seek.
const LARGEST_STEP: f64 = 3.;
/// Long tracks count as played after this much listening, even before the halfway point.
const LONG_TRACK_SECONDS: f64 = 240.;

/// One period of listening to one track.
#[derive(Clone, Debug, PartialEq)]
pub struct Listen {
    pub song_id: i64,
    /// Unix time when the track started.
    pub started_at: i64,
    /// Seconds of the track actually heard, excluding parts skipped by seeking.
    pub seconds: f64,
    /// Whether enough was heard to count as a play.
    pub counted: bool,
}

/// Follows playback of the current track and decides when it counts as played: after half of it,
/// or four minutes, whichever comes first.
#[derive(Debug, Default)]
pub struct Tracker {
    current: Option<Listen>,
    duration: f64,
    position: f64,
}

impl Tracker {
    /// Begin a track, returning what was heard of the previous one.
    pub fn start(
        &mut self,
        song_id: i64,
        duration: f64,
        position: f64,
        now: i64,
    ) -> Option<Listen> {
        if position > LARGEST_STEP
            && self
                .current
                .as_ref()
                .is_some_and(|current| current.song_id == song_id)
        {
            // The same track reloaded partway, such as after changing the output device.
            self.position = position;
            return None;
        }
        let finished = self.finish();
        self.current = Some(Listen {
            song_id,
            started_at: now,
            seconds: 0.,
            counted: false,
        });
        self.duration = duration;
        self.position = position;
        finished
    }

    /// Follow the playback position. Returns the track the moment it counts as played.
    pub fn advance(&mut self, position: f64) -> Option<i64> {
        let step = position - self.position;
        self.position = position;
        let current = self.current.as_mut()?;
        if !(step > 0. && step <= LARGEST_STEP) {
            return None;
        }
        current.seconds += step;
        let needed = if self.duration > 0. {
            (self.duration / 2.).min(LONG_TRACK_SECONDS)
        } else {
            30.
        };
        if current.counted || current.seconds < needed {
            return None;
        }
        current.counted = true;
        Some(current.song_id)
    }

    /// End the current track. Returns nothing if it was barely heard.
    pub fn finish(&mut self) -> Option<Listen> {
        self.current
            .take()
            .filter(|listen| listen.counted || listen.seconds >= MINIMUM_SECONDS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(tracker: &mut Tracker, from: f64, to: f64) -> Option<i64> {
        let mut counted = None;
        let mut position = from;
        while position < to {
            position = (position + 0.5).min(to);
            counted = counted.or(tracker.advance(position));
        }
        counted
    }

    #[test]
    fn half_a_track_counts_once_and_seeking_does_not() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.start(7, 100., 0., 1_000), None);
        assert_eq!(play(&mut tracker, 0., 30.), None);
        // Jumping ahead is not listening.
        assert_eq!(tracker.advance(90.), None);
        assert_eq!(play(&mut tracker, 90., 100.), None);
        assert_eq!(tracker.advance(10.), None);
        assert_eq!(play(&mut tracker, 10., 25.), Some(7));
        assert_eq!(play(&mut tracker, 25., 60.), None);
        let listen = tracker.finish().unwrap();
        assert!(listen.counted);
        assert_eq!(listen.started_at, 1_000);
        assert!((listen.seconds - 90.).abs() < 1e-6, "{}", listen.seconds);
        assert_eq!(tracker.finish(), None);
    }

    #[test]
    fn long_tracks_count_after_four_minutes_and_brief_ones_are_forgotten() {
        let mut tracker = Tracker::default();
        tracker.start(1, 3_600., 0., 0);
        assert_eq!(play(&mut tracker, 0., 239.), None);
        assert_eq!(play(&mut tracker, 239., 241.), Some(1));
        tracker.start(2, 200., 0., 0);
        play(&mut tracker, 0., 3.);
        assert_eq!(tracker.start(3, 200., 0., 0), None);
        play(&mut tracker, 0., 20.);
        let skipped = tracker.finish().unwrap();
        assert!(!skipped.counted && skipped.song_id == 3);
    }

    #[test]
    fn reloading_partway_continues_the_same_listen() {
        let mut tracker = Tracker::default();
        tracker.start(1, 100., 0., 5);
        play(&mut tracker, 0., 40.);
        assert_eq!(tracker.start(1, 100., 40., 60), None);
        assert_eq!(play(&mut tracker, 40., 55.), Some(1));
        // Starting over is a new listen.
        let first = tracker.start(1, 100., 0., 90).unwrap();
        assert_eq!((first.started_at, first.counted), (5, true));
    }
}
