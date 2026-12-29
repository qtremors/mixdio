// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Files that have to be replaced while they are played.
//!
//! Most drives let a file be replaced while it is open. Where one does not, playback closes the
//! file for a moment and reads on in the new one. What is buffered bridges that.

use super::AudioCommand;
use std::{
    path::Path,
    sync::mpsc::{self, Sender},
    time::Duration,
};

/// How long playback may take to close a file.
const PATIENCE: Duration = Duration::from_secs(3);

/// Whoever may have music files open. By default that is nobody.
#[derive(Clone, Default)]
pub struct Holder(Option<Sender<AudioCommand>>);

impl Holder {
    pub(super) fn new(player: Sender<AudioCommand>) -> Self {
        Self(Some(player))
    }

    /// Do something to a file. If that fails while the file is played, do it again without.
    pub(crate) fn work_on<T, E>(
        &self,
        path: &Path,
        mut work: impl FnMut() -> Result<T, E>,
    ) -> Result<T, E> {
        work().or_else(|error| match self.put_down(path) {
            Some(_until_done) => work(),
            None => Err(error),
        })
    }

    /// Let playback close a file until the returned value is dropped. There is none if playback
    /// does not have that file open.
    fn put_down(&self, path: &Path) -> Option<Sender<()>> {
        let (closed, held) = mpsc::channel();
        let (done, returned) = mpsc::channel();
        self.0
            .as_ref()?
            .send(AudioCommand::PutDown {
                path: path.to_path_buf(),
                closed,
                returned,
            })
            .ok()?;
        held.recv_timeout(PATIENCE).ok()?.then_some(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often something that only works the second time was tried.
    fn attempts(holder: &Holder) -> (u32, Result<(), ()>) {
        let mut count = 0;
        let result = holder.work_on(Path::new("song.flac"), || {
            count += 1;
            if count == 1 { Err(()) } else { Ok(()) }
        });
        (count, result)
    }

    #[test]
    fn work_is_repeated_only_for_files_that_were_open() {
        assert_eq!(attempts(&Holder::default()), (1, Err(())));
        let (commands, inbox) = mpsc::channel();
        let player = std::thread::spawn(move || {
            for open in [true, false] {
                let Ok(AudioCommand::PutDown {
                    path,
                    closed,
                    returned,
                }) = inbox.recv()
                else {
                    panic!("expected a file to put down");
                };
                assert_eq!(path, Path::new("song.flac"));
                closed.send(open).unwrap();
                // Ends as soon as the work is done.
                assert_eq!(
                    returned.recv_timeout(Duration::from_secs(5)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                );
            }
        });
        let holder = Holder::new(commands);
        assert_eq!(attempts(&holder), (2, Ok(())));
        assert_eq!(attempts(&holder), (1, Err(())));
        player.join().unwrap();
    }
}
