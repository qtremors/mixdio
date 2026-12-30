// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Saves the same tags to many files.

use super::{
    LibraryEvent as Event,
    work::{Tally, Task},
    worker::Worker,
};
use crate::{
    file_io::explained,
    metadata::{BatchEdit, BatchMetadataPatch},
    model::Song,
    scanner,
    snapshot::Change,
};
use anyhow::Result;
use std::sync::atomic::Ordering;

/// Tracks kept in the library together, because each time costs about as much as a file.
const KEPT_TOGETHER: usize = 50;

impl Worker {
    pub fn save_tags_together(&mut self, songs: &[i64], patch: BatchMetadataPatch) -> Result<()> {
        let finished = match self.tag_files(songs, patch) {
            Ok(finished) => finished,
            Err(error) => Event::Error(format!("{error:#}")),
        };
        self.watch.ignore_own_changes();
        self.tell(finished)?;
        self.show(&Change::Everything)
    }

    fn tag_files(&mut self, songs: &[i64], patch: BatchMetadataPatch) -> Result<Event> {
        if self.shutdown_pending() {
            return Ok(Tally::new(Task::Tags, 0).finish(true));
        }
        let edit = BatchEdit::new(patch, &self.paths.covers)?;
        // Whatever was cancelled before, it was not this.
        self.cancel.store(false, Ordering::Relaxed);
        let mut tally = Tally::new(Task::Tags, songs.len());
        let mut tagged = Vec::new();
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
                match self.tag_file(&song, &edit) {
                    Ok(song) => {
                        tally.updated += 1;
                        tagged.push(song);
                    }
                    Err(error) => tally.warn(format!("{}: {error:#}", song.path.display())),
                }
            }
            tally.done += 1;
            if tagged.len() >= KEPT_TOGETHER {
                self.library.store_some(&tagged)?;
                tagged.clear();
            }
            self.serve_meanwhile();
        }
        self.library.store(&tagged)?;
        Ok(tally.finish(stopped || self.cancel.load(Ordering::Relaxed)))
    }

    fn tag_file(&self, song: &Song, edit: &BatchEdit) -> Result<Song> {
        anyhow::ensure!(
            !song.is_cue_track(),
            "Tracks of a CUE sheet are edited in the sheet"
        );
        explained(&song.path, edit.apply(&song.path, &self.holder))?;
        scanner::read_song(&song.path, &self.paths.covers)
    }
}
