// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Scans of the music folders.

use super::{LibraryEvent as Event, worker::Worker};
use crate::{
    model::{Song, count_label, warning_suffix},
    scanner::{self, Listener, ScanProgress},
    settings::path_starts_with,
    snapshot::Change,
};
use anyhow::{Result, ensure};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

/// Least time between two looks at the music found so far.
const PREVIEW_INTERVAL: Duration = Duration::from_secs(2);

/// Keeps what a scan finds, and lets the worker do other things meanwhile.
struct Progress<'a> {
    worker: &'a mut Worker,
    read: Vec<Arc<Song>>,
    next_preview: Instant,
}

impl Listener for Progress<'_> {
    fn progress(&mut self, progress: ScanProgress) {
        let _ = self.worker.tell(Event::ScanProgress(progress));
    }

    fn save(&mut self, songs: Vec<Song>) -> Result<()> {
        self.worker.library.store(&songs)?;
        self.read.extend(songs.into_iter().map(Arc::new));
        // Show music as it arrives, spending little of the scan on it.
        if Instant::now() >= self.next_preview {
            let started = Instant::now();
            self.worker.show(&Change::Everything)?;
            self.next_preview = Instant::now() + (started.elapsed() * 20).max(PREVIEW_INTERVAL);
        }
        Ok(())
    }

    fn idle(&mut self) {
        self.worker.serve_meanwhile();
    }
}

impl Worker {
    pub fn scan(&mut self) -> Result<()> {
        self.watch.scan_started();
        match self.scan_folders() {
            Ok(finished) => self.tell(finished)?,
            Err(error) => self.tell(Event::ScanFailed(format!("{error:#}")))?,
        }
        self.show(&Change::Everything)
    }

    fn scan_folders(&mut self) -> Result<Event> {
        let snapshot = self.library.full_snapshot()?;
        ensure!(
            !snapshot.roots.is_empty(),
            "Add a music folder before scanning"
        );
        self.tell(Event::ScanStarted)?;
        let mut existing = snapshot.songs;
        let known: HashSet<PathBuf> = existing.iter().map(|song| song.path.clone()).collect();
        let holds_music = |root: &Path| known.iter().any(|path| path_starts_with(path, root));
        let mut seen = HashSet::new();
        let mut complete = Vec::new();
        let mut warnings = Vec::new();
        let mut imported = 0;
        let mut cancelled = false;
        let cancel = Arc::clone(&self.cancel);
        let covers = self.paths.covers.clone();
        for root in snapshot.roots {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let mut progress = Progress {
                worker: self,
                read: Vec::new(),
                next_preview: Instant::now() + PREVIEW_INTERVAL,
            };
            let preferences = &snapshot.preferences;
            let scan = scanner::scan_batched(
                &root,
                &covers,
                &cancel,
                &existing,
                preferences,
                &mut progress,
            );
            imported += progress.read.len();
            // A folder inside this one need not read the same tracks again.
            existing.extend(progress.read);
            match scan {
                Ok(scan) if scan.cancelled => {
                    warnings.extend(scan.warnings);
                    cancelled = true;
                    break;
                }
                Ok(scan) => {
                    warnings.extend(scan.warnings);
                    // An empty folder is what an unplugged drive or a lost share can look like.
                    if scan.seen.is_empty() && holds_music(&root) {
                        warnings.push(format!(
                            "{} is empty, so its music was kept in your library. Is a drive missing? \
                            If not, remove it in Music folders.",
                            root.display()
                        ));
                    } else if scan.can_prune {
                        complete.push(root);
                    }
                    seen.extend(scan.seen);
                }
                Err(error) => warnings.push(format!("{}: {error:#}", root.display())),
            }
        }
        if cancelled {
            return Ok(Event::ScanFinished {
                message: "Scan cancelled. Tracks read so far were saved.".into(),
                warnings,
            });
        }
        // Only now is it known whether a missing file is somewhere else.
        let moved = self.library.finish_scan(&complete, &seen, &known)?;
        let mut news = Vec::new();
        if imported > moved.len() {
            news.push(format!(
                "{} read",
                count_label(imported - moved.len(), "track")
            ));
        }
        if !moved.is_empty() {
            news.push(format!("{} moved", count_label(moved.len(), "track")));
            self.tell(Event::Relocated(moved))?;
        }
        if news.is_empty() {
            news.push("nothing new".into());
        }
        Ok(Event::ScanFinished {
            message: format!(
                "Scan complete: {}{}.",
                news.join(", "),
                warning_suffix(warnings.len())
            ),
            warnings,
        })
    }
}
