// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Finds music in a folder and reads what is new or changed.

mod covers;
mod sheets;
mod surroundings;
mod tags;

pub use covers::{CoverPixels, cleanup_covers, extract_cover_hsl, load_cover_bgra};
pub use sheets::read_cue_sheet;
pub use surroundings::fingerprint;
pub use tags::read_song;

pub(crate) use covers::cache_cover;
pub(crate) use tags::read_song_safely;

use crate::{model::Song, settings::Preferences};
use anyhow::{Result, bail};
use covers::is_cached;
use std::{
    borrow::Borrow,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};
use surroundings::Surroundings;
use walkdir::WalkDir;

pub const EXTENSIONS: &[&str] = &[
    "mp3", "mp2", "mp1", "mpa", "flac", "wav", "aif", "aiff", "aifc", "caf", "ogg", "oga", "opus",
    "m4a", "m4b", "m4r", "mp4", "aac", "alac", "mka", "webm", "weba", "wv", "ape", "dsf", "dff",
    "tta", "au", "snd", "w64", "rf64", "wave", "bwf", "cue",
];

/// Tracks handed over together, so a cancelled scan keeps what it has read.
const BATCH_TRACKS: usize = 200;
const BATCH_INTERVAL: Duration = Duration::from_secs(2);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// Longest time between two calls of [`Listener::idle`].
const IDLE_INTERVAL: Duration = Duration::from_millis(25);
const MAX_WARNINGS: usize = 20;

#[derive(Clone, Debug, Default)]
pub struct ScanProgress {
    /// Audio files in the folder being scanned.
    pub total: usize,
    pub discovered: usize,
    pub imported: usize,
    pub skipped: usize,
    pub current: String,
}

pub struct ScanResult {
    pub songs: Vec<Song>,
    pub seen: HashSet<PathBuf>,
    pub warnings: Vec<String>,
    pub can_prune: bool,
    pub cancelled: bool,
}

impl ScanResult {
    fn warn(&mut self, warning: impl FnOnce() -> String) {
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(warning());
        }
    }
}

/// Takes what a scan finds while it runs.
pub trait Listener {
    fn progress(&mut self, _: ScanProgress) {}

    /// Keep these new or changed tracks. The scan ends if this fails.
    fn save(&mut self, songs: Vec<Song>) -> Result<()>;

    /// Called many times a second, so that other work need not wait for the scan.
    fn idle(&mut self) {}
}

pub fn supported(path: &Path) -> bool {
    has_extension(path, EXTENSIONS)
}

pub(crate) fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

pub fn scan(
    root: &Path,
    covers: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(ScanProgress),
) -> Result<ScanResult> {
    scan_cached::<Song>(root, covers, cancel, &[], progress)
}

pub fn scan_cached<S: Borrow<Song>>(
    root: &Path,
    covers: &Path,
    cancel: &AtomicBool,
    existing: &[S],
    progress: impl FnMut(ScanProgress),
) -> Result<ScanResult> {
    let preferences = Preferences::default();
    scan_cached_filtered(root, covers, cancel, existing, &preferences, progress)
}

pub fn scan_cached_filtered<S: Borrow<Song>>(
    root: &Path,
    covers: &Path,
    cancel: &AtomicBool,
    existing: &[S],
    preferences: &Preferences,
    progress: impl FnMut(ScanProgress),
) -> Result<ScanResult> {
    struct Collect<P>(Vec<Song>, P);
    impl<P: FnMut(ScanProgress)> Listener for Collect<P> {
        fn progress(&mut self, progress: ScanProgress) {
            (self.1)(progress);
        }

        fn save(&mut self, songs: Vec<Song>) -> Result<()> {
            self.0.extend(songs);
            Ok(())
        }
    }
    let mut collect = Collect(Vec::new(), progress);
    let mut result = scan_batched(root, covers, cancel, existing, preferences, &mut collect)?;
    result.songs = collect.0;
    Ok(result)
}

/// Leave a core for the interface and playback, and avoid flooding slow disks with requests.
fn reader_count(files: usize) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    cores.saturating_sub(1).clamp(1, 6).min(files.max(1))
}

/// Scan one root and hand new or changed tracks to `listener` in batches. The returned result
/// holds no songs. Unchanged files are skipped without reading their tags, and the rest are read
/// in parallel.
pub fn scan_batched<S: Borrow<Song>>(
    root: &Path,
    covers: &Path,
    cancel: &AtomicBool,
    existing: &[S],
    preferences: &Preferences,
    listener: &mut impl Listener,
) -> Result<ScanResult> {
    if !root.is_dir() {
        bail!("Music folder is unavailable: {}", root.display());
    }
    let existing: HashMap<_, _> = existing
        .iter()
        .map(|song| song.borrow())
        .map(|song: &Song| (song.path.as_path(), song))
        .collect();
    let filter = preferences.filter();
    let has_existing_included = existing
        .keys()
        .any(|path| crate::settings::path_starts_with(path, root) && !filter.excludes(path));
    let mut scan = Scan {
        covers,
        cancel,
        result: ScanResult {
            songs: Vec::new(),
            seen: existing
                .keys()
                .filter(|path| {
                    crate::settings::path_starts_with(path, root) && filter.excludes(path)
                })
                .map(|path| path.to_path_buf())
                .collect(),
            warnings: Vec::new(),
            can_prune: true,
            cancelled: false,
        },
        existing,
        listener,
        folders: HashMap::new(),
        cached: HashMap::new(),
        status: ScanProgress::default(),
        batch: Vec::new(),
        last_progress: Instant::now(),
        last_batch: Instant::now(),
        last_idle: Instant::now(),
    };
    let found = scan.walk(root, |path| filter.excludes(path));
    let found_any_on_disk = !found.music.is_empty() || !found.sheets.is_empty();
    if !found_any_on_disk && has_existing_included {
        scan.result.can_prune = false;
    }
    scan.status.total = found.music.len();
    // Sheets come first, because the audio they describe is not a track of its own.
    let described = scan.read_sheets(found.sheets);
    let changed = scan.changed(found.music, &described);
    if !scan.is_cancelled() && !changed.is_empty() {
        scan.read(&changed)?;
    }
    scan.finish()
}

#[derive(Default)]
struct Found {
    music: Vec<PathBuf>,
    sheets: Vec<PathBuf>,
}

struct Described {
    raw: HashSet<PathBuf>,
    canonical: HashSet<PathBuf>,
    #[cfg(windows)]
    names: HashSet<String>,
    #[cfg(not(windows))]
    names: HashSet<std::ffi::OsString>,
}

impl Described {
    fn from_paths(raw: HashSet<PathBuf>) -> Self {
        let mut canonical = HashSet::with_capacity(raw.len());
        let mut names = HashSet::with_capacity(raw.len());
        for audio in &raw {
            if let Some(name) = audio.file_name() {
                #[cfg(windows)]
                names.insert(name.to_string_lossy().to_lowercase());
                #[cfg(not(windows))]
                names.insert(name.to_os_string());
            }
            let resolved = dunce::canonicalize(audio).unwrap_or_else(|_| audio.clone());
            if let Some(name) = resolved.file_name() {
                #[cfg(windows)]
                names.insert(name.to_string_lossy().to_lowercase());
                #[cfg(not(windows))]
                names.insert(name.to_os_string());
            }
            canonical.insert(resolved);
        }
        Self {
            raw,
            canonical,
            names,
        }
    }

    fn contains(&self, path: &Path) -> bool {
        if self.raw.is_empty() {
            return false;
        }
        if self.raw.contains(path) {
            return true;
        }
        let Some(name) = path.file_name() else {
            return false;
        };
        #[cfg(windows)]
        let name_matches = self.names.contains(&name.to_string_lossy().to_lowercase());
        #[cfg(not(windows))]
        let name_matches = self.names.contains(name);
        if !name_matches {
            return false;
        }
        dunce::canonicalize(path)
            .ok()
            .is_some_and(|resolved| self.canonical.contains(&resolved))
    }
}

struct Scan<'a, L> {
    covers: &'a Path,
    cancel: &'a AtomicBool,
    existing: HashMap<&'a Path, &'a Song>,
    listener: &'a mut L,
    result: ScanResult,
    folders: HashMap<PathBuf, Surroundings>,
    /// Covers looked at so far, and whether they are complete. Many tracks share one.
    cached: HashMap<&'a Path, bool>,
    status: ScanProgress,
    batch: Vec<Song>,
    last_progress: Instant,
    last_batch: Instant,
    last_idle: Instant,
}

impl<'a, L: Listener> Scan<'a, L> {
    fn is_cancelled(&mut self) -> bool {
        self.result.cancelled |= self.cancel.load(Ordering::Relaxed);
        self.result.cancelled
    }

    fn idle(&mut self) {
        if self.last_idle.elapsed() >= IDLE_INTERVAL {
            self.listener.idle();
            self.last_idle = Instant::now();
        }
    }

    fn report(&mut self, current: &Path) {
        if self.last_progress.elapsed() >= PROGRESS_INTERVAL {
            self.status.current = current
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.listener.progress(self.status.clone());
            self.last_progress = Instant::now();
        }
    }

    fn walk(&mut self, root: &Path, excluded: impl Fn(&Path) -> bool) -> Found {
        let mut found = Found::default();
        let entries = WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() > 0 && crate::trash::is_trash_dir_name(entry.file_name()) {
                    return false;
                }
                !excluded(entry.path())
            });
        for entry in entries {
            if self.is_cancelled() {
                break;
            }
            self.idle();
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    self.result.can_prune = false;
                    self.result.warn(|| error.to_string());
                    continue;
                }
            };
            if entry.file_type().is_dir() {
                self.folders.entry(entry.into_path()).or_default();
                continue;
            }
            let path = entry.path();
            // Pictures and lyrics may be links to files elsewhere.
            if let Some(folder) = path.parent().and_then(|dir| self.folders.get_mut(dir)) {
                folder.add(path);
            }
            if !entry.file_type().is_file() {
                continue;
            }
            if has_extension(path, &["cue"]) {
                found.sheets.push(entry.into_path());
            } else if supported(path) {
                found.music.push(entry.into_path());
            }
        }
        found
    }

    /// Read CUE sheets and return the audio they describe.
    fn read_sheets(&mut self, sheets: Vec<PathBuf>) -> Described {
        let nothing = Surroundings::default();
        let mut described = HashSet::new();
        for path in sheets {
            if self.is_cancelled() {
                break;
            }
            self.idle();
            let folder = path.parent().and_then(|folder| self.folders.get(folder));
            let read = sheets::read(
                &path,
                self.covers,
                &self.existing,
                folder.unwrap_or(&nothing),
            );
            match read {
                Ok(sheet) => {
                    for warning in sheet.warnings {
                        self.result.warn(|| warning);
                    }
                    described.extend(sheet.audio);
                    self.status.total += sheet.songs.len();
                    self.status.discovered += sheet.songs.len();
                    self.status.skipped += sheet.unchanged;
                    for song in sheet.songs {
                        self.result.seen.insert(song.path.clone());
                        self.status.current.clone_from(&song.title);
                        if self.existing.get(song.path.as_path()).copied() != Some(&song) {
                            self.batch.push(song);
                            self.status.imported += 1;
                        }
                    }
                }
                Err(error) => {
                    // The sheet may be readable again later, so keep what is known about it.
                    let sheet_dir = path.parent().unwrap_or_else(|| Path::new("."));
                    for song in self.existing.values() {
                        if let Some(audio) = &song.details.cue_audio_path
                            && crate::cue::split_virtual_track_path(&song.path)
                                .is_some_and(|(sheet, _)| sheet == path)
                            && crate::cue::is_within_dir(audio, sheet_dir)
                        {
                            self.result.seen.insert(song.path.clone());
                            described.insert(audio.clone());
                        }
                    }
                    self.result
                        .warn(|| format!("{}: {error:#}", path.display()));
                }
            }
        }
        Described::from_paths(described)
    }

    /// Set aside the files the library already has as they are.
    fn changed(&mut self, music: Vec<PathBuf>, described: &Described) -> Vec<PathBuf> {
        let mut changed = Vec::new();
        let mut stamp = (PathBuf::new(), 0);
        for path in music {
            if self.is_cancelled() {
                break;
            }
            self.idle();
            if described.contains(&path) {
                self.status.total -= 1;
                continue;
            }
            self.result.seen.insert(path.clone());
            let known = self.existing.get(path.as_path()).copied();
            let folder = path.parent().and_then(|folder| self.folders.get(folder));
            let unchanged = known.zip(folder).is_some_and(|(song, folder)| {
                let details = &song.details;
                // Files in one folder follow each other and share its picture.
                if path.parent() != Some(&stamp.0) {
                    stamp = (
                        path.parent().unwrap_or(Path::new("")).to_path_buf(),
                        folder.art_stamp(&path),
                    );
                }
                let (size, modified, lyrics) = folder.fingerprint(&path);
                details.file_size == size
                    && modified > 0
                    && details.modified_ns == modified
                    && details.sidecar_modified_ns == lyrics
                    && details.folder_art_stamp == stamp.1
                    && song.cover.as_deref().is_none_or(|cover| {
                        *self.cached.entry(cover).or_insert_with(|| is_cached(cover))
                    })
            });
            if !unchanged {
                changed.push(path);
                continue;
            }
            self.status.discovered += 1;
            self.status.skipped += 1;
            self.report(&path);
        }
        changed
    }

    fn read(&mut self, changed: &[PathBuf]) -> Result<()> {
        let next = AtomicUsize::new(0);
        let stop = AtomicBool::new(false);
        let readers = reader_count(changed.len());
        let (tx, rx) = mpsc::sync_channel(readers * 4);
        let folders = std::mem::take(&mut self.folders);
        let (cancel, covers) = (self.cancel, self.covers);
        self.last_batch = Instant::now();
        std::thread::scope(|scope| -> Result<()> {
            for _ in 0..readers {
                let tx = tx.clone();
                let (next, stop, folders) = (&next, &stop, &folders);
                scope.spawn(move || {
                    let nothing = Surroundings::default();
                    while !cancel.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
                        let Some(path) = changed.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        let folder = path.parent().and_then(|folder| folders.get(folder));
                        let song =
                            tags::read_song_in_safely(path, covers, folder.unwrap_or(&nothing));
                        if tx.send((path, song)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            // Owned here, so that leaving early drops it. That releases the readers waiting for
            // room in the channel, which would otherwise never end.
            let rx = rx;
            let mut read = 0;
            loop {
                let (path, song) = match rx.recv_timeout(IDLE_INTERVAL) {
                    Ok(found) => found,
                    Err(RecvTimeoutError::Timeout) => {
                        self.idle();
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                read += 1;
                self.status.discovered += 1;
                match song {
                    Ok(song) => {
                        self.batch.push(song);
                        self.status.imported += 1;
                    }
                    Err(error) => {
                        self.status.skipped += 1;
                        self.result
                            .warn(|| format!("{}: {error:#}", path.display()));
                    }
                }
                self.report(path);
                if self.batch.len() >= BATCH_TRACKS || self.last_batch.elapsed() >= BATCH_INTERVAL {
                    if let Err(error) = self.listener.save(std::mem::take(&mut self.batch)) {
                        stop.store(true, Ordering::Relaxed);
                        return Err(error);
                    }
                    self.last_batch = Instant::now();
                }
                self.idle();
            }
            self.result.cancelled = read < changed.len();
            Ok(())
        })
    }

    fn finish(mut self) -> Result<ScanResult> {
        if !self.batch.is_empty() {
            self.listener.save(self.batch)?;
        }
        self.listener.progress(std::mem::take(&mut self.status));
        Ok(self.result)
    }
}
