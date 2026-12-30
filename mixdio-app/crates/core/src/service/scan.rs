// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Scans of the music folders.

use super::{LibraryEvent as Event, worker::Worker};
use crate::{
    library::Departures,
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

/// How long a scan that nobody asked for may take before it says that it is running.
const PATIENCE: Duration = Duration::from_secs(2);

/// Keeps what a scan finds, and lets the worker do other things meanwhile.
struct Progress<'a> {
    worker: &'a mut Worker,
    announcement: &'a mut Announcement,
    read: Vec<Arc<Song>>,
    next_preview: Instant,
}

/// Whether the listener knows about the scan. Most of those that start by themselves find nothing
/// new and end at once, which is not worth a word.
struct Announcement {
    made: bool,
    due: Instant,
}

impl Announcement {
    fn make(&mut self, worker: &Worker) -> Result<()> {
        if !self.made {
            self.made = true;
            worker.tell(Event::ScanStarted)?;
        }
        Ok(())
    }

    fn make_if_due(&mut self, worker: &Worker) {
        if !self.made && Instant::now() >= self.due {
            // Without anyone listening, the scan is cancelled as well.
            let _ = self.make(worker);
        }
    }
}

impl Listener for Progress<'_> {
    fn progress(&mut self, progress: ScanProgress) {
        self.announcement.make_if_due(self.worker);
        if self.announcement.made {
            let _ = self.worker.tell(Event::ScanProgress(progress));
        }
    }

    fn save(&mut self, songs: Vec<Song>) -> Result<()> {
        self.announcement.make(self.worker)?;
        self.worker.library.store_some(&songs)?;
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
        self.announcement.make_if_due(self.worker);
        self.worker.serve_meanwhile();
    }
}

/// How a scan ended.
struct Finished {
    message: String,
    warnings: Vec<String>,
    /// Whether the library is different now.
    changed: bool,
}

impl Worker {
    /// Look for new, changed, and missing music. A scan that nobody asked for only speaks up when
    /// it has something to say.
    pub fn scan(&mut self, asked: bool) -> Result<()> {
        self.watch.scan_started();
        let mut announcement = Announcement {
            made: false,
            due: Instant::now() + PATIENCE,
        };
        match self.scan_folders(asked, &mut announcement) {
            Ok(finished) => {
                let mut warnings = finished.warnings;
                if !asked && !finished.changed {
                    // The same file would be complained about at every start.
                    for warning in warnings.drain(..) {
                        log::warn!("{warning}");
                    }
                }
                if announcement.made || finished.changed {
                    self.tell(Event::ScanFinished {
                        message: finished.message,
                        warnings,
                    })?;
                }
                if !finished.changed {
                    return if asked {
                        self.tell(Event::Snapshot(Arc::clone(&self.current)))
                    } else {
                        Ok(())
                    };
                }
            }
            Err(error) => self.tell(Event::ScanFailed(format!("{error:#}")))?,
        }
        self.show(&Change::Everything)
    }

    /// Every track, including those that are too short to be shown.
    fn all_songs(&self) -> Result<Vec<Arc<Song>>> {
        if self.library.track_count()? == self.current.songs.len() {
            return Ok(self.current.songs.clone());
        }
        Ok(self.library.full_snapshot()?.songs)
    }

    fn scan_folders(&mut self, asked: bool, announcement: &mut Announcement) -> Result<Finished> {
        let (roots, preferences) = self.library.scan_config()?;
        ensure!(!roots.is_empty(), "Add a music folder before scanning");
        if asked {
            announcement.make(self)?;
        }
        let mut existing = self.all_songs()?;
        let known: HashSet<PathBuf> = existing.iter().map(|song| song.path.clone()).collect();
        let filter = preferences.filter();
        let holds_music = |root: &Path| {
            known
                .iter()
                .any(|path| path_starts_with(path, root) && !filter.excludes(path))
        };
        let mut seen = HashSet::new();
        let mut complete = Vec::new();
        let mut warnings = Vec::new();
        let mut imported = 0;
        let mut cancelled = false;
        let cancel = Arc::clone(&self.cancel);
        let covers = self.paths.covers.clone();
        for root in roots {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let mut progress = Progress {
                worker: self,
                announcement,
                read: Vec::new(),
                next_preview: Instant::now() + PREVIEW_INTERVAL,
            };
            let scan = scanner::scan_batched(
                &root,
                &covers,
                &cancel,
                &existing,
                &preferences,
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
                    let found_any = scan.seen.iter().any(|path| !filter.excludes(path));
                    // An empty folder is what an unplugged drive or a lost share can look like.
                    if !found_any && holds_music(&root) {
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
            self.library.settle_albums()?;
            return Ok(Finished {
                message: "Scan cancelled. Tracks read so far were saved.".into(),
                warnings,
                changed: imported > 0,
            });
        }
        // Only now is it known whether a missing file is somewhere else.
        let Departures { moved, forgotten } = self.library.finish_scan(&complete, &seen, &known)?;
        let settled = self.library.settle_albums()?;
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
        if forgotten > 0 {
            news.push(format!("{} removed", count_label(forgotten, "track")));
        }
        if news.is_empty() && settled > 0 {
            news.push("albums put back together".into());
        }
        let changed = !news.is_empty();
        if !changed {
            news.push("nothing new".into());
        }
        Ok(Finished {
            message: format!(
                "Scan complete: {}{}.",
                news.join(", "),
                warning_suffix(warnings.len())
            ),
            warnings,
            changed,
        })
    }
}
