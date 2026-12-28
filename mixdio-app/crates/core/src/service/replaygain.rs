// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Measures loudness and writes ReplayGain tags.

use super::{LibraryEvent as Event, worker::Worker};
use crate::{
    model::{Song, count_label, warning_suffix},
    playback::replaygain::{ReplayGainResult, scan_group, write_replaygain_tags},
    scanner,
    snapshot::Change,
};
use anyhow::{Context, Result, anyhow};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering, mpsc},
    time::Duration,
};

const MAX_WARNINGS: usize = 20;

struct Measuring {
    done: usize,
    total: usize,
    updated: usize,
    warnings: Vec<String>,
}

impl Measuring {
    fn progress(&self, file: &Path) -> Event {
        Event::ReplayGainProgress {
            done: self.done,
            total: self.total,
            current: file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }

    fn warn(&mut self, warning: String) {
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(warning);
        }
    }
}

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
        let mut songs = self.library.full_snapshot()?.songs;
        songs.retain(|song| {
            !song.is_cue_track() && (wanted.is_empty() || wanted.contains(&song.id))
        });
        let mut measuring = Measuring {
            done: 0,
            total: songs.len(),
            updated: 0,
            warnings: Vec::new(),
        };
        for group in groups(&songs, by_album) {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Some(first) = group.first() {
                self.tell(measuring.progress(first))?;
            }
            let count = group.len();
            match self.measure_group(group) {
                Ok(results) => {
                    for result in results {
                        measuring.done += 1;
                        match self.tag(&result) {
                            Ok(()) => measuring.updated += 1,
                            Err(error) => {
                                measuring.warn(format!("{}: {error:#}", result.path.display()));
                            }
                        }
                        self.tell(measuring.progress(&result.path))?;
                    }
                }
                Err(error) => {
                    measuring.done += count;
                    measuring.warn(format!("{error:#}"));
                }
            }
        }
        self.watch.ignore_own_changes();
        let updated = count_label(measuring.updated, "track");
        let suffix = warning_suffix(measuring.warnings.len());
        Ok(Event::OperationFinished {
            message: if self.cancel.load(Ordering::Relaxed) {
                format!("ReplayGain cancelled: {updated} updated{suffix}.")
            } else {
                format!("ReplayGain scanned: {updated} updated{suffix}.")
            },
            warnings: measuring.warnings,
        })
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
        write_replaygain_tags(result)?;
        let song = scanner::read_song(&result.path, &self.paths.covers)
            .context("Could not read the new tags")?;
        self.library.store(&[song])
    }
}
