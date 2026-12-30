// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Pure-Rust CUE sheet parser for single-file and multi-file lossless album rips.

use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub struct CueSheet {
    pub cue_path: PathBuf,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<u32>,
    pub disc: Option<u32>,
    pub catalog: Option<String>,
    pub replaygain_album_gain: Option<String>,
    pub replaygain_album_peak: Option<String>,
    pub tracks: Vec<CueTrack>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CueTrack {
    pub number: u32,
    pub audio_file: PathBuf,
    pub title: String,
    pub artist: String,
    pub composer: String,
    pub isrc: Option<String>,
    pub start_secs: f64,
    pub end_secs: Option<f64>,
}

/// Build a unique virtual path representing track `number` inside `cue_path`.
pub fn virtual_track_path(cue_path: &Path, number: u32) -> PathBuf {
    let mut os = cue_path.as_os_str().to_os_string();
    os.push(format!("#{number:02}"));
    PathBuf::from(os)
}

/// If `path` is a CUE virtual track path (`.../Album.cue#01`), return `(cue_path, track_number)`.
pub fn split_virtual_track_path(path: &Path) -> Option<(PathBuf, u32)> {
    let text = path.to_str()?;
    let (base, suffix) = text.rsplit_once('#')?;
    if !base.to_ascii_lowercase().ends_with(".cue") {
        return None;
    }
    let number: u32 = suffix.parse().ok()?;
    Some((PathBuf::from(base), number))
}

fn parse_cue_timestamp(raw: &str) -> Option<f64> {
    let mut parts = raw.trim().split(':');
    let mins: f64 = parts.next()?.parse().ok()?;
    let secs: f64 = parts.next()?.parse().ok()?;
    let frames: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || secs >= 60.0 || frames >= 75.0 {
        return None;
    }
    Some(mins * 60.0 + secs + frames / 75.0)
}

fn unquote(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].replace("\"\"", "\"")
    } else {
        trimmed.to_owned()
    }
}

fn parse_file_directive(rest: &str) -> Option<String> {
    let trimmed = rest.trim();
    if let Some(after_quote) = trimmed.strip_prefix('"') {
        let end = after_quote.find('"')?;
        return Some(after_quote[..end].to_owned());
    }
    // Unquoted: everything before the last whitespace-delimited type keyword (WAVE/MP3/BINARY/AIFF).
    let (name, _) = trimmed.rsplit_once(char::is_whitespace)?;
    Some(name.trim().to_owned())
}

/// Whether `candidate` resolves (following symlinks) to an existing file inside `dir`.
pub(crate) fn is_within_dir(candidate: &Path, dir: &Path) -> bool {
    if !candidate.is_file() {
        return false;
    }
    let Ok(canonical_dir) = dunce::canonicalize(dir) else {
        return false;
    };
    let Ok(canonical_file) = dunce::canonicalize(candidate) else {
        return false;
    };
    crate::settings::path_starts_with(&canonical_file, &canonical_dir)
}

enum ResolvedFile {
    Found(PathBuf),
    Missing,
    Escaped,
}

fn is_within_canonical_dir(candidate: &Path, canonical_dir: Option<&Path>) -> bool {
    if !candidate.is_file() {
        return false;
    }
    let Some(dir) = canonical_dir else {
        return false;
    };
    let Ok(canonical_file) = dunce::canonicalize(candidate) else {
        return false;
    };
    crate::settings::path_starts_with(&canonical_file, dir)
}

fn resolve_audio_file(cue_dir: &Path, referenced: &str) -> ResolvedFile {
    use std::path::Component;
    // Normalize Windows separators inside CUE sheets when read on Linux.
    let normalized = referenced.replace('\\', "/");
    let ref_path = Path::new(&normalized);
    if ref_path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return ResolvedFile::Escaped;
    }
    let canonical_dir = dunce::canonicalize(cue_dir).ok();
    if ref_path.is_absolute() {
        return if is_within_canonical_dir(ref_path, canonical_dir.as_deref()) {
            ResolvedFile::Found(ref_path.to_path_buf())
        } else {
            ResolvedFile::Escaped
        };
    }
    let direct = cue_dir.join(&normalized);
    if direct.is_file() {
        return if is_within_canonical_dir(&direct, canonical_dir.as_deref()) {
            ResolvedFile::Found(direct)
        } else {
            ResolvedFile::Escaped
        };
    }
    let Some(filename) = ref_path.file_name() else {
        return ResolvedFile::Missing;
    };
    let same_dir = cue_dir.join(filename);
    if same_dir.is_file() {
        return if is_within_canonical_dir(&same_dir, canonical_dir.as_deref()) {
            ResolvedFile::Found(same_dir)
        } else {
            ResolvedFile::Escaped
        };
    }
    // Case-insensitive & extension-swapped fallback (common when .wav CUEs point to .flac/.wv/.ape).
    let target_lower = filename.to_string_lossy().to_ascii_lowercase();
    let target_stem = Path::new(filename)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let Ok(read_dir) = fs::read_dir(cue_dir) else {
        return ResolvedFile::Missing;
    };
    let entries: Vec<_> = read_dir.flatten().collect();
    for entry in &entries {
        if entry.file_name().to_string_lossy().to_ascii_lowercase() == target_lower
            && entry.path().is_file()
        {
            let path = entry.path();
            return if is_within_canonical_dir(&path, canonical_dir.as_deref()) {
                ResolvedFile::Found(path)
            } else {
                ResolvedFile::Escaped
            };
        }
    }
    let lossless_exts = [
        "flac", "wv", "ape", "wav", "aiff", "aif", "m4a", "alac", "tta", "w64", "opus",
    ];
    for ext in lossless_exts {
        let wanted = format!("{target_stem}.{ext}");
        for entry in &entries {
            if entry.file_name().to_string_lossy().to_ascii_lowercase() == wanted
                && entry.path().is_file()
            {
                let path = entry.path();
                return if is_within_canonical_dir(&path, canonical_dir.as_deref()) {
                    ResolvedFile::Found(path)
                } else {
                    ResolvedFile::Escaped
                };
            }
        }
    }
    ResolvedFile::Missing
}

pub fn parse_cue_file(path: &Path) -> Result<CueSheet> {
    parse_cue_file_with_warnings(path).map(|(sheet, _)| sheet)
}

pub(crate) fn parse_cue_file_with_warnings(path: &Path) -> Result<(CueSheet, Vec<String>)> {
    let bytes = fs::read(path).with_context(|| format!("Cannot read {}", path.display()))?;
    parse_cue_str_with_warnings(path, &crate::text::decode(&bytes))
}

pub fn parse_cue_str(cue_path: &Path, content: &str) -> Result<CueSheet> {
    parse_cue_str_with_warnings(cue_path, content).map(|(sheet, _)| sheet)
}

pub(crate) fn parse_cue_str_with_warnings(
    cue_path: &Path,
    content: &str,
) -> Result<(CueSheet, Vec<String>)> {
    let cue_dir = cue_path.parent().unwrap_or_else(|| Path::new("."));
    let mut sheet = CueSheet {
        cue_path: cue_path.to_path_buf(),
        album: cue_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown Album")
            .to_owned(),
        album_artist: String::new(),
        genre: String::new(),
        year: None,
        disc: None,
        catalog: None,
        replaygain_album_gain: None,
        replaygain_album_peak: None,
        tracks: Vec::new(),
    };

    let mut current_file: Option<PathBuf> = None;
    let mut current_track: Option<CueTrack> = None;
    let mut current_index00: Option<f64> = None;
    let mut seen_index01 = false;
    let mut warnings = Vec::new();
    let mut skipped_outside = 0usize;

    let flush_track =
        |sheet: &mut CueSheet, track: Option<CueTrack>, seen_01: bool, idx00: Option<f64>| {
            if let Some(mut t) = track {
                if !seen_01 && let Some(start) = idx00 {
                    t.start_secs = start;
                }
                if t.artist.is_empty() {
                    t.artist = sheet.album_artist.clone();
                }
                if t.title.is_empty() {
                    t.title = format!("Track {:02}", t.number);
                }
                sheet.tracks.push(t);
            }
        };

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let (cmd, rest) = match line.split_once(char::is_whitespace) {
            Some((c, r)) => (c.to_ascii_uppercase(), r.trim()),
            None => continue,
        };
        match cmd.as_str() {
            "REM" => {
                if let Some((key, val)) = rest.split_once(char::is_whitespace) {
                    let val = unquote(val);
                    match key.to_ascii_uppercase().as_str() {
                        "GENRE" if sheet.genre.is_empty() => sheet.genre = val,
                        "DATE" if sheet.year.is_none() => {
                            sheet.year = val.get(..4).and_then(|y| y.parse().ok());
                        }
                        "DISCNUMBER" if sheet.disc.is_none() => {
                            sheet.disc = val.split('/').next().and_then(|d| d.trim().parse().ok());
                        }
                        "REPLAYGAIN_ALBUM_GAIN" => sheet.replaygain_album_gain = Some(val),
                        "REPLAYGAIN_ALBUM_PEAK" => sheet.replaygain_album_peak = Some(val),
                        _ => {}
                    }
                }
            }
            "CATALOG" => sheet.catalog = Some(unquote(rest)),
            "FILE" => {
                flush_track(
                    &mut sheet,
                    current_track.take(),
                    seen_index01,
                    current_index00,
                );
                seen_index01 = false;
                current_index00 = None;
                current_file = None;
                if let Some(filename) = parse_file_directive(rest) {
                    match resolve_audio_file(cue_dir, &filename) {
                        ResolvedFile::Found(path) => current_file = Some(path),
                        ResolvedFile::Missing => {}
                        ResolvedFile::Escaped => {
                            skipped_outside += 1;
                            let warning = format!(
                                "{}: skipped audio file outside its folder: {filename}",
                                cue_path.display()
                            );
                            log::warn!("{warning}");
                            warnings.push(warning);
                        }
                    }
                }
            }
            "TRACK" => {
                flush_track(
                    &mut sheet,
                    current_track.take(),
                    seen_index01,
                    current_index00,
                );
                seen_index01 = false;
                current_index00 = None;
                let mut parts = rest.split_whitespace();
                let num = parts.next().and_then(|n| n.parse::<u32>().ok());
                let kind = parts.next().unwrap_or("");
                if let (Some(number), Some(audio_file)) = (num, current_file.clone())
                    && kind.eq_ignore_ascii_case("AUDIO")
                {
                    current_track = Some(CueTrack {
                        number,
                        audio_file,
                        title: String::new(),
                        artist: String::new(),
                        composer: String::new(),
                        isrc: None,
                        start_secs: 0.0,
                        end_secs: None,
                    });
                }
            }
            "TITLE" => {
                let value = unquote(rest);
                if let Some(track) = &mut current_track {
                    track.title = value;
                } else {
                    sheet.album = value;
                }
            }
            "PERFORMER" => {
                let value = unquote(rest);
                if let Some(track) = &mut current_track {
                    track.artist = value;
                } else {
                    sheet.album_artist = value;
                }
            }
            "SONGWRITER" => {
                let value = unquote(rest);
                if let Some(track) = &mut current_track {
                    track.composer = value;
                }
            }
            "ISRC" => {
                if let Some(track) = &mut current_track {
                    track.isrc = Some(unquote(rest));
                }
            }
            "INDEX" => {
                if let Some(track) = &mut current_track {
                    let mut parts = rest.split_whitespace();
                    let idx_num = parts.next().and_then(|s| s.parse::<u32>().ok());
                    let ts = parts.next().and_then(parse_cue_timestamp);
                    if let (Some(idx), Some(secs)) = (idx_num, ts) {
                        if idx == 1 {
                            track.start_secs = secs;
                            seen_index01 = true;
                        } else if idx == 0 {
                            current_index00 = Some(secs);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    flush_track(
        &mut sheet,
        current_track.take(),
        seen_index01,
        current_index00,
    );

    if sheet.tracks.is_empty() {
        if skipped_outside > 0 {
            bail!("CUE sheet references audio outside its folder");
        }
        bail!("None of the audio this CUE sheet names could be found");
    }

    // Assign end_secs for consecutive tracks sharing the same backing audio file.
    for i in 0..sheet.tracks.len().saturating_sub(1) {
        if sheet.tracks[i].audio_file == sheet.tracks[i + 1].audio_file {
            let next_start = sheet.tracks[i + 1].start_secs;
            if next_start > sheet.tracks[i].start_secs {
                sheet.tracks[i].end_secs = Some(next_start);
            }
        }
    }
    if sheet.album_artist.is_empty() {
        sheet.album_artist = sheet
            .tracks
            .first()
            .map(|t| t.artist.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown Artist".into());
    }
    Ok((sheet, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_file_album_cue_with_flac_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("Dark Side.flac");
        fs::write(&audio, b"dummy").unwrap();
        let cue = dir.path().join("Dark Side.cue");
        let text = r#"REM GENRE "Progressive Rock"
REM DATE 1973
REM DISCNUMBER 1
CATALOG 0077774600125
PERFORMER "Pink Floyd"
TITLE "The Dark Side of the Moon"
FILE "Dark Side.wav" WAVE
  TRACK 01 AUDIO
    TITLE "Speak to Me"
    PERFORMER "Pink Floyd"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Breathe (In the Air)"
    INDEX 00 01:05:30
    INDEX 01 01:07:37
  TRACK 03 AUDIO
    TITLE "On the Run"
    INDEX 01 03:54:00
"#;
        let sheet = parse_cue_str(&cue, text).unwrap();
        assert_eq!(sheet.album, "The Dark Side of the Moon");
        assert_eq!(sheet.album_artist, "Pink Floyd");
        assert_eq!(sheet.genre, "Progressive Rock");
        assert_eq!(sheet.year, Some(1973));
        assert_eq!(sheet.tracks.len(), 3);
        assert_eq!(sheet.tracks[0].audio_file, audio);
        assert_eq!(sheet.tracks[0].start_secs, 0.0);
        assert!((sheet.tracks[0].end_secs.unwrap() - (67.0 + 37.0 / 75.0)).abs() < 1e-6);
        assert_eq!(sheet.tracks[1].artist, "Pink Floyd");
        assert_eq!(sheet.tracks[2].end_secs, None);

        let vpath = virtual_track_path(&cue, 2);
        assert_eq!(split_virtual_track_path(&vpath), Some((cue, 2)));
    }
}
