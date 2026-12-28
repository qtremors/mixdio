// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Portable UTF-8 M3U playlists. Entries preserve order and duplicates. A track of a CUE sheet is
//! written as the file that holds it and the time where it starts, which some players understand too.

use crate::{file_io::atomic_write, model::Song};
use anyhow::{Result, bail, ensure};
use std::{
    io::Read,
    path::{Component, Path, PathBuf},
};

const MAX_PLAYLIST_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistEntry {
    pub path: PathBuf,
    /// Seconds into the file, for one track out of many.
    pub start: Option<f64>,
}

#[derive(Debug)]
pub struct ImportedPlaylist {
    pub name: String,
    pub entries: Vec<PlaylistEntry>,
    pub warnings: Vec<String>,
}

pub fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(result.components().next_back(), Some(Component::Normal(_))) =>
            {
                result.pop();
            }
            Component::ParentDir if result.has_root() => {}
            _ => result.push(component.as_os_str()),
        }
    }
    result
}

const START: &str = "#EXTVLCOPT:start-time=";
const STOP: &str = "#EXTVLCOPT:stop-time=";
const MAX_PLAYLIST_WARNINGS: usize = 100;

fn push_warning(warnings: &mut Vec<String>, suppressed: &mut usize, message: String) {
    if warnings.len() < MAX_PLAYLIST_WARNINGS {
        warnings.push(message);
    } else {
        *suppressed += 1;
    }
}

pub fn read(path: &Path) -> Result<ImportedPlaylist> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_PLAYLIST_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PLAYLIST_BYTES {
        bail!("Playlist exceeds the 8 MiB limit");
    }
    let text = crate::text::decode(&bytes);
    let parent = dunce::canonicalize(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported playlist");
    let mut playlist = ImportedPlaylist {
        name: stem.chars().take(120).collect(),
        entries: Vec::new(),
        warnings: Vec::new(),
    };
    let mut suppressed = 0usize;
    let mut start = None;
    for (index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            if let Some(time) = line.strip_prefix(START) {
                start = time
                    .trim()
                    .parse()
                    .ok()
                    .filter(|time: &f64| time.is_finite() && *time >= 0.);
            }
            continue;
        }
        // Options belong to the next entry only.
        let start = start.take();
        let is_file_url = line.len() >= 5 && line.as_bytes()[..5].eq_ignore_ascii_case(b"file:");
        let entry = if is_file_url {
            match url::Url::parse(line)
                .ok()
                .and_then(|url| url.to_file_path().ok())
            {
                Some(path) => path,
                None => {
                    push_warning(
                        &mut playlist.warnings,
                        &mut suppressed,
                        format!("Line {}: unsupported file URL", index + 1),
                    );
                    continue;
                }
            }
        } else if line.contains("://") {
            push_warning(
                &mut playlist.warnings,
                &mut suppressed,
                format!("Line {}: only local music files can be imported", index + 1),
            );
            continue;
        } else {
            #[cfg(not(windows))]
            {
                let bytes = line.as_bytes();
                let windows_drive = bytes.len() >= 3
                    && bytes[0].is_ascii_alphabetic()
                    && bytes[1] == b':'
                    && matches!(bytes[2], b'\\' | b'/');
                if windows_drive || line.starts_with("\\\\") {
                    push_warning(
                        &mut playlist.warnings,
                        &mut suppressed,
                        format!(
                            "Line {}: this path belongs to another operating system",
                            index + 1
                        ),
                    );
                    continue;
                }
            }
            if parent.join(line).is_file() {
                PathBuf::from(line)
            } else {
                PathBuf::from(line.replace('\\', "/"))
            }
        };
        let joined = if entry.is_absolute() {
            entry
        } else {
            parent.join(entry)
        };
        // Resolve symlinks on the real path before falling back to lexical normalization so
        // `symlink_dir/../track.flac` resolves through the symlink target's parent.
        let resolved =
            dunce::canonicalize(&joined).or_else(|_| dunce::canonicalize(normalize(&joined)));
        match resolved {
            Ok(path) if path.is_file() => playlist.entries.push(PlaylistEntry { path, start }),
            _ => push_warning(
                &mut playlist.warnings,
                &mut suppressed,
                format!("Missing file: {}", normalize(&joined).display()),
            ),
        }
    }
    if suppressed > 0 {
        playlist
            .warnings
            .push(format!("... and {suppressed} more playlist warnings"));
    }
    if playlist.entries.is_empty() {
        bail!(
            "No readable local music files in this playlist. {}",
            playlist.warnings.first().cloned().unwrap_or_default()
        );
    }
    Ok(playlist)
}

/// The track of an album in one file that starts nearest to a time.
pub fn track_at<S: AsRef<Song>>(tracks: &[S], at: f64) -> Option<&S> {
    let distance = |song: &S| (song.as_ref().details.cue_start_secs.unwrap_or(0.) - at).abs();
    tracks
        .iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

fn relative_path(path: &Path, parent: &Path) -> Option<PathBuf> {
    let path: Vec<_> = path.components().collect();
    let base: Vec<_> = parent.components().collect();
    if path.first() != base.first() {
        return None;
    }
    let common = path.iter().zip(&base).take_while(|(a, b)| a == b).count();
    let mut relative = PathBuf::new();
    for _ in common..base.len() {
        relative.push("..");
    }
    for component in &path[common..] {
        relative.push(component.as_os_str());
    }
    Some(relative)
}

/// Write a playlist. Returns a note for every track that had to be left out.
pub fn write(path: &Path, songs: &[Song], relative: bool) -> Result<Vec<String>> {
    ensure!(
        path.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "m3u" | "m3u8")),
        "Choose a .m3u or .m3u8 playlist filename"
    );
    let parent = dunce::canonicalize(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let mut content = String::from("#EXTM3U\n");
    let mut warnings = Vec::new();
    let mut suppressed = 0;
    let mut written = 0;
    for song in songs {
        let file = song.details.cue_audio_path.as_ref().unwrap_or(&song.path);
        let Ok(source) = dunce::canonicalize(file) else {
            let note = format!("Missing file left out: {}", file.display());
            push_warning(&mut warnings, &mut suppressed, note);
            continue;
        };
        let exported = if relative {
            relative_path(&source, &parent).unwrap_or(source)
        } else {
            source
        };
        let is_relative = !exported.is_absolute();
        let name = format!("{} - {}", song.artist, song.title).replace(['\r', '\n'], " ");
        let Some(entry) = exported
            .to_str()
            .filter(|entry| !entry.contains(['\r', '\n']))
        else {
            let note = format!("Name not possible in a playlist: {}", exported.display());
            push_warning(&mut warnings, &mut suppressed, note);
            continue;
        };
        #[cfg(windows)]
        let entry = entry.replace('\\', "/");
        // Prefix relative names starting with '#', whitespace, or 'file:' so M3U import cannot
        // misread them as comments, trimmed paths, or file URLs.
        let needs_dot_prefix = is_relative
            && (entry.starts_with('#')
                || entry.chars().next().is_some_and(char::is_whitespace)
                || (entry.len() >= 5 && entry.as_bytes()[..5].eq_ignore_ascii_case(b"file:")));
        let mut options = String::new();
        if let Some(start) = song.details.cue_start_secs {
            let stop = start + song.duration.max(0.);
            options = format!("{START}{start:.3}\n{STOP}{stop:.3}\n");
        }
        written += 1;
        content.push_str(&format!(
            "#EXTINF:{},{}\n{}{}{}\n",
            song.duration.max(0.) as u64,
            name,
            options,
            if needs_dot_prefix { "./" } else { "" },
            entry
        ));
    }
    ensure!(
        written > 0 || songs.is_empty(),
        "None of these tracks can be exported. {}",
        warnings.first().map_or("", String::as_str)
    );
    if suppressed > 0 {
        warnings.push(format!("... and {suppressed} more playlist warnings"));
    }
    atomic_write(path, content.as_bytes())?;
    Ok(warnings)
}
