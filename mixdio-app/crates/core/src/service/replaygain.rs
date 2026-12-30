// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Measures loudness and writes ReplayGain tags.

use super::{
    LibraryEvent as Event,
    work::{Tally, Task},
    worker::Worker,
};
use crate::{
    model::Song,
    playback::replaygain::{
        ReplayGainResult, scan_group, supports_replaygain_tags, write_replaygain_tags,
    },
    scanner,
    snapshot::Change,
};
use anyhow::{Context, Result, anyhow};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::Duration,
};

/// Files measured together: albums, or each track alone.
fn groups(songs: &[Arc<Song>], by_album: bool) -> Vec<Vec<PathBuf>> {
    if !by_album {
        return songs.iter().map(|song| vec![song.path.clone()]).collect();
    }
    let mut albums: BTreeMap<_, Vec<PathBuf>> = BTreeMap::new();
    for song in songs {
        albums
            .entry((&song.album, &song.album_artist))
            .or_default()
            .push(song.path.clone());
    }
    albums.into_values().collect()
}

impl Worker {
    /// Measure these tracks, or all of them if there are none.
    pub fn scan_replay_gain(&mut self, song_ids: &[i64], by_album: bool) -> Result<()> {
        let finished = match self.measure(song_ids, by_album) {
            Ok(finished) => finished,
            Err(error) => Event::Error(format!("{error:#}")),
        };
        self.tell(finished)?;
        self.show(&Change::Everything)
    }

    fn measure(&mut self, song_ids: &[i64], by_album: bool) -> Result<Event> {
        let wanted: HashSet<i64> = song_ids.iter().copied().collect();
        let all_songs = self.library.full_snapshot()?.songs;
        let mut songs = Vec::with_capacity(all_songs.len());
        let mut skipped_warnings = Vec::new();
        for song in all_songs {
            if !wanted.is_empty() && !wanted.contains(&song.id) {
                continue;
            }
            if song.is_cue_track() {
                continue;
            }
            if !supports_replaygain_tags(&song.path) {
                skipped_warnings.push(format!(
                    "{}: ReplayGain tags are not supported for this file format",
                    song.path.display()
                ));
                continue;
            }
            songs.push(song);
        }
        let mut tally = Tally::new(Task::Loudness, songs.len());
        for warning in skipped_warnings {
            tally.warn(warning);
        }
        let mut stopped = false;
        for group in groups(&songs, by_album) {
            if self.cancel.load(Ordering::Relaxed) || self.shutdown_pending() {
                stopped = true;
                break;
            }
            if let Some(report) = group.first().and_then(|file| tally.report(file)) {
                self.tell(report)?;
            }
            let count = group.len();
            match self.measure_group(group) {
                Ok(results) => {
                    for result in results {
                        if self.cancel.load(Ordering::Relaxed) || self.shutdown_pending() {
                            stopped = true;
                            break;
                        }
                        tally.done += 1;
                        match self.tag(&result) {
                            Ok(()) => tally.updated += 1,
                            Err(error) => {
                                tally.warn(format!("{}: {error:#}", result.path.display()));
                            }
                        }
                        if let Some(report) = tally.report(&result.path) {
                            self.tell(report)?;
                        }
                    }
                    if stopped {
                        break;
                    }
                }
                Err(error) => {
                    tally.done += count;
                    tally.warn(format!("{error:#}"));
                }
            }
        }
        self.library.settle_albums()?;
        self.watch.ignore_own_changes();
        Ok(tally.finish(stopped || self.cancel.load(Ordering::Relaxed)))
    }

    /// Listening through an album takes a while, so do it beside other work.
    fn measure_group(&mut self, files: Vec<PathBuf>) -> Result<Vec<ReplayGainResult>> {
        let cancel = Arc::clone(&self.cancel);
        let (sender, result) = mpsc::channel();
        std::thread::Builder::new()
            .name("mixdio-loudness".into())
            .spawn(move || {
                let _ = sender.send(scan_group(&files, &cancel));
            })?;
        loop {
            match result.recv_timeout(Duration::from_millis(25)) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Timeout) => self.serve_meanwhile(),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(anyhow!("Could not read this music"));
                }
            }
        }
    }

    fn tag(&mut self, result: &ReplayGainResult) -> Result<()> {
        write_replaygain_tags(result, &self.holder)?;
        let song = scanner::read_song(&result.path, &self.paths.covers)
            .context("Could not read the new tags")?;
        self.library.store_some(&[song])
    }
}
