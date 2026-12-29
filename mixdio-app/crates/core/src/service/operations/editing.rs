// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Tags, lyrics, and artwork, as the editors read and save them.

use super::{Event, Outcome};
use crate::{
    file_io::explained,
    library::Library,
    lyrics::file as lyrics,
    metadata::{self, MetadataDocument},
    model::Song,
    scanner,
    settings::AppPaths,
};
use anyhow::{Context, Result, ensure};
use std::{path::Path, sync::mpsc::Receiver, time::Duration};

fn song(library: &Library, id: i64) -> Result<Song> {
    library
        .get_song(id)?
        .context("Track is no longer in the library")
}

/// Wait until the player has let go of a file.
pub(in crate::service) fn released(release: Option<&Receiver<()>>) -> Result<()> {
    match release {
        Some(release) => release
            .recv_timeout(Duration::from_secs(3))
            .context("Playback could not release the file. Try saving again."),
        None => Ok(()),
    }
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
        lyrics::EXTENSIONS
            .iter()
            .any(|extension| song.path.with_extension(extension) == document.path),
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
    let document = explained(&song.path, metadata::read(id, &song.path, &paths.covers))?;
    Ok(Outcome::answer(Event::MetadataLoaded(Box::new(document))))
}

pub(super) fn save_tags(
    document: &MetadataDocument,
    release: Option<&Receiver<()>>,
    library: &mut Library,
    paths: &AppPaths,
) -> Result<Outcome> {
    let path = &document.path;
    ensure!(
        library
            .get_song(document.song_id)?
            .is_some_and(|song| song.path == *path),
        "Track changed location or left the library. Reopen the editor."
    );
    released(release)?;
    explained(path, metadata::save(document))?;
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
        .map(|path| metadata::cache_artwork_file(path, &paths.covers))
        .transpose()?;
    library.set_artwork(key, cover.as_deref())?;
    Ok(Outcome::changed(Event::OperationFinished {
        message: "Artwork updated.".into(),
        warnings: Vec::new(),
    }))
}
