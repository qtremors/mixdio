// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Disk operations run on the library worker, never on the UI thread.

pub(super) mod editing;
mod playlists;

use super::{LibraryCommand as Command, LibraryEvent as Event};
use crate::{backup, library::Library, playback::holding::Holder, settings::AppPaths};
use anyhow::Result;

/// How an operation went, and what it touched.
pub(super) struct Outcome {
    pub event: Event,
    pub mutates_library: bool,
    pub modified_music_files: bool,
}

impl Outcome {
    /// The library stays as it was.
    fn answer(event: Event) -> Self {
        Self {
            event,
            mutates_library: false,
            modified_music_files: false,
        }
    }

    fn changed(event: Event) -> Self {
        Self {
            mutates_library: true,
            ..Self::answer(event)
        }
    }

    /// Files in the music folders changed too.
    fn with_files(self) -> Self {
        Self {
            modified_music_files: true,
            ..self
        }
    }
}

/// Whether a command is one of these operations.
pub(super) fn handles(command: &Command) -> bool {
    matches!(
        command,
        Command::Backup(_)
            | Command::ReadBackup(_)
            | Command::RestoreBackup(_)
            | Command::ReadLyrics(_)
            | Command::SaveLyrics(_)
            | Command::ReadMetadata(_)
            | Command::SaveMetadata(..)
            | Command::LoadPicture(..)
            | Command::SetArtwork(..)
            | Command::ImportPlaylist(_)
            | Command::ExportPlaylist(..)
    )
}

pub(super) fn execute(
    command: &Command,
    library: &mut Library,
    paths: &AppPaths,
    holder: &Holder,
) -> Result<Outcome> {
    match command {
        Command::Backup(path) => {
            backup::write(library, path)?;
            Ok(Outcome::answer(Event::OperationFinished {
                message: "Curation backup saved.".into(),
                warnings: Vec::new(),
            }))
        }
        Command::ReadBackup(path) => {
            let backup = backup::read(path)?;
            Ok(Outcome::answer(Event::BackupLoaded(Box::new(backup))))
        }
        Command::RestoreBackup(restore) => Ok(Outcome::changed(Event::BackupRestored {
            warnings: backup::restore(library, paths, restore)?,
            preferences: restore
                .preferences
                .then(|| Box::new(restore.restored_preferences())),
        })),
        Command::ReadLyrics(id) => editing::read_lyrics(*id, library),
        Command::SaveLyrics(document) => editing::save_lyrics(document, library, paths),
        Command::ReadMetadata(id) => editing::read_tags(*id, library, paths),
        Command::SaveMetadata(document) => editing::save_tags(document, library, paths, holder),
        Command::LoadPicture(id, path) => editing::load_picture(*id, path, paths),
        Command::SetArtwork(key, path) => {
            editing::set_artwork(key, path.as_deref(), library, paths)
        }
        Command::ImportPlaylist(path) => playlists::import(path, library, paths),
        Command::ExportPlaylist(id, path, relative) => {
            playlists::export(*id, path, *relative, library)
        }
        _ => unreachable!("not an operation"),
    }
}
