// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! CUE sheets, which describe the tracks inside one or a few long audio files.

use super::{covers::is_cached, surroundings::Surroundings, tags};
use crate::{
    cue::{self, CueSheet, CueTrack},
    model::{AlbumArtist, Song, TrackDetails},
    playback::decoder::{AudioStreamInfo, probe_audio_info},
};
use anyhow::Result;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// The tracks of one sheet.
pub(super) struct SheetTracks {
    pub songs: Vec<Song>,
    /// The audio they are part of, which is not a track itself.
    pub audio: Vec<PathBuf>,
    /// How many of them the library has as they are.
    pub unchanged: usize,
    pub warnings: Vec<String>,
}

/// The tracks of one CUE sheet, without comparing them to the library.
pub fn read_cue_sheet(path: &Path, covers: &Path) -> Result<Vec<Song>> {
    read(path, covers, &HashMap::new(), &Surroundings::of(path)).map(|sheet| sheet.songs)
}

pub(super) fn read(
    path: &Path,
    covers: &Path,
    existing: &HashMap<&Path, &Song>,
    surroundings: &Surroundings,
) -> Result<SheetTracks> {
    let (sheet, warnings) = cue::parse_cue_file_with_warnings(path)?;
    let (file_size, sheet_time, _) = super::fingerprint(path);
    let folder_art_stamp = surroundings.art_stamp(path);

    let mut audio: Vec<PathBuf> = Vec::new();
    for track in &sheet.tracks {
        if !audio.contains(&track.audio_file) {
            audio.push(track.audio_file.clone());
        }
    }
    let times: HashMap<_, _> = audio
        .iter()
        .map(|file| (file.as_path(), super::fingerprint(file).1))
        .collect();
    let modified = |track: &CueTrack| sheet_time ^ times[&*track.audio_file].rotate_left(7);

    // Looking into the audio takes long, so do that only for tracks that changed.
    let mut sounds = HashMap::new();
    let mut songs = Vec::with_capacity(sheet.tracks.len());
    let mut unchanged = 0;
    for track in &sheet.tracks {
        let virtual_path = cue::virtual_track_path(path, track.number);
        let modified_ns = modified(track);
        let known = existing.get(virtual_path.as_path()).filter(|song| {
            song.details.file_size == file_size
                && modified_ns > 0
                && song.details.modified_ns == modified_ns
                && song.details.folder_art_stamp == folder_art_stamp
                && song.cover.as_deref().is_none_or(is_cached)
        });
        if let Some(known) = known {
            unchanged += 1;
            songs.push((**known).clone());
            continue;
        }
        let file = track.audio_file.as_path();
        if !sounds.contains_key(file) {
            let sound = probe_audio_info(file)?;
            sounds.insert(file, (sound, tags::cover_of(file, covers, surroundings)));
        }
        let (sound, cover) = &sounds[file];
        let mut song = song(&sheet, track, sound);
        song.path = virtual_path;
        song.cover.clone_from(cover);
        song.details.file_size = file_size;
        song.details.modified_ns = modified_ns;
        song.details.folder_art_stamp = folder_art_stamp;
        songs.push(song);
    }
    Ok(SheetTracks {
        songs,
        audio,
        unchanged,
        warnings,
    })
}

fn song(sheet: &CueSheet, track: &CueTrack, sound: &AudioStreamInfo) -> Song {
    let end = track.end_secs.or(sound.duration_secs).unwrap_or(0.);
    let composer = Some(&track.composer).filter(|composer| !composer.is_empty());
    let tags = [
        ("ISRC", track.isrc.as_ref()),
        ("Composer", composer),
        ("ReplayGain album", sheet.replaygain_album_gain.as_ref()),
        (
            "ReplayGain album peak",
            sheet.replaygain_album_peak.as_ref(),
        ),
    ];
    Song {
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: sheet.album.clone(),
        album_artist: sheet.album_artist.clone(),
        genre: sheet.genre.clone(),
        year: sheet.year,
        track: Some(track.number),
        disc: sheet.disc,
        duration: (end - track.start_secs).max(0.),
        details: TrackDetails {
            bitrate: sound.bitrate_kbps,
            sample_rate: Some(sound.sample_rate),
            channels: Some(sound.channels as u8),
            bit_depth: sound.bit_depth,
            format: format!("{} · CUE", sound.codec),
            tags: tags
                .into_iter()
                .filter_map(|(name, value)| Some((name.into(), value?.clone())))
                .collect(),
            composer: track.composer.clone(),
            catalog_number: sheet.catalog.clone().unwrap_or_default(),
            is_dsd: sound.is_dsd,
            dsd_rate: sound.dsd_rate,
            cue_audio_path: Some(track.audio_file.clone()),
            cue_start_secs: Some(track.start_secs),
            cue_end_secs: track.end_secs,
            // One sheet is one album, whatever it says about the artist.
            album_artist: AlbumArtist::Tagged,
            ..TrackDetails::default()
        },
        ..Song::default()
    }
}
