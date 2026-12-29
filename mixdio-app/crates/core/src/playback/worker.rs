// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Decodes ahead of the device on a thread of its own.
//!
//! The track being decoded can be ahead of the one being heard, because a following track joins
//! the same buffer without a gap. Everything reported concerns the one being heard.

mod source;

use super::{
    effects::Effects,
    output::{AudioOutput, OutputMode, Sound},
    resampler::ResamplerQuality,
    *,
};
use anyhow::Result;
use source::{BLOCK, Leaving, Source, Target, is_changed};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// How long nothing plays before the device may rest. Short pauses resume without waking it.
const REST_AFTER: Duration = Duration::from_secs(3);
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
    device_errors: (Sender<String>, Receiver<String>),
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
            device_errors: mpsc::channel(),
            generation: 0,
            output: None,
            source: None,
            heard: None,
            handover: None,
            leaving: None,
            prepared: None,
            volume: 0.7,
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

    /// Stop when the system reports that the device is gone.
    fn check_device(&mut self) {
        while let Ok(message) = self.device_errors.1.try_recv() {
            let was_active = self.source.is_some();
            self.forget_track();
            self.output = None;
            if was_active {
                self.fail(
                    format!("Audio device error: {message}. Press Play to reconnect."),
                    true,
                );
            }
        }
    }

    fn forget_track(&mut self) {
        self.source = None;
        self.heard = None;
        self.handover = None;
        self.leaving = None;
        self.prepared = None;
    }

    fn rest_device(&mut self) {
        let playing = self.is_playing();
        let Some(out) = &mut self.output else {
            return;
        };
        if playing {
            self.silent_since = None;
            out.set_resting(false);
        } else if self.silent_since.get_or_insert_with(Instant::now).elapsed() >= REST_AFTER {
            out.set_resting(true);
        }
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
                self.volume = if volume.is_finite() {
                    volume.clamp(0., 1.)
                } else {
                    0.7
                };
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

    fn silence(&self) {
        if let Some(out) = &self.output {
            out.ring.clear(false);
            out.ring.set_paused(true);
        }
    }

    fn set_paused(&self, paused: bool) {
        if let Some(out) = &self.output {
            out.ring.set_paused(paused);
        }
    }

    fn apply_gain(&self) {
        if let Some(out) = &self.output {
            out.ring.set_gain(self.volume * self.fade);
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

    fn prepare(&mut self, track: Option<Track>) {
        self.prepared = None;
        let Some(mut track) = track else {
            return;
        };
        track.gain = safe_gain(track.gain);
        match Source::open(track) {
            Ok(source) => self.prepared = Some(source),
            // It fails again when it is its turn, which is early enough to say so.
            Err(error) => log::warn!("Could not prepare the next track: {error:#}"),
        }
    }

    fn target(&self) -> Target {
        let (rate, channels) = self
            .output
            .as_ref()
            .map_or((48_000, 2), |out| (out.info.sample_rate, out.info.channels));
        Target {
            rate,
            channels,
            speed: self.speed,
            quality: self.quality,
        }
    }

    /// Open the chosen device, unless it is open in a way that suits audio with this rate.
    fn open_device(&mut self, rate: u32, channels: u16) -> Result<()> {
        let rate = rate.max(44_100);
        let exclusive = self.mode == OutputMode::Exclusive;
        let suits = self.output.as_ref().is_some_and(|out| {
            let wanted_device = self
                .device
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .is_none_or(|name| out.info.device_name == name);
            let wanted_mode = if exclusive {
                out.info.exclusive_active || out.info.mode_label.contains("Fallback")
            } else {
                !out.info.exclusive_active
            };
            wanted_device && wanted_mode && (!exclusive || out.info.sample_rate == rate)
        });
        if suits {
            return Ok(());
        }
        // Two outputs cannot hold the same exclusive device.
        self.output = None;
        self.output = Some(AudioOutput::open(
            self.device.as_deref(),
            self.mode,
            rate,
            channels.clamp(1, 2),
            Sound {
                gain: self.volume * self.fade,
                effects: self.effects.clone(),
            },
            self.device_errors.0.clone(),
        )?);
        Ok(())
    }

    /// Continue the track being heard on another device.
    fn change_device(&mut self) {
        let paused = self.output.as_ref().is_some_and(|out| out.ring.is_paused());
        self.output = None;
        let Some(source) = &self.source else {
            return;
        };
        let (rate, channels) = (source.decoder.sample_rate(), source.decoder.channels());
        if let Err(error) = self.open_device(rate, channels) {
            self.forget_track();
            self.fail(format!("Cannot use this output: {error:#}"), true);
            return;
        }
        self.set_paused(paused);
        self.convert_again();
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

    fn advance(&mut self) {
        let Some(out) = &self.output else {
            return;
        };
        let mut played = out.ring.take_played_frames();
        let seconds = f64::from(self.speed) / f64::from(out.info.sample_rate.max(1));
        match &mut self.handover {
            Some(next) if played < next.frames => next.frames -= played,
            Some(next) => {
                played -= next.frames;
                self.begin_next();
            }
            None => {}
        }
        if let Some(heard) = &mut self.heard {
            heard.seconds += played as f64 * seconds;
        }
    }

    /// The following track is heard from now on.
    fn begin_next(&mut self) {
        let Some(next) = self.handover.take() else {
            return;
        };
        self.heard = Some(Heard {
            track: next.track.clone(),
            duration: next.duration,
            seconds: 0.,
        });
        if let Some(out) = &self.output {
            out.ring.reset_clip_counter();
        }
        self.send(AudioEvent::Advanced {
            generation: self.generation,
            track: next.track,
            duration: next.duration,
        });
        self.report_path();
    }

    fn fill(&mut self) {
        while let (Some(_), Some(out)) = (&self.source, &self.output) {
            let room = BLOCK * usize::from(out.info.channels);
            if out.ring.free_samples() < room {
                return;
            }
            if !self.fade_to_next() && self.source.as_ref().is_some_and(|source| source.ended) {
                self.leaving = None;
                if !self.join_next() {
                    return;
                }
            }
            let (Some(source), Some(out)) = (&mut self.source, &self.output) else {
                return;
            };
            let channels = out.info.channels;
            source.read(channels, &mut self.raw, &mut self.block);
            // Two tracks at once can be louder than either.
            out.ring
                .set_boosted(source.track.gain > 1. || self.leaving.is_some());
            if let Some(leaving) = &mut self.leaving
                && !leaving.mix(
                    &mut self.block,
                    channels,
                    &mut self.raw,
                    &mut self.leaving_block,
                )
            {
                self.leaving = None;
            }
            out.ring.push(&self.block);
        }
    }

    /// Begin the following track over the end of this one, once that is near enough. From then on
    /// it is the one that counts, and this one only fades away.
    fn fade_to_next(&mut self) -> bool {
        let target = self.target();
        let (Some(source), Some(out), Some(next)) = (&self.source, &self.output, &self.prepared)
        else {
            return false;
        };
        let wanted = next.track.crossfade;
        let suits = !wanted.is_zero()
            && !source.ended
            && self.handover.is_none()
            && self.leaving.is_none()
            // An exclusive device plays one rate at a time.
            && (self.mode != OutputMode::Exclusive
                || next.decoder.sample_rate() == target.rate);
        // A short track is not over before the one ahead of it.
        let longest = next.duration.map_or(wanted, |all| wanted.min(all / 2));
        let Some(length) = source
            .left(self.speed)
            .filter(|left| suits && *left <= longest && !left.is_zero())
        else {
            return false;
        };
        let frames = out.ring.waiting_frames();
        let (Some(mut next), Some(source)) = (self.prepared.take(), self.source.take()) else {
            return false;
        };
        if let Err(error) = next.convert_for(target) {
            self.source = Some(source);
            self.fail(format!("Next track could not be played: {error:#}"), false);
            return false;
        }
        self.leaving = Some(Leaving::new(
            source,
            (length.as_secs_f64() * f64::from(target.rate)) as u64,
        ));
        self.follow_with(next, frames);
        true
    }

    /// Decode `next` from now on. It is heard once the frames before it were played.
    fn follow_with(&mut self, next: Source, frames: u64) {
        self.handover = Some(Handover {
            frames,
            track: next.track.clone(),
            duration: next.duration,
        });
        self.source = Some(next);
    }

    /// Let the following track join the buffer behind the end of this one.
    fn join_next(&mut self) -> bool {
        let target = self.target();
        let (Some(source), Some(out)) = (&mut self.source, &self.output) else {
            return false;
        };
        let rate = |next: &Source| next.decoder.sample_rate();
        let joins = self.handover.is_none()
            && self.prepared.as_ref().is_some_and(|next| {
                // An exclusive device has to switch to the rate of the next track first.
                self.mode != OutputMode::Exclusive || rate(next) == target.rate
            });
        let next = if joins { self.prepared.take() } else { None };
        let Some(mut next) = next else {
            source.flush(&mut self.block);
            out.ring.push(&self.block);
            return false;
        };
        let continued = source
            .resampler
            .take_if(|resampler| resampler.accepts(rate(&next)));
        let mut frames = out.ring.waiting_frames();
        if let Some(resampler) = continued {
            // One filter runs through both tracks, so there is no seam between them.
            frames += resampler.waiting_frames();
            next.resampler = Some(resampler);
        } else {
            source.flush(&mut self.block);
            out.ring.push(&self.block);
            frames = out.ring.waiting_frames();
            if let Err(error) = next.convert_for(target) {
                self.fail(format!("Next track could not be played: {error:#}"), false);
                return false;
            }
        }
        self.follow_with(next, frames);
        true
    }

    /// End the track once all of it was heard.
    fn conclude(&mut self) {
        let drained = self.source.as_ref().is_some_and(|source| source.ended)
            && self
                .output
                .as_ref()
                .is_some_and(|out| out.ring.buffered_samples() == 0);
        if !drained {
            return;
        }
        self.begin_next();
        let Some(next) = self.prepared.take() else {
            self.forget_track();
            self.send(AudioEvent::Finished {
                generation: self.generation,
            });
            return;
        };
        // The device has to change its rate between these tracks.
        let (track, duration) = (next.track.clone(), next.duration);
        self.prepared = Some(next);
        match self.load(track.clone(), Duration::ZERO) {
            Ok(_) => {
                self.send(AudioEvent::Advanced {
                    generation: self.generation,
                    track,
                    duration,
                });
                self.report_path();
                self.fill();
            }
            Err(LoadError::Track(error) | LoadError::Output(error)) => {
                log::error!("Could not continue with the next track: {error:#}");
                self.forget_track();
                self.send(AudioEvent::Finished {
                    generation: self.generation,
                });
            }
        }
    }

    fn report_position(&mut self) {
        let (Some(heard), Some(out)) = (&self.heard, &self.output) else {
            return;
        };
        self.reported_position = Instant::now();
        let position = Duration::try_from_secs_f64(heard.seconds).unwrap_or_default();
        let _ = self.events.send_quietly(AudioEvent::Position {
            generation: self.generation,
            position: heard.duration.map_or(position, |all| position.min(all)),
            paused: out.ring.is_paused(),
        });
    }

    /// Describe how the track being heard reaches the device, if that changed.
    fn report_path(&mut self) {
        // The next track is described as soon as it is heard.
        let (Some(source), Some(out), None) = (&self.source, &self.output, &self.handover) else {
            return;
        };
        let path = self.signal_path(source, out);
        if path != self.reported_path {
            self.reported_path = path.clone();
            self.send(AudioEvent::SignalPath(path));
        }
    }

    fn signal_path(&self, source: &Source, out: &AudioOutput) -> SignalPath {
        let info = source.decoder.info();
        let resampled = source.resampler.is_some();
        let resampler = resampled.then(|| {
            let from = f64::from(info.sample_rate) / 1000.;
            let to = f64::from(out.info.sample_rate) / 1000.;
            let label = self.quality.short_label();
            if is_changed(self.speed) {
                format!("{label} ({from:.1} → {to:.1} kHz · {:.2}×)", self.speed)
            } else {
                format!("{label} ({from:.1} → {to:.1} kHz)")
            }
        });
        let mut dsp_stages = self.effects.active_stages();
        if info.is_dsd {
            let rate = f64::from(info.sample_rate) / 1000.;
            dsp_stages.insert(0, format!("64-bit FIR DSD→PCM ({rate:.1} kHz)"));
        }
        let bit_perfect = !info.is_dsd
            && self.leaving.is_none()
            && !resampled
            && info.channels == out.info.channels
            && (source.track.gain - 1.).abs() < 1e-4
            && self.volume * self.fade == 1.
            && self.effects.is_bit_perfect_bypass()
            && out.info.exclusive_active;
        SignalPath {
            source_codec: info.codec.clone(),
            source_sample_rate: info.sample_rate,
            source_bit_depth: info.bit_depth,
            source_channels: info.channels,
            source_bitrate_kbps: info.bitrate_kbps,
            is_dsd: info.is_dsd,
            dsd_rate: info.dsd_rate,
            replay_gain_db: source.track.replay_gain_db,
            dsp_stages,
            resampler,
            output_device: out.info.device_name.clone(),
            output_mode: out.info.mode_label.clone(),
            output_sample_rate: out.info.sample_rate,
            output_channels: out.info.channels,
            output_bit_depth: out.info.bit_depth,
            bit_perfect,
            exclusive: out.info.exclusive_active,
            clipped_samples: out.ring.clipped_samples(),
        }
    }
}
