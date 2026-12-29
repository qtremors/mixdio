// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What is playing, and the controls for it.

use super::state::{Changes, Shared, lock};
use crate::media::{Event, Track};
use mixdio_core::{settings::RepeatMode, signal::Sender};
use std::{collections::HashMap, time::Instant};
use zbus::{
    object_server::SignalEmitter,
    zvariant::{ObjectPath, Value},
};

const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

pub(super) struct Player {
    pub(super) state: Shared,
    pub(super) events: Sender<Event>,
}

/// D-Bus carries times as whole microseconds.
fn micros(seconds: f64) -> i64 {
    (seconds * 1_000_000.) as i64
}

fn seconds(micros: i64) -> f64 {
    micros as f64 / 1_000_000.
}

fn track_path(track: Option<&Track>) -> String {
    track.map_or_else(
        || NO_TRACK.into(),
        |track| {
            format!(
                "/io/github/qtremors/mixdio/track/{}",
                track.id.unsigned_abs()
            )
        },
    )
}

fn metadata(track: Option<&Track>) -> HashMap<String, Value<'static>> {
    let mut fields = HashMap::new();
    if let Ok(path) = ObjectPath::try_from(track_path(track)) {
        fields.insert("mpris:trackid".into(), Value::from(path));
    }
    let Some(track) = track else {
        return fields;
    };
    fields.insert("mpris:length".into(), micros(track.duration).into());
    let mut text = |name: &str, value: &str, list: bool| {
        if !value.is_empty() {
            let value = if list {
                Value::from(vec![value.to_owned()])
            } else {
                Value::from(value.to_owned())
            };
            fields.insert(name.into(), value);
        }
    };
    text("xesam:title", &track.title, false);
    text("xesam:artist", &track.artist, true);
    text("xesam:album", &track.album, false);
    text("xesam:albumArtist", &track.album_artist, true);
    text("xesam:genre", &track.genre, true);
    text(
        "mpris:artUrl",
        track.cover.as_deref().unwrap_or_default(),
        false,
    );
    if let Some(number) = track.number.and_then(|number| i32::try_from(number).ok()) {
        fields.insert("xesam:trackNumber".into(), number.into());
    }
    fields
}

impl Player {
    fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }

    pub(super) async fn announce(
        &self,
        change: Changes,
        emitter: &SignalEmitter<'_>,
    ) -> zbus::Result<()> {
        if change.track {
            self.metadata_changed(emitter).await?;
        }
        if change.status {
            self.playback_status_changed(emitter).await?;
        }
        if change.repeat {
            self.loop_status_changed(emitter).await?;
        }
        if change.shuffle {
            self.shuffle_changed(emitter).await?;
        }
        if change.volume {
            self.volume_changed(emitter).await?;
        }
        if change.speed {
            self.rate_changed(emitter).await?;
        }
        if change.can_go_next {
            self.can_go_next_changed(emitter).await?;
        }
        if change.jumped {
            Self::seeked(emitter, self.position()).await?;
        }
        Ok(())
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play(&self) {
        self.send(Event::Play);
    }

    fn pause(&self) {
        self.send(Event::Pause);
    }

    fn play_pause(&self) {
        self.send(Event::Toggle);
    }

    fn stop(&self) {
        self.send(Event::Stop);
    }

    fn next(&self) {
        self.send(Event::Next);
    }

    fn previous(&self) {
        self.send(Event::Previous);
    }

    fn seek(&self, offset: i64) {
        self.send(Event::SeekBy(seconds(offset)));
    }

    /// Requests for another track, or for a position outside this one, are out of date.
    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        let position = seconds(position);
        let valid = {
            let state = lock(&self.state);
            state.track.as_ref().is_some_and(|track| {
                track_id.as_str() == track_path(Some(track))
                    && (0. ..=track.duration).contains(&position)
            })
        };
        if valid {
            self.send(Event::SetPosition(position));
        }
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        let state = lock(&self.state);
        match (&state.track, state.playback.stopped, state.playback.playing) {
            (None, _, _) | (_, true, false) => "Stopped",
            (Some(_), _, true) => "Playing",
            (Some(_), false, false) => "Paused",
        }
    }

    #[zbus(property)]
    fn loop_status(&self) -> &str {
        match lock(&self.state).playback.repeat {
            RepeatMode::Off => "None",
            RepeatMode::All => "Playlist",
            RepeatMode::One => "Track",
        }
    }

    // Setters record the value at once, because it is announced as soon as they return.
    #[zbus(property)]
    fn set_loop_status(&self, status: String) {
        let repeat = match status.as_str() {
            "None" => RepeatMode::Off,
            "Playlist" => RepeatMode::All,
            "Track" => RepeatMode::One,
            _ => return,
        };
        lock(&self.state).playback.repeat = repeat;
        self.send(Event::SetRepeat(repeat));
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        lock(&self.state).playback.shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&self, shuffle: bool) {
        lock(&self.state).playback.shuffle = shuffle;
        self.send(Event::SetShuffle(shuffle));
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        let speed = lock(&self.state).playback.speed;
        if speed.is_finite() && speed > 0. {
            speed
        } else {
            1.
        }
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        0.5
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        2.0
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, Value<'static>> {
        metadata(lock(&self.state).track.as_ref())
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        lock(&self.state).playback.volume
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        if volume.is_finite() {
            let volume = volume.clamp(0., 1.);
            lock(&self.state).playback.volume = volume;
            self.send(Event::SetVolume(volume));
        }
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        micros(lock(&self.state).position(Instant::now()))
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        lock(&self.state).playback.can_go_next
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_leaves_out_what_is_unknown() {
        let track = Track {
            id: 7,
            title: "Night Drive".into(),
            duration: 100.,
            ..Track::default()
        };
        let fields = metadata(Some(&track));
        assert!(fields.contains_key("xesam:title") && fields.contains_key("mpris:trackid"));
        assert!(!fields.contains_key("xesam:album") && !fields.contains_key("mpris:artUrl"));
        assert_eq!(metadata(None).len(), 1);
        assert_eq!(track_path(None), NO_TRACK);
    }
}
