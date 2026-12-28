// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Notices changes in the music folders and says when a scan is due.

use super::{Events, LibraryCommand, LibraryEvent};
use crate::{library::Library, picture, scanner, settings::path_starts_with, snapshot::Change};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc::Sender},
    time::{Duration, Instant},
};

/// A folder is scanned once nothing changed in it for this long.
const SETTLE: Duration = Duration::from_millis(1500);
/// Least time from the start of one scan to another that nobody asked for.
const SCAN_INTERVAL: Duration = Duration::from_secs(5);
/// How often to check that watched folders are still the same ones.
const CHECK_INTERVAL: Duration = Duration::from_secs(5);
const MAX_RETRY: Duration = Duration::from_secs(60);

/// What the watcher's own thread needs to know and reports.
#[derive(Default)]
struct Shared {
    excluded: Vec<PathBuf>,
    /// When something last changed, unless a scan has seen it.
    changed: Option<Instant>,
    /// Changes before this are our own.
    ignore_until: Option<Instant>,
}

type State = Arc<Mutex<Shared>>;

fn lock(state: &State) -> MutexGuard<'_, Shared> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tells a folder from another one that took its place.
#[derive(Clone, Copy, PartialEq, Eq)]
struct DirIdentity {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
}

fn dir_identity(path: &Path) -> Option<DirIdentity> {
    let meta = std::fs::metadata(path).ok().filter(|meta| meta.is_dir())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(DirIdentity {
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        Some(DirIdentity {
            created: meta.created().ok(),
        })
    }
}

fn is_relevant(path: &Path, excluded: &[PathBuf]) -> bool {
    if excluded.iter().any(|folder| path_starts_with(path, folder)) {
        return false;
    }
    if let Some(name) = path.file_name().and_then(|name| name.to_str())
        && (name.starts_with(".tmp") || name.ends_with(".tmp"))
    {
        return false;
    }
    if scanner::supported(path) {
        return true;
    }
    let lyrics_or_picture = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            crate::lyrics::file::EXTENSIONS
                .iter()
                .chain(picture::EXTENSIONS)
                .any(|known| extension.eq_ignore_ascii_case(known))
        });
    // Folders, and what was deleted, may have held any of these.
    lyrics_or_picture || path.is_dir() || !path.exists()
}

struct Retry {
    next: Instant,
    delay: Duration,
    warned: bool,
}

impl Retry {
    fn new() -> Self {
        Self {
            next: Instant::now(),
            delay: Duration::from_secs(2),
            warned: false,
        }
    }

    fn postpone(&mut self) {
        self.next = Instant::now() + self.delay;
        self.delay = (self.delay * 2).min(MAX_RETRY);
    }
}

pub(super) struct Watch {
    watcher: Option<RecommendedWatcher>,
    state: State,
    events: Events,
    /// The settings changed since they were last read.
    outdated: bool,
    roots: Vec<PathBuf>,
    watched: HashMap<PathBuf, DirIdentity>,
    retries: HashMap<PathBuf, Retry>,
    /// Watched folders that disappeared. Their return is a change.
    lost: HashSet<PathBuf>,
    last_scan: Option<Instant>,
}

impl Watch {
    pub fn new(commands: Sender<LibraryCommand>, events: Events) -> Self {
        let state = State::default();
        let shared = Arc::clone(&state);
        let warnings = events.clone();
        let notice = move |event: notify::Result<notify::Event>| match event {
            Ok(event) if matches!(event.kind, notify::EventKind::Access(_)) => {}
            Ok(event) => {
                let excluded = {
                    let shared = lock(&shared);
                    if shared
                        .ignore_until
                        .is_some_and(|until| Instant::now() < until)
                    {
                        return;
                    }
                    shared.excluded.clone()
                };
                let relevant = event.paths.is_empty()
                    || event.paths.iter().any(|path| is_relevant(path, &excluded));
                if relevant && lock(&shared).changed.replace(Instant::now()).is_none() {
                    // The library's thread sleeps until something happens.
                    let _ = commands.send(LibraryCommand::FoldersChanged);
                }
            }
            Err(error) => {
                let message = format!("Folder watcher: {error}");
                let _ = warnings.send(LibraryEvent::Warning(message));
            }
        };
        let watcher = notify::recommended_watcher(notice)
            .map_err(|error| {
                let message = format!("Folder watching unavailable: {error}");
                let _ = events.send(LibraryEvent::Warning(message));
            })
            .ok();
        Self {
            watcher,
            state,
            events,
            outdated: true,
            roots: Vec::new(),
            watched: HashMap::new(),
            retries: HashMap::new(),
            lost: HashSet::new(),
            last_scan: None,
        }
    }

    /// Read folders and settings again if `change` may concern them.
    pub fn forget_settings(&mut self, change: &Change) {
        self.outdated |= matches!(change, Change::Preferences | Change::Everything);
    }

    pub fn scan_started(&mut self) {
        self.last_scan = Some(Instant::now());
        lock(&self.state).changed = None;
    }

    /// Files were just saved here, and the library knows about that.
    pub fn ignore_own_changes(&self) {
        let mut state = lock(&self.state);
        state.ignore_until = Some(Instant::now() + SETTLE);
        state.changed = None;
    }

    /// When a scan nobody asked for may start.
    fn due(&self) -> Option<Instant> {
        if self.roots.is_empty() {
            return None;
        }
        let settled = lock(&self.state).changed? + SETTLE;
        Some(match self.last_scan {
            Some(last) => settled.max(last + SCAN_INTERVAL),
            None => settled,
        })
    }

    pub fn take_due_scan(&mut self) -> bool {
        let due = self.due().is_some_and(|due| due <= Instant::now());
        if due {
            lock(&self.state).changed = None;
        }
        due
    }

    /// How long nothing has to be done here, or nothing if only commands matter.
    pub fn patience(&self) -> Option<Duration> {
        let now = Instant::now();
        let retry = self.retries.values().map(|retry| retry.next).min();
        let check = (!self.watched.is_empty()).then(|| now + CHECK_INTERVAL);
        [self.due(), retry, check]
            .into_iter()
            .flatten()
            .min()
            .map(|next| next.saturating_duration_since(now))
    }

    fn read_settings(&mut self, library: &Library) {
        match library.watch_config() {
            Ok((roots, enabled, excluded)) => {
                self.roots = if enabled { roots } else { Vec::new() };
                lock(&self.state).excluded = excluded;
                self.retries.retain(|root, _| self.roots.contains(root));
                self.lost.retain(|root| self.roots.contains(root));
                self.outdated = false;
            }
            Err(error) => {
                let message = format!("Could not read folder watch settings: {error:#}");
                let _ = self.events.send(LibraryEvent::Warning(message));
            }
        }
    }

    /// Watch the folders that are there, and look for those that are not from time to time.
    pub fn update(&mut self, library: &Library) {
        if self.outdated {
            self.read_settings(library);
        }
        let Some(watcher) = &mut self.watcher else {
            return;
        };
        // Watching ends when a folder disappears, even if another one takes its place.
        let ended: Vec<_> = self
            .watched
            .iter()
            .filter(|(root, identity)| {
                !self.roots.contains(root) || dir_identity(root) != Some(**identity)
            })
            .map(|(root, _)| root.clone())
            .collect();
        for root in ended {
            let _ = watcher.unwatch(&root);
            self.watched.remove(&root);
            if self.roots.contains(&root) {
                self.lost.insert(root);
            }
        }
        for root in &self.roots {
            let waits = |retry: &Retry| Instant::now() < retry.next;
            if self.watched.contains_key(root) || self.retries.get(root).is_some_and(waits) {
                continue;
            }
            let Some(identity) = dir_identity(root) else {
                self.retries
                    .entry(root.clone())
                    .or_insert_with(Retry::new)
                    .postpone();
                continue;
            };
            match watcher.watch(root, RecursiveMode::Recursive) {
                Ok(()) => {
                    self.watched.insert(root.clone(), identity);
                    let returned = self.retries.remove(root).is_some() | self.lost.remove(root);
                    if returned && self.last_scan.is_some() {
                        lock(&self.state).changed = Some(Instant::now());
                    }
                }
                Err(error) => {
                    let retry = self.retries.entry(root.clone()).or_insert_with(Retry::new);
                    if !retry.warned {
                        let message = format!("Could not watch {}: {error}", root.display());
                        let _ = self.events.send(LibraryEvent::Warning(message));
                        retry.warned = true;
                    }
                    retry.postpone();
                }
            }
        }
    }
}
