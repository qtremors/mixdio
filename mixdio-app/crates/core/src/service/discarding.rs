// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Moves music files to the trash and forgets their tracks.

use super::{
    LibraryEvent as Event,
    work::{Tally, Task},
    worker::Worker,
};
use crate::{file_io::explained, model::Song, snapshot::Change, trash};
use anyhow::{Result, ensure};
use std::sync::atomic::Ordering;

impl Worker {
    pub fn discard(&mut self, songs: &[i64]) -> Result<()> {
        let finished = match self.discard_files(songs) {
            Ok(finished) => finished,
            Err(error) => Event::Error(format!("{error:#}")),
        };
        self.watch.ignore_own_changes();
        self.tell(finished)?;
        self.show(&Change::Everything)
    }

    fn discard_files(&mut self, songs: &[i64]) -> Result<Event> {
        if self.shutdown_pending() {
            return Ok(Tally::new(Task::Discarding, 0).finish(true));
        }
        self.cancel.store(false, Ordering::Relaxed);
        let mut tally = Tally::new(Task::Discarding, songs.len());
        let mut gone = Vec::new();
        let mut stopped = false;
        for id in songs {
            if self.cancel.load(Ordering::Relaxed) || self.shutdown_pending() {
                stopped = true;
                break;
            }
            if let Some(song) = self.library.get_song(*id)? {
                if let Some(report) = tally.report(&song.path) {
                    self.tell(report)?;
                }
                match self.discard_file(&song) {
                    Ok(()) => {
                        tally.updated += 1;
                        gone.push(*id);
                    }
                    Err(error) => tally.warn(format!("{}: {error:#}", song.path.display())),
                }
            }
            tally.done += 1;
            self.serve_meanwhile();
        }
        self.library.forget(&gone)?;
        Ok(tally.finish(stopped || self.cancel.load(Ordering::Relaxed)))
    }

    fn discard_file(&self, song: &Song) -> Result<()> {
        ensure!(
            !song.is_cue_track(),
            "Tracks of a CUE sheet share one file, so it was kept"
        );
        let lyrics = trash::lyrics_of(&song.path);
        let discarded = self
            .holder
            .work_on(&song.path, || trash::discard(&song.path));
        explained(&song.path, discarded)?;
        for file in lyrics {
            // The music is gone, which is what counts.
            if let Err(error) = trash::discard(&file) {
                log::warn!("Kept {}: {error:#}", file.display());
            }
        }
        Ok(())
    }
}
