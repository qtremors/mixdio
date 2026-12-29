// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Decodes ahead of the device on a thread of its own.
//!
//! The track being decoded can be ahead of the one being heard, because a following track joins
//! the same buffer without a gap. Everything reported concerns the one being heard.

mod device;
mod following;
mod report;
mod source;

use super::{
    effects::Effects,
    output::{AudioOutput, OutputMode},
    resampler::ResamplerQuality,
    watch::DeviceWatch,
    *,
};
use crate::settings::Preferences;
use anyhow::Result;
use source::{Leaving, Source};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// How long nothing plays before the device may rest. Short pauses resume without waking it.
const REST_AFTER: Duration = Duration::from_secs(3);
/// A device that fails again this soon will not get better by opening it once more.
const FAILS_AGAIN: Duration = Duration::from_secs(10);
/// How often the buffer is topped up, which leaves most of it as a reserve for a busy system.
const TOP_UP: Duration = Duration::from_millis(100);
/// Closest together that positions and warnings about clipping are reported.
const POSITION_EVERY: Duration = Duration::from_millis(40);
const CLIPPING_EVERY: Duration = Duration::from_secs(1);

/// The track being heard.
struct Heard {
    track: Track,
    duration: Option<Duration>,
    seconds: f64,
}

/// A following track that is already buffered behind the one being heard.
struct Handover {
    /// Frames to play before it begins.
    frames: u64,
    track: Track,
    duration: Option<Duration>,
}

/// What is to blame when a track cannot start.
enum LoadError {
    Track(anyhow::Error),
    Output(anyhow::Error),
}

fn why_unplayable(path: &Path, error: &anyhow::Error) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy();
    if path.exists() {
        format!("Cannot play {name}: {error:#}")
    } else {
        format!("Cannot find {name}. It was moved, or its drive is not connected.")
    }
}

fn safe_gain(gain: f32) -> f32 {
    if gain.is_finite() && gain > 0. {
        gain.clamp(0.001, 4.)
    } else {
        1.
    }
}

fn same_audio_path(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

/// Whether both play the same part of the same file.
fn same_audio(a: &Track, b: &Track) -> bool {
    same_audio_path(&a.path, &b.path)
        && a.segment_start == b.segment_start
        && a.segment_end == b.segment_end
}

struct Player {
    events: signal::Sender<AudioEvent>,
    watch: DeviceWatch,
    device_failed: Option<Instant>,
    generation: u64,

    output: Option<AudioOutput>,
    source: Option<Source>,
    heard: Option<Heard>,
    handover: Option<Handover>,
    /// The track before, while it fades out.
    leaving: Option<Leaving>,
    /// The following track, opened and waiting for the end of this one.
    prepared: Option<Source>,

    volume: f32,
    fade: f32,
    speed: f32,
    effects: Effects,
    device: Option<String>,
    mode: OutputMode,
    quality: ResamplerQuality,

    raw: Vec<f32>,
    block: Vec<f32>,
    leaving_block: Vec<f32>,
    reported_path: SignalPath,
    reported_position: Instant,
    reported_clipping: Instant,
    silent_since: Option<Instant>,
}

pub(super) fn run(commands: Receiver<AudioCommand>, events: signal::Sender<AudioEvent>) {
    let mut player = Player::new(events);
    loop {
        let command = match player.patience() {
            Some(patience) => match commands.recv_timeout(patience) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            // Without a running device, only a command changes anything.
            None => match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            },
        };
        player.check_device();
        if let Some(command) = command {
            player.handle(command);
        }
        player.rest_device();
        player.play();
    }
}

impl Player {
    fn new(events: signal::Sender<AudioEvent>) -> Self {
        let now = Instant::now();
        Self {
            events,
            watch: DeviceWatch::new(),
            device_failed: None,
            generation: 0,
            output: None,
            source: None,
            heard: None,
            handover: None,
            leaving: None,
            prepared: None,
            volume: Preferences::default().volume,
            fade: 1.,
            speed: 1.,
            effects: Effects::default(),
            device: None,
            mode: OutputMode::Shared,
            quality: ResamplerQuality::default(),
            raw: Vec::new(),
            block: Vec::new(),
            leaving_block: Vec::new(),
            reported_path: SignalPath::default(),
            reported_position: now,
            reported_clipping: now,
            silent_since: None,
        }
    }

    fn send(&self, event: AudioEvent) {
        let _ = self.events.send(event);
    }

    fn fail(&self, message: String, fatal: bool) {
        self.send(AudioEvent::Error {
            generation: self.generation,
            message,
            fatal,
        });
    }

    fn is_playing(&self) -> bool {
        self.source.is_some()
            && self
                .output
                .as_ref()
                .is_some_and(|out| !out.ring.is_paused())
    }

    /// How long to wait for a command before there is something else to do.
    fn patience(&self) -> Option<Duration> {
        let out = self.output.as_ref()?;
        if !self.is_playing() {
            // Then only the device needs a look, until it rests.
            return (!out.is_resting()).then_some(Duration::from_secs(1));
        }
        // Be on time for the next track and for the end.
        let next = match (&self.handover, &self.source) {
            (Some(handover), _) => Some(handover.frames),
            (None, Some(source)) if source.ended => Some(out.ring.waiting_frames()),
            _ => None,
        };
        let until = next.map_or(TOP_UP, |frames| {
            Duration::from_secs_f64(frames as f64 / f64::from(out.info.sample_rate))
        });
        Some(until.clamp(Duration::from_millis(5), TOP_UP))
    }

    fn forget_track(&mut self) {
        self.source = None;
        self.heard = None;
        self.handover = None;
        self.leaving = None;
        self.prepared = None;
    }

    fn handle(&mut self, command: AudioCommand) {
        match command {
            AudioCommand::Load {
                generation,
                mut track,
                start,
            } => {
                self.generation = generation;
                track.gain = safe_gain(track.gain);
                let (song_id, path) = (track.song_id, track.path.clone());
                match self.load(track, start) {
                    Ok(duration) => {
                        self.send(AudioEvent::Loaded {
                            song_id,
                            generation,
                            duration,
                        });
                        self.report_path();
                    }
                    Err(error) => {
                        self.forget_track();
                        if let Some(out) = &self.output {
                            out.ring.clear(false);
                        }
                        match error {
                            LoadError::Track(error) => self.send(AudioEvent::Unplayable {
                                generation,
                                reason: why_unplayable(&path, &error),
                            }),
                            LoadError::Output(error) => {
                                self.fail(format!("Cannot use this output: {error:#}"), true);
                            }
                        }
                    }
                }
            }
            AudioCommand::PrepareNext { generation, track } => {
                if generation == self.generation {
                    self.prepare(track);
                }
            }
            AudioCommand::Effects(effects) => {
                self.effects = effects.sanitized();
                if let Some(out) = &self.output {
                    out.ring.set_effects(self.effects.clone());
                }
                self.report_path();
            }
            AudioCommand::OutputConfig {
                device,
                mode,
                resampler,
            } => {
                let device_changed = self.device != device || self.mode != mode;
                let quality_changed = self.quality != resampler;
                self.device = device;
                self.mode = mode;
                self.quality = resampler;
                if device_changed {
                    self.change_device();
                } else if quality_changed {
                    self.convert_again();
                }
            }
            AudioCommand::Speed(speed) => {
                let speed = if speed.is_finite() {
                    speed.clamp(0.5, 2.0)
                } else {
                    1.0
                };
                if speed != self.speed {
                    self.speed = speed;
                    self.convert_again();
                }
            }
            AudioCommand::TrackGain {
                song_id,
                gain,
                replay_gain_db,
            } => {
                let gain = safe_gain(gain);
                if let Some(heard) = &mut self.heard
                    && heard.track.song_id == song_id
                    && heard.track.gain != gain
                {
                    heard.track.gain = gain;
                    heard.track.replay_gain_db = replay_gain_db;
                    if self.handover.is_none()
                        && let Some(source) = &mut self.source
                    {
                        source.track = heard.track.clone();
                    }
                    // What is buffered still has the old loudness.
                    self.convert_again();
                }
            }
            AudioCommand::Pause => self.set_paused(true),
            AudioCommand::Resume => self.set_paused(false),
            AudioCommand::Seek(position) => {
                if let Err(error) = self.seek(position) {
                    self.fail(format!("Cannot seek this track: {error:#}"), false);
                } else {
                    self.report_position();
                }
            }
            AudioCommand::Volume(volume) => {
                if volume.is_finite() {
                    self.volume = volume.clamp(0., 1.);
                }
                self.apply_gain();
                self.report_path();
            }
            AudioCommand::Fade(fade) => {
                self.fade = if fade.is_finite() {
                    fade.clamp(0., 1.)
                } else {
                    1.
                };
                self.apply_gain();
            }
            AudioCommand::Stop => {
                self.forget_track();
                self.silence();
            }
            AudioCommand::Release(done) => {
                self.forget_track();
                self.output = None;
                let _ = done.send(());
            }
            AudioCommand::ReleaseForEdit { path, ack } => {
                let holds = |track: &Track| same_audio_path(&track.path, &path);
                let released = self.source.as_ref().is_some_and(|s| holds(&s.track))
                    || self.heard.as_ref().is_some_and(|heard| holds(&heard.track))
                    || self
                        .leaving
                        .as_ref()
                        .is_some_and(|l| holds(&l.source.track));
                if released {
                    self.forget_track();
                    self.silence();
                } else if self.prepared.as_ref().is_some_and(|s| holds(&s.track)) {
                    self.prepared = None;
                }
                let _ = ack.send(());
                self.send(AudioEvent::EditReady {
                    generation: self.generation,
                    released,
                });
            }
        }
    }

    fn load(&mut self, track: Track, start: Duration) -> Result<Option<Duration>, LoadError> {
        // The next track is usually open already.
        let prepared = self
            .prepared
            .take()
            .filter(|next| start.is_zero() && same_audio(&next.track, &track));
        self.forget_track();
        let mut source = match prepared {
            Some(mut source) => {
                source.track = track;
                source
            }
            None => Source::open(track).map_err(LoadError::Track)?,
        };
        if !start.is_zero() {
            source.seek(start).map_err(LoadError::Track)?;
        }
        self.open_device(source.decoder.sample_rate(), source.decoder.channels())
            .map_err(LoadError::Output)?;
        source
            .convert_for(self.target())
            .map_err(LoadError::Track)?;
        if let Some(out) = &self.output {
            out.ring.clear(!start.is_zero());
            out.ring.set_paused(false);
            out.ring.reset_clip_counter();
        }
        let duration = source.duration;
        self.heard = Some(Heard {
            track: source.track.clone(),
            duration,
            seconds: start.as_secs_f64(),
        });
        self.source = Some(source);
        Ok(duration)
    }

    /// Start over from what is being heard, with the current speed, quality, and device.
    fn convert_again(&mut self) {
        let Some(heard) = &self.heard else {
            return;
        };
        let position = Duration::try_from_secs_f64(heard.seconds).unwrap_or_default();
        if let Err(error) = self.seek(position) {
            self.fail(format!("Cannot continue this track: {error:#}"), false);
        }
        let target = self.target();
        if let Some(source) = &mut self.source
            && let Err(error) = source.convert_for(target)
        {
            self.fail(format!("Cannot convert this track: {error:#}"), false);
        }
        self.report_path();
    }

    fn seek(&mut self, position: Duration) -> Result<()> {
        let Some(heard) = &mut self.heard else {
            return Ok(());
        };
        self.leaving = None;
        if self.handover.is_some() {
            // The next track is being decoded already, so return to this one.
            let mut source = Source::open(heard.track.clone())?;
            source.seek(position)?;
            self.handover = None;
            // It is needed again when this one ends.
            self.prepared = self.source.replace(source).and_then(|mut next| {
                next.resampler = None;
                next.seek(Duration::ZERO).is_ok().then_some(next)
            });
            let target = self.target();
            if let Some(source) = &mut self.source {
                source.convert_for(target)?;
            }
        } else if let Some(source) = &mut self.source {
            source.seek(position)?;
        }
        if let Some(out) = &self.output {
            out.ring.clear(true);
        }
        if let Some(heard) = &mut self.heard {
            heard.seconds = position.as_secs_f64();
        }
        Ok(())
    }

    /// Follow what the device played, and keep it supplied.
    fn play(&mut self) {
        if self.source.is_none() {
            return;
        }
        self.advance();
        if self.is_playing() {
            self.fill();
            self.conclude();
        }
        if self.reported_position.elapsed() >= POSITION_EVERY {
            self.report_position();
        }
        if self.reported_clipping.elapsed() >= CLIPPING_EVERY {
            self.reported_clipping = Instant::now();
            self.report_path();
        }
    }
}
