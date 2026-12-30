// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

use crate::views::{Column, PageView, SortKey, ViewKind, Views};
use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// What fullscreen shows beside the artwork.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Beside {
    Nothing,
    /// If the song has any.
    #[default]
    Lyrics,
    Queue,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// Place of the volume control between silence and full, see [`amplitude`]. Saved under
    /// another name than by versions whose control had no curve.
    #[serde(rename = "loudness")]
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub light_theme: bool,
    pub oled_theme: bool,
    /// Switch between light and dark with the operating system.
    pub follow_system: bool,
    pub reduce_motion: bool,
    /// Show the time left instead of the length of the playing track.
    pub show_remaining: bool,
    pub beside_artwork: Beside,
    /// Sidebar sections folded to their heading.
    pub fold_playlists: bool,
    pub fold_mixes: bool,
    /// Show only the icons of the sidebar.
    pub compact_sidebar: bool,
    pub excluded_folders: Vec<PathBuf>,
    pub minimum_duration: u32,
    pub accent: String,
    pub show_artwork: bool,
    pub watch_folders: bool,
    pub replay_gain: bool,
    pub album_replay_gain: bool,
    pub gapless: bool,
    /// Seconds in which one track fades into the next. 0 is off.
    pub crossfade: u8,
    /// Continue with similar music when the queue runs out.
    pub autoplay: bool,
    /// Keep playing in the notification area when the window is closed.
    pub close_to_tray: bool,
    /// Keep play counts and listening history.
    pub remember_listening: bool,
    pub playback_speed: f32,
    pub audio_effects: crate::playback::effects::Effects,
    pub output_device: Option<String>,
    #[cfg(any(windows, target_os = "linux"))]
    pub output_mode: crate::playback::output::OutputMode,
    pub resampler_quality: crate::playback::resampler::ResamplerQuality,
    pub smart_playlists: Vec<crate::smart::SmartPlaylist>,
    pub lyric_offsets: std::collections::BTreeMap<PathBuf, i32>,
    /// Layout and order of each kind of page.
    pub views: Views,
    /// Optional columns shown in track lists.
    #[serde(deserialize_with = "crate::views::lenient_columns")]
    pub columns: Vec<Column>,
    /// Settings that earlier versions saved in another form.
    #[doc(hidden)]
    #[serde(flatten, skip_serializing)]
    pub older: Older,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default)]
#[doc(hidden)]
pub struct Older {
    /// Amplitude, which the control showed directly.
    volume: Option<f32>,
    /// One order for all songs and one for albums.
    sort: Option<SortKey>,
    descending: bool,
    album_sort: Option<SortKey>,
    albums_descending: bool,
}

const DEFAULT_VOLUME: f32 = 0.85;

/// What a place of the volume control does to the sound. Ears judge loudness by proportion, so half
/// way is about half as loud only when it lets through much less than half of the amplitude.
pub fn amplitude(volume: f32) -> f32 {
    let volume = if volume.is_finite() {
        volume.clamp(0., 1.)
    } else {
        0.
    };
    volume * volume
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            volume: DEFAULT_VOLUME,
            shuffle: false,
            repeat: RepeatMode::Off,
            light_theme: false,
            oled_theme: false,
            follow_system: false,
            show_remaining: false,
            beside_artwork: Beside::Lyrics,
            fold_playlists: false,
            fold_mixes: false,
            compact_sidebar: false,
            reduce_motion: false,
            excluded_folders: Vec::new(),
            minimum_duration: 0,
            accent: "Red".into(),
            show_artwork: true,
            watch_folders: true,
            replay_gain: false,
            album_replay_gain: false,
            gapless: true,
            crossfade: 0,
            autoplay: false,
            close_to_tray: false,
            remember_listening: true,
            playback_speed: 1.,
            audio_effects: Default::default(),
            output_device: None,
            #[cfg(any(windows, target_os = "linux"))]
            output_mode: crate::playback::output::OutputMode::Shared,
            resampler_quality: crate::playback::resampler::ResamplerQuality::High,
            smart_playlists: Vec::new(),
            lyric_offsets: Default::default(),
            views: Views::default(),
            columns: Column::DEFAULT.to_vec(),
            older: Older::default(),
        }
    }
}

impl Preferences {
    pub const LONGEST_CROSSFADE: u8 = 12;

    pub fn normalize_excluded_folder(path: &std::path::Path) -> Option<PathBuf> {
        if path.as_os_str().is_empty() {
            return None;
        }
        Some(dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
    }

    pub fn sanitized(mut self) -> Self {
        self.adopt_older();
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0., 1.)
        } else {
            DEFAULT_VOLUME
        };
        self.playback_speed = if self.playback_speed.is_finite() {
            self.playback_speed.clamp(0.5, 2.)
        } else {
            1.
        };
        self.audio_effects = self.audio_effects.sanitized();
        let mut unique = Vec::new();
        for folder in self.excluded_folders {
            if let Some(normalized) = Self::normalize_excluded_folder(&folder)
                && !unique
                    .iter()
                    .any(|existing: &PathBuf| paths_equal(existing, &normalized))
            {
                unique.push(normalized);
            }
        }
        self.excluded_folders = unique;
        for offset in self.lyric_offsets.values_mut() {
            *offset = (*offset).clamp(-10_000, 10_000);
        }
        self.crossfade = self.crossfade.min(Self::LONGEST_CROSSFADE);
        self
    }

    /// Follow music that moved from one place to another. Returns whether anything refers to it.
    pub fn relocate(&mut self, from: &std::path::Path, to: &std::path::Path) -> bool {
        let moved = |path: &std::path::Path| {
            let rest = strip_path_prefix(path, from)?;
            // Joining nothing would end the path with a separator.
            Some(if rest.as_os_str().is_empty() {
                to.to_path_buf()
            } else {
                to.join(rest)
            })
        };
        let mut changed = false;
        for folder in &mut self.excluded_folders {
            if let Some(new) = moved(folder) {
                *folder = new;
                changed = true;
            }
        }
        let affected: Vec<_> = self
            .lyric_offsets
            .keys()
            .filter_map(|path| Some((path.clone(), moved(path)?)))
            .collect();
        for (old, new) in affected {
            if let Some(offset) = self.lyric_offsets.remove(&old) {
                self.lyric_offsets.insert(new, offset);
                changed = true;
            }
        }
        changed
    }

    pub fn view(&self, kind: ViewKind) -> PageView {
        self.views.get(kind)
    }

    /// Carry over what an earlier version saved.
    pub(crate) fn adopt_older(&mut self) {
        let older = std::mem::take(&mut self.older);
        if let Some(amplitude) = older.volume.filter(|volume| volume.is_finite()) {
            // The same loudness, at another place of the control.
            self.volume = amplitude.clamp(0., 1.).sqrt();
        }
        if !self.views.is_empty() {
            return;
        }
        let mut adopt = |kinds: &[ViewKind], sort: Option<SortKey>, descending| {
            for kind in kinds {
                if let Some(sort) = sort {
                    let layout = kind.default_view().layout;
                    self.views.set(
                        *kind,
                        PageView {
                            layout,
                            sort,
                            descending,
                        },
                    );
                }
            }
        };
        adopt(
            &[
                ViewKind::Songs,
                ViewKind::Favorites,
                ViewKind::ArtistSongs,
                ViewKind::Genre,
                ViewKind::Folder,
            ],
            older.sort,
            older.descending,
        );
        adopt(
            &[ViewKind::Albums],
            older.album_sort,
            older.albums_descending,
        );
    }

    pub fn is_path_excluded(&self, path: &std::path::Path) -> bool {
        self.filter().excludes(path)
    }

    /// Resolve the exclusion rules once, before checking many paths.
    pub fn filter(&self) -> LibraryFilter {
        let mut folders = Vec::new();
        for folder in &self.excluded_folders {
            if folder.as_os_str().is_empty() {
                continue;
            }
            // Handle symlinked exclusion paths stored before canonicalization.
            if let Ok(canonical) = dunce::canonicalize(folder)
                && canonical != *folder
            {
                folders.push(canonical);
            }
            folders.push(folder.clone());
        }
        LibraryFilter {
            folders,
            minimum_duration: f64::from(self.minimum_duration),
        }
    }

    pub fn includes(&self, song: &crate::model::Song) -> bool {
        self.filter().includes(song)
    }

    /// Whether both sets of preferences show the same tracks.
    pub fn same_filter(&self, other: &Self) -> bool {
        self.minimum_duration == other.minimum_duration
            && self.excluded_folders == other.excluded_folders
    }
}

/// Resolved library filter rules.
pub struct LibraryFilter {
    folders: Vec<PathBuf>,
    minimum_duration: f64,
}

impl LibraryFilter {
    pub fn excludes(&self, path: &std::path::Path) -> bool {
        self.folders
            .iter()
            .any(|folder| path_starts_with(path, folder))
    }

    pub fn includes(&self, song: &crate::model::Song) -> bool {
        song.duration >= self.minimum_duration && !self.excludes(&song.path)
    }
}

pub(crate) fn paths_equal(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        let mut ca = a.components();
        let mut cb = b.components();
        loop {
            match (ca.next(), cb.next()) {
                (Some(x), Some(y)) => {
                    if !x
                        .as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&y.as_os_str().to_string_lossy())
                    {
                        return false;
                    }
                }
                (None, None) => return true,
                _ => return false,
            }
        }
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

pub(crate) fn strip_path_prefix<'a>(
    path: &'a std::path::Path,
    prefix: &std::path::Path,
) -> Option<&'a std::path::Path> {
    if prefix.as_os_str().is_empty() {
        return None;
    }
    #[cfg(windows)]
    {
        let mut p = path.components();
        for pre in prefix.components() {
            let cur = p.next()?;
            if !cur
                .as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&pre.as_os_str().to_string_lossy())
            {
                return None;
            }
        }
        Some(p.as_path())
    }
    #[cfg(not(windows))]
    {
        path.strip_prefix(prefix).ok()
    }
}

pub(crate) fn path_starts_with(path: &std::path::Path, prefix: &std::path::Path) -> bool {
    strip_path_prefix(path, prefix).is_some()
}

pub(crate) fn path_key(path: &std::path::Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub data: PathBuf,
    pub database: PathBuf,
    pub covers: PathBuf,
    /// Whether this is where the app keeps its data unless told otherwise.
    pub(crate) usual: bool,
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        if let Some(path) = std::env::var_os("MIXDIO_DATA_DIR")
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var_os("TREMORS_DATA_DIR").filter(|v| !v.is_empty()))
        {
            return Self::at(PathBuf::from(path));
        }
        let data = ProjectDirs::from("com", "Tremors", "Mixdio")
            .context("Cannot locate the local application data directory")?
            .data_local_dir()
            .to_path_buf();
        Ok(Self {
            usual: true,
            ..Self::at(data)?
        })
    }

    pub fn at(data: PathBuf) -> Result<Self> {
        let covers = data.join("covers");
        std::fs::create_dir_all(&covers)
            .with_context(|| format!("Cannot create {}", covers.display()))?;
        Ok(Self {
            database: data.join("library.sqlite3"),
            covers,
            data,
            usual: false,
        })
    }
}
