// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Tags, lyrics, and artwork, as the editors read and save them.

use super::{Event, Outcome};
use crate::{
    collage::Collage,
    drawing::Drawing,
    file_io::explained,
    library::Library,
    lyrics::file as lyrics,
    metadata::{self, MetadataDocument},
    model::Song,
    playback::holding::Holder,
    scanner,
    settings::AppPaths,
};
use anyhow::{Context, Result, ensure};
use std::path::Path;

fn song(library: &Library, id: i64) -> Result<Song> {
    library
        .get_song(id)?
        .context("Track is no longer in the library")
}

pub(super) fn read_lyrics(id: i64, library: &Library) -> Result<Outcome> {
    let song = song(library, id)?;
    Ok(Outcome::answer(Event::LyricsLoaded(lyrics::read(&song)?)))
}

pub(super) fn save_lyrics(
    document: &lyrics::Document,
    library: &mut Library,
    paths: &AppPaths,
) -> Result<Outcome> {
    let song = song(library, document.song_id)?;
    ensure!(
        !song.is_cue_track() && crate::cue::split_virtual_track_path(&song.path).is_none(),
        "Tracks of a CUE sheet share one file, so separate lyric files are not supported for them"
    );
    ensure!(
        lyrics::EXTENSIONS.iter().any(|extension| {
            crate::settings::paths_equal(&song.path.with_extension(extension), &document.path)
        }),
        "Track changed location; reopen the lyric editor."
    );
    lyrics::save(document)?;
    let read = scanner::read_song(&song.path, &paths.covers);
    let song = explained(&song.path, read)?;
    library.store(std::slice::from_ref(&song))?;
    let document = lyrics::read(&Song {
        id: document.song_id,
        ..song
    })?;
    Ok(Outcome::changed(Event::LyricsSaved(document)).with_files())
}

pub(super) fn read_tags(id: i64, library: &Library, paths: &AppPaths) -> Result<Outcome> {
    let song = song(library, id)?;
    ensure!(
        !song.is_cue_track() && crate::cue::split_virtual_track_path(&song.path).is_none(),
        "Tracks of a CUE sheet are edited in the sheet"
    );
    let document = explained(&song.path, metadata::read(id, &song.path, &paths.covers))?;
    Ok(Outcome::answer(Event::MetadataLoaded(Box::new(document))))
}

pub(super) fn save_tags(
    document: &MetadataDocument,
    library: &mut Library,
    paths: &AppPaths,
    holder: &Holder,
) -> Result<Outcome> {
    let path = &document.path;
    let song = song(library, document.song_id)?;
    ensure!(
        !song.is_cue_track() && crate::cue::split_virtual_track_path(&song.path).is_none(),
        "Tracks of a CUE sheet are edited in the sheet"
    );
    ensure!(
        crate::settings::paths_equal(&song.path, path),
        "Track changed location or left the library. Reopen the editor."
    );
    explained(path, metadata::save(document, holder))?;
    let song = scanner::read_song(path, &paths.covers)?;
    library.store(&[song])?;
    let document = metadata::read(document.song_id, path, &paths.covers)?;
    Ok(Outcome::changed(Event::MetadataSaved(Box::new(document))).with_files())
}

pub(super) fn load_picture(id: i64, path: &Path, paths: &AppPaths) -> Result<Outcome> {
    let picture = metadata::load_artwork(path, &paths.covers)?;
    Ok(Outcome::answer(Event::PictureLoaded(id, picture)))
}

/// Give a collection a cover of its own, or take it away.
pub(super) fn set_artwork(
    key: &str,
    path: Option<&Path>,
    library: &mut Library,
    paths: &AppPaths,
) -> Result<Outcome> {
    let cover = path
        .map(|path| {
            if Drawing::from_path(path).is_some() || Collage::from_path(path).is_some() {
                Ok(path.to_owned())
            } else {
                metadata::cache_artwork_file(path, &paths.covers)
            }
        })
        .transpose()?;
    library.set_artwork(key, cover.as_deref())?;
    Ok(Outcome::changed(Event::OperationFinished {
        message: "Cover updated.".into(),
        warnings: Vec::new(),
    }))
}
