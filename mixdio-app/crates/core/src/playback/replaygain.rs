// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Offline EBU R128 / ReplayGain 2.0 loudness & true-peak scanner and atomic tag writer.

use super::{decoder::UniversalDecoder, holding::Holder};
use anyhow::{Context, Result, anyhow};
use ebur128::{EbuR128, Mode};
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    tag::{ItemKey, Tag},
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// Standard ReplayGain 2.0 reference loudness (-18.0 LUFS).
const REPLAYGAIN_REF_LUFS: f64 = -18.0;

#[derive(Clone, Debug, PartialEq)]
pub struct ReplayGainResult {
    pub path: PathBuf,
    pub track_gain_db: f64,
    pub track_peak: f64,
    pub album_gain_db: Option<f64>,
    pub album_peak: Option<f64>,
}

/// Nothing if it was cancelled, which can happen in the middle of a long file.
fn analyze_file_state(path: &Path, cancel: &AtomicBool) -> Result<Option<(EbuR128, f64, f64)>> {
    let mut decoder = UniversalDecoder::open(path)?;
    let channels = u32::from(decoder.channels());
    let rate = decoder.sample_rate();
    let mut ebu = EbuR128::new(channels, rate, Mode::I | Mode::TRUE_PEAK)
        .map_err(|e| anyhow!("Cannot initialize EBU R128 analyzer: {e:?}"))?;
    let mut buf = Vec::with_capacity(4096 * channels as usize);
    let mut total_samples = 0usize;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let n = decoder.read_samples(&mut buf, 4096 * channels as usize);
        if n == 0 {
            break;
        }
        total_samples += n;
        ebu.add_frames_f32(&buf[..n])
            .map_err(|e| anyhow!("EBU R128 frame error: {e:?}"))?;
    }
    if total_samples == 0 {
        anyhow::bail!("No audio frames decoded from {}", path.display());
    }
    let lufs = ebu
        .loudness_global()
        .map_err(|e| anyhow!("EBU R128 loudness error: {e:?}"))?;
    let gain_db = if lufs.is_finite() {
        (REPLAYGAIN_REF_LUFS - lufs).clamp(-48.0, 24.0)
    } else {
        0.0
    };
    let mut peak = 0.0f64;
    for ch in 0..channels {
        if let Ok(p) = ebu.true_peak(ch)
            && p.is_finite()
        {
            peak = peak.max(p);
        }
    }
    Ok(Some((ebu, gain_db, peak.max(0.000_001))))
}

/// Scan a group of tracks (an album or single track) offline using EBU R128 + True Peak.
pub fn scan_group(paths: &[PathBuf], cancel: &AtomicBool) -> Result<Vec<ReplayGainResult>> {
    let mut states = Vec::with_capacity(paths.len());
    let mut track_stats = Vec::with_capacity(paths.len());
    for path in paths {
        let Some((state, gain, peak)) = analyze_file_state(path, cancel)? else {
            return Ok(Vec::new());
        };
        states.push(state);
        track_stats.push((path.clone(), gain, peak));
    }
    let (album_gain, album_peak) = if states.len() > 1 {
        let album_lufs = EbuR128::loudness_global_multiple(states.iter()).ok();
        let gain = album_lufs
            .filter(|v| v.is_finite())
            .map(|lufs| (REPLAYGAIN_REF_LUFS - lufs).clamp(-48.0, 24.0))
            .or_else(|| {
                let sum: f64 = track_stats.iter().map(|(_, g, _)| *g).sum();
                Some(sum / track_stats.len() as f64)
            });
        let peak = track_stats
            .iter()
            .map(|(_, _, p)| *p)
            .fold(0.0f64, f64::max);
        (gain, Some(peak.max(0.000_001)))
    } else {
        (None, None)
    };
    Ok(track_stats
        .into_iter()
        .map(|(path, track_gain_db, track_peak)| ReplayGainResult {
            path,
            track_gain_db,
            track_peak,
            album_gain_db: album_gain,
            album_peak,
        })
        .collect())
}

/// Formats whose containers support writing ReplayGain tags safely.
pub fn supports_replaygain_tags(path: &Path) -> bool {
    if crate::cue::split_virtual_track_path(path).is_some() {
        return false;
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    !matches!(
        ext.as_str(),
        "" | "dsf"
            | "dff"
            | "caf"
            | "mka"
            | "webm"
            | "weba"
            | "tta"
            | "au"
            | "snd"
            | "w64"
            | "rf64"
            | "cue"
    )
}

/// Write ReplayGain 2.0 tags into a local audio file atomically via a temp copy + swap.
pub fn write_replaygain_tags(result: &ReplayGainResult, holder: &Holder) -> Result<()> {
    let path = &result.path;
    anyhow::ensure!(
        supports_replaygain_tags(path),
        "ReplayGain tags are not supported for this file format"
    );
    let sym_meta = std::fs::symlink_metadata(path)
        .with_context(|| format!("Cannot inspect {}", path.display()))?;
    anyhow::ensure!(
        !sym_meta.file_type().is_symlink(),
        "Cannot write ReplayGain tags to a symbolic link"
    );
    anyhow::ensure!(
        sym_meta.file_type().is_file(),
        "Not a regular audio file: {}",
        path.display()
    );
    anyhow::ensure!(
        !sym_meta.permissions().readonly(),
        "The music file is read-only"
    );
    let stamp = crate::scanner::fingerprint(path);
    let mut tagged = crate::metadata::open(path)
        .with_context(|| format!("Cannot read tags from {}", path.display()))?;
    let expected_type = tagged.file_type();
    let expected_rate = tagged.properties().sample_rate();
    let expected_channels = tagged.properties().channels();
    let tag_type = tagged.primary_tag_type();
    if tagged.primary_tag().is_none() {
        tagged.insert_tag(Tag::new(tag_type));
    }
    let Some(tag) = tagged.primary_tag_mut() else {
        anyhow::bail!("This file format does not support ReplayGain tags");
    };
    tag.insert_text(
        ItemKey::ReplayGainTrackGain,
        format!("{:+.2} dB", result.track_gain_db),
    );
    tag.insert_text(
        ItemKey::ReplayGainTrackPeak,
        format!("{:.6}", result.track_peak),
    );
    if let Some(ag) = result.album_gain_db {
        tag.insert_text(ItemKey::ReplayGainAlbumGain, format!("{ag:+.2} dB"));
    }
    if let Some(ap) = result.album_peak {
        tag.insert_text(ItemKey::ReplayGainAlbumPeak, format!("{ap:.6}"));
    }

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut src = std::fs::File::open(path)?;
        std::io::copy(&mut src, temp.as_file_mut())?;
        if let Ok(meta) = src.metadata() {
            let _ = temp.as_file().set_permissions(meta.permissions());
        }
    }
    use std::io::{Seek, SeekFrom};
    temp.as_file_mut().seek(SeekFrom::Start(0))?;
    tagged
        .save_to(temp.as_file_mut(), WriteOptions::default())
        .with_context(|| format!("Cannot write ReplayGain tags to {}", path.display()))?;
    anyhow::ensure!(
        temp.as_file().metadata()?.len() > 0,
        "ReplayGain tag write produced an empty file; original file was kept"
    );
    temp.as_file_mut().seek(SeekFrom::Start(0))?;
    let verified = lofty::read_from(temp.as_file_mut())
        .context("Updated file did not pass validation; original file was kept")?;
    anyhow::ensure!(
        verified.file_type() == expected_type
            && verified.properties().sample_rate() == expected_rate
            && verified.properties().channels() == expected_channels,
        "Updated audio properties changed; original file was kept"
    );
    anyhow::ensure!(
        crate::scanner::fingerprint(path) == stamp,
        "File changed while saving ReplayGain tags; original file was kept"
    );
    crate::file_io::replace(path, temp, holder).context("Cannot replace the music file")
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::probe::Probe;

    #[test]
    fn scans_and_writes_replaygain_tags_offline() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..44_100 {
            let s = ((2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 44_100.0).sin()
                * 0.25
                * i16::MAX as f32) as i16;
            writer.write_sample(s).unwrap();
            writer.write_sample(s).unwrap();
        }
        writer.finalize().unwrap();

        let cancelled = scan_group(std::slice::from_ref(&path), &AtomicBool::new(true));
        assert!(cancelled.unwrap().is_empty());

        let cancel = AtomicBool::new(false);
        let results = scan_group(std::slice::from_ref(&path), &cancel).unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].track_gain_db.is_finite());
        assert!(results[0].track_peak > 0.2 && results[0].track_peak < 0.35);

        write_replaygain_tags(&results[0], &Holder::default()).unwrap();
        let tagged = Probe::open(&path).unwrap().read().unwrap();
        let tag = tagged.primary_tag().unwrap();
        assert!(tag.get_string(ItemKey::ReplayGainTrackGain).is_some());
        assert!(tag.get_string(ItemKey::ReplayGainTrackPeak).is_some());
    }

    #[test]
    fn unsupported_formats_are_rejected_without_claiming_success() {
        assert!(supports_replaygain_tags(Path::new("/music/song.flac")));
        assert!(supports_replaygain_tags(Path::new("/music/song.mp3")));
        assert!(supports_replaygain_tags(Path::new("/music/song.wav")));
        assert!(!supports_replaygain_tags(Path::new("/music/track.dsf")));
        assert!(!supports_replaygain_tags(Path::new("/music/track.dff")));
        assert!(!supports_replaygain_tags(Path::new("/music/track.webm")));
        assert!(!supports_replaygain_tags(Path::new("/music/track.mka")));
        assert!(!supports_replaygain_tags(Path::new("/music/track.caf")));
        assert!(!supports_replaygain_tags(Path::new("/music/Album.cue#01")));

        let dir = tempfile::tempdir().unwrap();
        let dsf = dir.path().join("track.dsf");
        std::fs::write(&dsf, b"dummy").unwrap();
        let result = ReplayGainResult {
            path: dsf,
            track_gain_db: -3.0,
            track_peak: 0.8,
            album_gain_db: None,
            album_peak: None,
        };
        assert!(write_replaygain_tags(&result, &Holder::default()).is_err());
    }
}
