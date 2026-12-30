// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Everything the library keeps about one audio file, read from its tags and its sound.

use super::{covers::cache_cover, surroundings::Surroundings};
use crate::{
    metadata,
    model::{AlbumArtist, Song, TrackDetails},
    picture,
    playback::{decoder, dsd},
};
use anyhow::{Context, Result, bail};
use lofty::{
    config::ParseOptions,
    file::{AudioFile, FileType, TaggedFile, TaggedFileExt},
    mpeg::MpegFile,
    picture::PictureType,
    tag::{Accessor, ItemKey, Tag, TagType},
};
use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

/// Tags shown and searched as they are.
const KEPT_TAGS: &[(&str, ItemKey)] = &[
    ("Composer", ItemKey::Composer),
    ("Conductor", ItemKey::Conductor),
    ("Lyricist", ItemKey::Lyricist),
    ("Publisher", ItemKey::Publisher),
    ("Catalog #", ItemKey::CatalogNumber),
    ("ISRC", ItemKey::Isrc),
    ("Comment", ItemKey::Comment),
    ("Language", ItemKey::Language),
    ("Mood", ItemKey::Mood),
    ("Key", ItemKey::InitialKey),
    ("BPM", ItemKey::Bpm),
    ("ReplayGain track", ItemKey::ReplayGainTrackGain),
    ("ReplayGain peak", ItemKey::ReplayGainTrackPeak),
    ("ReplayGain album", ItemKey::ReplayGainAlbumGain),
    ("ReplayGain album peak", ItemKey::ReplayGainAlbumPeak),
];

pub fn read_song(path: &Path, covers: &Path) -> Result<Song> {
    read_song_in(path, covers, &Surroundings::of(path))
}

/// Malformed files can hit bugs in format libraries. Report them like any other unreadable file.
pub(crate) fn read_song_safely(path: &Path, covers: &Path) -> Result<Song> {
    read_song_in_safely(path, covers, &Surroundings::of(path))
}

pub(super) fn read_song_in_safely(
    path: &Path,
    covers: &Path,
    surroundings: &Surroundings,
) -> Result<Song> {
    std::panic::catch_unwind(|| read_song_in(path, covers, surroundings))
        .unwrap_or_else(|_| bail!("Could not read this file"))
}

fn read_song_in(path: &Path, covers: &Path, surroundings: &Surroundings) -> Result<Song> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let is_dsd = decoder::is_dsd(path);
    let dsd = is_dsd.then(|| dsd::probe_dsd(path)).transpose()?;
    let sound = decoder::probe_audio_info(path).ok();
    let tagged = match &dsd {
        Some(info) => dsd::read_dsd_id3_bytes(path, info).and_then(|bytes| id3_file(&bytes)),
        None => match metadata::open(path) {
            Ok(tagged) => Some(tagged),
            // Not every format has tags that can be read, and damaged tags do not stop the music.
            Err(_) if sound.is_some() => {
                decoder::stray_tags(path).and_then(|bytes| id3_file(&bytes))
            }
            Err(error) => return Err(error).context("Could not read this file"),
        },
    };
    // A tag that was found by itself says nothing about the sound.
    let properties = tagged
        .as_ref()
        .filter(|_| !is_dsd)
        .map(|file| file.properties())
        .filter(|properties| {
            sound.is_none() || properties.sample_rate().is_some_and(|rate| rate > 0)
        });
    let tag = tagged.as_ref().and_then(preferred_tag);

    let text = |key: ItemKey| tag.and_then(|tag| joined(tag, key));
    let title = tag
        .and_then(|tag| tag.title())
        .map(|title| title.into_owned())
        .filter(|title| !title.trim().is_empty())
        .or_else(|| dsd.as_ref()?.dff_title.clone())
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    let artist = text(ItemKey::TrackArtist)
        .or_else(|| dsd.as_ref()?.dff_artist.clone())
        .unwrap_or_else(|| "Unknown Artist".into());
    let album = tag
        .and_then(|tag| tag.album())
        .map(|album| album.into_owned())
        .filter(|album| !album.trim().is_empty())
        .unwrap_or_else(|| "Unknown Album".into());
    let first = |key: ItemKey| {
        tag.and_then(|tag| tag.get_string(key))
            .unwrap_or_default()
            .to_owned()
    };
    let (file_size, modified_ns, sidecar_modified_ns) = surroundings.fingerprint(path);

    Ok(Song {
        path: path.to_path_buf(),
        title,
        album,
        album_artist: text(ItemKey::AlbumArtist).unwrap_or_else(|| artist.clone()),
        artist,
        genre: text(ItemKey::Genre).unwrap_or_default(),
        year: tag.and_then(year),
        // MP3 writes a total without a number as "0/3".
        track: tag.and_then(|tag| tag.track()).filter(|&number| number > 0),
        disc: tag.and_then(|tag| tag.disk()).filter(|&number| number > 0),
        duration: properties
            .map(|properties| properties.duration().as_secs_f64())
            .filter(|seconds| *seconds > 0.)
            .or_else(|| sound.as_ref()?.duration_secs)
            .unwrap_or(0.),
        cover: tag
            .and_then(|tag| tag_cover(tag, covers))
            .or_else(|| folder_cover(path, covers, surroundings)),
        details: TrackDetails {
            file_size,
            modified_ns,
            sidecar_modified_ns,
            folder_art_stamp: surroundings.art_stamp(path),
            bitrate: properties
                .and_then(|properties| properties.audio_bitrate())
                .or_else(|| sound.as_ref()?.bitrate_kbps),
            sample_rate: properties
                .and_then(|properties| properties.sample_rate())
                .or_else(|| Some(sound.as_ref()?.sample_rate)),
            channels: properties
                .and_then(|properties| properties.channels())
                .or_else(|| Some(sound.as_ref()?.channels as u8)),
            bit_depth: properties
                .and_then(|properties| properties.bit_depth())
                .or_else(|| sound.as_ref()?.bit_depth),
            format: sound
                .as_ref()
                .map(|sound| sound.codec.clone())
                .filter(|codec| !codec.is_empty())
                .unwrap_or_else(|| extension.to_uppercase()),
            lyrics: surroundings
                .has_lyrics(path)
                .then(|| crate::lyrics::file::read_beside(path))
                .flatten()
                .or_else(|| tag.and_then(embedded_lyrics))
                .unwrap_or_default(),
            has_lyrics: false,
            tags: KEPT_TAGS
                .iter()
                .filter_map(|(name, key)| Some(((*name).into(), tag?.get_string(*key)?.into())))
                .collect(),
            composer: text(ItemKey::Composer).unwrap_or_default(),
            label: first(ItemKey::Publisher),
            catalog_number: first(ItemKey::CatalogNumber),
            is_dsd,
            dsd_rate: dsd.as_ref().map(|info| info.dsd_rate),
            cue_audio_path: None,
            cue_start_secs: None,
            cue_end_secs: None,
            album_artist: if text(ItemKey::AlbumArtist).is_some() {
                AlbumArtist::Tagged
            } else {
                AlbumArtist::Guessed
            },
        },
        ..Song::default()
    })
}

/// The tag inside a file no library reads tags from, taken as if it were in an MP3.
fn id3_file(bytes: &[u8]) -> Option<TaggedFile> {
    let options = ParseOptions::new().read_properties(false);
    MpegFile::read_from(&mut Cursor::new(bytes), options)
        .map_err(|error| log::info!("Skipped a tag: {error}"))
        .ok()
        .map(TaggedFile::from)
}

fn preferred_tag(file: &TaggedFile) -> Option<&Tag> {
    (file.file_type() == FileType::Wav)
        .then(|| file.tag(TagType::Id3v2))
        .flatten()
        .or_else(|| file.primary_tag())
        .or_else(|| file.first_tag())
}

/// All values of a tag, without repetitions.
fn joined(tag: &Tag, key: ItemKey) -> Option<String> {
    let mut values: Vec<&str> = Vec::new();
    for value in tag.get_items(key).filter_map(|item| item.value().text()) {
        let value = value.trim();
        if !value.is_empty() && !values.iter().any(|known| known.eq_ignore_ascii_case(value)) {
            values.push(value);
        }
    }
    (!values.is_empty()).then(|| values.join("; "))
}

fn year(tag: &Tag) -> Option<u32> {
    [ItemKey::RecordingDate, ItemKey::Year]
        .into_iter()
        .filter_map(|key| tag.get_string(key))
        .find(|date| !date.trim().is_empty())
        .and_then(|date| date.trim().get(..4)?.parse().ok())
}

fn tag_cover(tag: &Tag, covers: &Path) -> Option<PathBuf> {
    let pictures = tag.pictures();
    let picture = pictures
        .iter()
        .find(|picture| picture.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first())?;
    cache_cover(picture.data(), covers).ok()
}

fn folder_cover(path: &Path, covers: &Path, surroundings: &Surroundings) -> Option<PathBuf> {
    let bytes = picture::read_file(&surroundings.art(path)?).ok()?;
    cache_cover(&bytes, covers).ok()
}

/// The cover of an audio file that a CUE sheet refers to.
pub(super) fn cover_of(path: &Path, covers: &Path, surroundings: &Surroundings) -> Option<PathBuf> {
    metadata::open(path)
        .ok()
        .as_ref()
        .and_then(preferred_tag)
        .and_then(|tag| tag_cover(tag, covers))
        .or_else(|| folder_cover(path, covers, surroundings))
}

fn embedded_lyrics(tag: &Tag) -> Option<String> {
    synced_lyrics(tag).or_else(|| {
        tag.get_string(ItemKey::Lyrics)
            .or_else(|| tag.get_string(ItemKey::UnsyncLyrics))
            .map(str::to_owned)
    })
}

fn synced_lyrics(tag: &Tag) -> Option<String> {
    use lofty::id3::v2::{Frame, FrameId, Id3v2Tag, SynchronizedTextFrame, TimestampFormat};
    if tag.tag_type() != TagType::Id3v2 {
        return None;
    }
    let original: Id3v2Tag = tag.clone().into();
    let Frame::Binary(frame) = original.get(&FrameId::Valid("SYLT".into()))? else {
        return None;
    };
    let lyrics = SynchronizedTextFrame::parse(&frame.data, frame.flags()).ok()?;
    if lyrics.timestamp_format != TimestampFormat::MS || lyrics.content.is_empty() {
        return None;
    }
    Some(
        lyrics
            .content
            .iter()
            .map(|(ms, text)| {
                format!(
                    "[{:02}:{:02}.{:03}]{}",
                    ms / 60000,
                    (ms / 1000) % 60,
                    ms % 1000,
                    text
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}
