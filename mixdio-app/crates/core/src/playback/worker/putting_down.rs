// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Closing a file that is replaced, and reading on where that left off.

use super::{
    super::{Track, resampler::SincResampler},
    Player, same_audio_path,
    source::Source,
};
use anyhow::Result;
use std::{
    path::Path,
    sync::mpsc::{Receiver, Sender},
    time::Duration,
};

/// Replacing a file is quick, because the new one is complete by then.
const PATIENCE: Duration = Duration::from_secs(3);

/// A track whose file is closed for a moment.
struct PutDown {
    track: Track,
    duration: Option<Duration>,
    resampler: Option<SincResampler>,
    ended: bool,
    position: Duration,
}

impl PutDown {
    fn new(source: Source) -> Self {
        Self {
            position: source.decoder.position(),
            track: source.track,
            duration: source.duration,
            resampler: source.resampler,
            ended: source.ended,
        }
    }

    fn pick_up(self) -> Result<Source> {
        let mut source = Source::open(self.track)?;
        if !self.ended && !self.position.is_zero() {
            source.decoder.seek(self.position)?;
        }
        source.duration = self.duration;
        source.resampler = self.resampler;
        source.ended = self.ended;
        Ok(source)
    }
}

impl Player {
    /// Close a file, say whether it was open, and wait until it was replaced.
    pub(super) fn put_down(&mut self, path: &Path, closed: &Sender<bool>, returned: &Receiver<()>) {
        let holds = |source: &mut Source| same_audio_path(&source.track.path, path);
        let current = self.source.take_if(holds).map(PutDown::new);
        let next = self.prepared.take_if(holds).map(PutDown::new);
        // One that is fading out already just ends.
        let leaving = self.leaving.take_if(|leaving| holds(&mut leaving.source));
        let held = current.is_some() || next.is_some() || leaving.is_some();
        drop(leaving);
        // If nobody waits for the answer any more, read on at once.
        if closed.send(held).is_ok() && held {
            let _ = returned.recv_timeout(PATIENCE);
        }
        if !path.exists() {
            // The file was removed (e.g. moved to trash) while put down; stop cleanly without
            // emitting a spurious fatal playback error.
            if current.is_some() {
                self.forget_track();
                self.silence();
            }
            return;
        }
        match next.map(PutDown::pick_up).transpose() {
            Ok(None) => {}
            Ok(next) => self.prepared = next,
            Err(error) => log::warn!("Could not open the next track again: {error:#}"),
        }
        match current.map(PutDown::pick_up).transpose() {
            Ok(None) => {}
            Ok(current) => self.source = current,
            Err(error) => {
                self.forget_track();
                self.silence();
                self.fail(format!("Cannot continue this track: {error:#}"), true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::source::Target, *};
    use crate::{
        playback::{AudioCommand, AudioEvent, holding::Holder, resampler::ResamplerQuality},
        signal::Signal,
    };
    use std::{path::PathBuf, sync::mpsc};

    fn source(path: PathBuf) -> Source {
        let mut source = Source::open(Track {
            song_id: 1,
            path,
            gain: 1.,
            replay_gain_db: None,
            segment_start: Duration::ZERO,
            segment_end: None,
            crossfade: Duration::ZERO,
            token: 0,
        })
        .unwrap();
        source
            .convert_for(Target {
                rate: 48_000,
                channels: 2,
                speed: 1.,
                quality: ResamplerQuality::High,
            })
            .unwrap();
        source
    }

    fn read(source: &mut Source, blocks: usize) -> Vec<f32> {
        let (mut raw, mut out, mut all) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..blocks {
            source.read(2, &mut raw, &mut out);
            all.extend_from_slice(&out);
        }
        all
    }

    #[test]
    fn a_file_replaced_while_it_plays_reads_on_without_a_seam() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tone.flac");
        let tone = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.flac");
        std::fs::copy(tone, &path).unwrap();
        let whole = read(&mut source(path.clone()), 8);

        let mut player = Player::new(Signal::default().channel().0);
        let mut playing = source(path.clone());
        let mut heard = read(&mut playing, 3);
        player.source = Some(playing);
        player.prepared = Some(source(path.clone()));

        let (commands, inbox) = mpsc::channel();
        let holder = Holder::new(commands);
        let new = folder.path().join("new.flac");
        std::fs::copy(tone, &new).unwrap();
        let (from, to) = (new.clone(), path.clone());
        let work = std::thread::spawn(move || {
            let mut tries = 0;
            holder.work_on(&to, || {
                tries += 1;
                // As on a drive that refuses this while the file is open.
                if tries == 1 {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
                std::fs::rename(&from, &to)
            })
        });
        let Ok(AudioCommand::PutDown {
            path: wanted,
            closed,
            returned,
        }) = inbox.recv()
        else {
            panic!("expected a file to put down");
        };
        player.put_down(&wanted, &closed, &returned);
        work.join().unwrap().unwrap();
        assert!(!new.exists());
        assert!(player.prepared.is_some());

        heard.extend(read(player.source.as_mut().unwrap(), 5));
        assert!(whole.iter().any(|sample| sample.abs() > 0.01));
        assert_eq!(heard.len(), whole.len());
        let same = |(a, b): (&f32, &f32)| (a - b).abs() < 1e-6;
        assert!(heard.iter().zip(&whole).all(same));

        let (closed, held) = mpsc::channel();
        let (_done, returned) = mpsc::channel();
        player.put_down(Path::new("other.flac"), &closed, &returned);
        assert_eq!(held.recv(), Ok(false));
        assert!(player.source.is_some());
    }

    #[test]
    fn ended_source_and_deleted_file_are_handled_gracefully_by_put_down() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tone.flac");
        let tone = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.flac");
        std::fs::copy(tone, &path).unwrap();

        // 1. Ended source should pick up cleanly without attempting an EOF seek.
        let mut ended = source(path.clone());
        let (mut raw, mut out) = (Vec::new(), Vec::new());
        while !ended.ended {
            ended.read(2, &mut raw, &mut out);
        }
        let picked = PutDown::new(ended).pick_up().unwrap();
        assert!(picked.ended);
        // Windows does not delete a file that is open.
        drop(picked);

        // 2. Deleted file during put_down must stop cleanly without emitting a fatal error.
        let (tx, rx) = Signal::default().channel();
        let mut player = Player::new(tx);
        player.source = Some(source(path.clone()));
        let (closed, held) = mpsc::channel();
        let (done, returned) = mpsc::channel();
        let file_to_delete = path.clone();
        let deleter = std::thread::spawn(move || {
            assert_eq!(held.recv(), Ok(true));
            std::fs::remove_file(&file_to_delete).unwrap();
            drop(done);
        });
        player.put_down(&path, &closed, &returned);
        deleter.join().unwrap();
        assert!(player.source.is_none());
        assert!(
            rx.try_iter()
                .all(|ev| !matches!(ev, AudioEvent::Error { .. })),
            "deleting a playing file should not emit a fatal playback error"
        );
    }
}
