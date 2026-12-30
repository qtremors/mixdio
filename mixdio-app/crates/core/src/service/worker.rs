// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The library's thread: it owns the database and carries out one command at a time.
//!
//! Scans take long, so they look for new commands as they go. Quick ones are carried out in
//! between, and the others wait until the scan is over.

use super::{Events, LibraryCommand as Command, LibraryEvent as Event, operations, watch::Watch};
use crate::{
    library::{Library, safety},
    model::{Snapshot, Song, now},
    playback::holding::Holder,
    scanner,
    settings::AppPaths,
    snapshot::{self, Change},
};
use anyhow::{Context as _, Result};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
};

pub(super) struct Context {
    pub paths: AppPaths,
    pub holder: Holder,
    pub inbox: Receiver<Command>,
    pub own_commands: Sender<Command>,
    pub events: Events,
    pub cancel: Arc<AtomicBool>,
}

struct Waiting {
    command: Command,
    cancel_was_set: bool,
}

pub(super) struct Worker {
    pub library: Library,
    pub paths: AppPaths,
    pub holder: Holder,
    pub cancel: Arc<AtomicBool>,
    pub watch: Watch,
    pub current: Arc<Snapshot>,
    events: Events,
    inbox: Receiver<Command>,
    /// Commands that arrived during a scan and have to wait for its end.
    waiting: VecDeque<Waiting>,
}

pub(super) fn run(context: Context) {
    let events = context.events.clone();
    let stopped = match open(&context) {
        Ok(Some((library, current))) => Worker::new(context, library, current).serve(),
        Ok(None) => Ok(()),
        Err(error) => Err(error),
    };
    if let Err(error) = stopped {
        let _ = events.send(Event::Error(format!("Library error: {error:#}")));
    }
}

/// Open the library. When that fails, wait for a decision about it. Nothing is returned when the
/// app closes instead.
fn open(context: &Context) -> Result<Option<(Library, Arc<Snapshot>)>> {
    let database = &context.paths.database;
    loop {
        let opened = Library::open(database).and_then(|library| {
            let current = snapshot::load(&library)?;
            Ok((library, Arc::new(current)))
        });
        let mut error = match opened {
            Ok((library, current)) => {
                context.events.send(Event::Snapshot(Arc::clone(&current)))?;
                safety::copy_daily(database);
                return Ok(Some((library, current)));
            }
            Err(error) => error,
        };
        loop {
            context.events.send(Event::Unavailable {
                reason: format!("{error:#}"),
                copied_at: safety::copied_at(database),
            })?;
            let recovery = loop {
                match context.inbox.recv() {
                    Ok(Command::Recover(recovery)) => break recovery,
                    Ok(Command::Shutdown { .. }) | Err(_) => return Ok(None),
                    Ok(_) => {}
                }
            };
            match safety::recover(database, recovery) {
                Ok(()) => break,
                Err(failed) => error = failed,
            }
        }
    }
}

/// Whether a command is quick and leaves alone what a scan is working on.
fn can_interrupt(command: &Command) -> bool {
    matches!(
        command,
        Command::Refresh
            | Command::FoldersChanged
            | Command::Session(_)
            | Command::Position(_)
            | Command::Listened(_)
            | Command::Played(_)
            | Command::Favorite(_)
            | Command::SetFavorites(..)
            | Command::Preferences(_)
            | Command::CreatePlaylist(_)
            | Command::CreatePlaylistWith { .. }
            | Command::InsertEntry { .. }
            | Command::RenamePlaylist(..)
            | Command::DeletePlaylist(_)
            | Command::AddToPlaylist(..)
            | Command::AddManyToPlaylist(..)
            | Command::RemoveEntry(_)
            | Command::MoveEntry(..)
            | Command::ListeningReport(_)
            | Command::ClearListening
            | Command::CheckUp
            | Command::FindFolders
            | Command::ReadLyrics(_)
            | Command::ReadSong(_)
            | Command::ReadMetadata(_)
            | Command::LoadPicture(..)
            | Command::SetArtwork(..)
            | Command::ExportPlaylist(..)
            | Command::Backup(_)
            | Command::ReadBackup(_)
    )
}

impl Worker {
    fn new(context: Context, library: Library, current: Arc<Snapshot>) -> Self {
        Self {
            library,
            paths: context.paths,
            holder: context.holder,
            cancel: context.cancel,
            watch: Watch::new(context.own_commands, context.events.clone()),
            current,
            events: context.events,
            inbox: context.inbox,
            waiting: VecDeque::new(),
        }
    }

    /// Check whether a `Shutdown` command is already queued, without reordering pending commands.
    pub fn shutdown_pending(&mut self) -> bool {
        let cancel_was_set = self.cancel.load(Ordering::Relaxed);
        while let Ok(command) = self.inbox.try_recv() {
            self.waiting.push_back(Waiting {
                command,
                cancel_was_set,
            });
        }
        self.waiting
            .iter()
            .any(|item| matches!(item.command, Command::Shutdown { .. }))
    }

    fn serve(&mut self) -> Result<()> {
        loop {
            self.watch.update(&self.library);
            let next = match self.waiting.pop_front() {
                Some(item) => Ok(item),
                None => match self.watch.patience() {
                    Some(patience) => self.inbox.recv_timeout(patience).map(|command| Waiting {
                        command,
                        cancel_was_set: true,
                    }),
                    None => self
                        .inbox
                        .recv()
                        .map(|command| Waiting {
                            command,
                            cancel_was_set: true,
                        })
                        .map_err(RecvTimeoutError::from),
                },
            };
            let item = match next {
                Ok(item) => item,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) if self.watch.take_due_scan() => {
                    if !self.shutdown_pending() {
                        self.cancel.store(false, Ordering::Relaxed);
                        self.scan(false)?;
                    }
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => continue,
            };
            if let Command::Shutdown {
                session,
                preferences,
                ack,
            } = item.command
            {
                let saved = self
                    .library
                    .save_shutdown_state(&session, &preferences)
                    .map_err(|error| format!("{error:#}"));
                let _ = ack.send(saved);
                return Ok(());
            }
            let cancelled_while_queued =
                !item.cancel_was_set && self.cancel.load(Ordering::Relaxed);
            self.handle(item.command, cancelled_while_queued)?;
        }
    }

    /// Carry out what cannot wait for a scan to end.
    pub fn serve_meanwhile(&mut self) {
        let mut kept = VecDeque::with_capacity(self.waiting.len());
        while let Some(item) = self.waiting.pop_front() {
            if can_interrupt(&item.command) {
                let _ = self.handle(item.command, false);
            } else {
                kept.push_back(item);
            }
        }
        self.waiting = kept;
        while let Ok(command) = self.inbox.try_recv() {
            if can_interrupt(&command) {
                // Without anyone listening, the scan is cancelled as well.
                let _ = self.handle(command, false);
            } else {
                self.waiting.push_back(Waiting {
                    command,
                    cancel_was_set: self.cancel.load(Ordering::Relaxed),
                });
            }
        }
    }

    pub fn tell(&self, event: Event) -> Result<()> {
        Ok(self.events.send(event)?)
    }

    fn fail(&self, error: &anyhow::Error) -> Result<()> {
        self.tell(Event::Error(format!("{error:#}")))
    }

    /// Show the library as it is now, after `change`.
    pub fn show(&mut self, change: &Change) -> Result<()> {
        match snapshot::refresh(&self.library, &self.current, change) {
            Ok(snapshot) => {
                self.current = Arc::new(snapshot);
                self.tell(Event::Snapshot(Arc::clone(&self.current)))
            }
            Err(error) => self.fail(&error.context("Could not refresh the library")),
        }
    }

    fn handle(&mut self, command: Command, cancelled_while_queued: bool) -> Result<()> {
        match command {
            Command::Shutdown { .. } => unreachable!("handled where the worker ends"),
            Command::FoldersChanged | Command::Recover(_) => {}
            Command::Session(session) => {
                let saved = self.library.save_session(&session);
                self.report_unsaved(saved)?;
            }
            Command::Position(position) => {
                let saved = self.library.save_position(position);
                self.report_unsaved(saved)?;
            }
            Command::Listened(listen) => {
                let saved = self.library.add_listen(&listen);
                self.report_unsaved(saved)?;
            }
            // Reports read the library without changing it, so no snapshot follows.
            Command::ListeningReport(period) => {
                match self.library.listening_report(period, now()) {
                    Ok(report) => self.tell(Event::ListeningReport(Box::new(report)))?,
                    Err(error) => self.fail(&error)?,
                }
            }
            Command::CheckUp => {
                self.tell(Event::CheckUp(crate::checkup::summary(&self.current.songs)))?;
            }
            Command::FindFolders => {
                let roots = self.current.roots.iter();
                let missing = roots.filter(|root| !root.is_dir()).cloned().collect();
                self.tell(Event::MissingFolders(missing))?;
            }
            Command::ReadSong(id) => match self.library.get_song(id) {
                Ok(Some(song)) => self.tell(Event::SongRead(Box::new(song)))?,
                // The next snapshot shows that it is gone.
                Ok(None) => {}
                Err(error) => self.fail(&error)?,
            },
            Command::Scan => {
                if !self.shutdown_pending() {
                    self.scan(true)?;
                }
            }
            Command::AddFolderAndScan(folder) => {
                let added = self.library.add_root(&folder);
                self.scan_after(added)?;
            }
            Command::RelocateAndScan(old, new) => {
                let relocated = self.replace_root(old, new);
                self.scan_after(relocated)?;
            }
            Command::ScanReplayGain {
                song_ids,
                album_mode,
            } => {
                if self.shutdown_pending() {
                    return Ok(());
                }
                if cancelled_while_queued {
                    self.tell(
                        super::work::Tally::new(super::work::Task::Loudness, 0).finish(true),
                    )?;
                    return Ok(());
                }
                self.scan_replay_gain(&song_ids, album_mode)?;
            }
            Command::ApplyBatchMetadata(songs, patch) => {
                if self.shutdown_pending() {
                    return Ok(());
                }
                if cancelled_while_queued {
                    self.tell(super::work::Tally::new(super::work::Task::Tags, 0).finish(true))?;
                    return Ok(());
                }
                self.save_tags_together(&songs, patch)?;
            }
            Command::Discard(songs) => {
                if self.shutdown_pending() {
                    return Ok(());
                }
                if cancelled_while_queued {
                    self.tell(
                        super::work::Tally::new(super::work::Task::Discarding, 0).finish(true),
                    )?;
                    return Ok(());
                }
                self.discard(&songs)?;
            }
            command if operations::handles(&command) => self.operate(&command)?,
            command => {
                let change = change_of(&command);
                self.watch.forget_settings(&change);
                if let Err(error) = self.apply(command) {
                    self.fail(&error)?;
                }
                self.show(&change)?;
            }
        }
        Ok(())
    }

    fn report_unsaved(&self, saved: Result<()>) -> Result<()> {
        match saved {
            Ok(()) => Ok(()),
            Err(error) => self.fail(&error.context("Cannot save playback state")),
        }
    }

    fn replace_root(&mut self, old: std::path::PathBuf, new: std::path::PathBuf) -> Result<()> {
        self.library.replace_root(&old, &new)?;
        let new = dunce::canonicalize(&new).unwrap_or(new);
        self.tell(Event::Relocated(vec![(old, new)]))
    }

    fn scan_after(&mut self, folders_changed: Result<()>) -> Result<()> {
        if let Err(error) = folders_changed {
            return self.tell(Event::ScanFailed(format!("{error:#}")));
        }
        self.watch.forget_settings(&Change::Everything);
        self.show(&Change::Everything)?;
        if self.shutdown_pending() {
            return Ok(());
        }
        self.scan(true)
    }

    /// Operations on files report how they went in their own way.
    fn operate(&mut self, command: &Command) -> Result<()> {
        match operations::execute(command, &mut self.library, &self.paths, &self.holder) {
            Ok(outcome) => {
                if outcome.modified_music_files {
                    self.watch.ignore_own_changes();
                }
                self.tell(outcome.event)?;
                if outcome.mutates_library {
                    self.watch.forget_settings(&Change::Everything);
                    self.show(&Change::Everything)?;
                }
                Ok(())
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.tell(match command {
                    Command::ReadLyrics(id) => Event::LyricsError(*id, message),
                    Command::SaveLyrics(document) => Event::LyricsError(document.song_id, message),
                    Command::ReadMetadata(id) => Event::MetadataError(*id, message),
                    Command::SaveMetadata(document) => {
                        Event::MetadataError(document.song_id, message)
                    }
                    _ => Event::Error(message),
                })
            }
        }
    }

    /// Changes that only concern the database.
    fn apply(&mut self, command: Command) -> Result<()> {
        let library = &mut self.library;
        match command {
            Command::Refresh => Ok(()),
            Command::AddFolder(folder) => library.add_root(&folder),
            Command::RemoveFolder(folder) => library.remove_root(&folder),
            Command::ReplaceFolder(old, new) => self.replace_root(old, new),
            Command::Reset(with_folders) => library
                .reset(with_folders)
                .and_then(|()| safety::forget_copy(&self.paths.database)),
            Command::CleanArtwork => self.clean_artwork(),
            Command::Preferences(preferences) => library.save_preferences(&preferences),
            Command::Favorite(song) => library.favorite(song),
            Command::SetFavorites(songs, value) => library.set_favorites(&songs, value),
            Command::Played(song) => library.played(song),
            Command::ClearListening => library
                .clear_listening()
                .and_then(|()| safety::forget_copy(&self.paths.database)),
            Command::CreatePlaylist(name) => library.create_playlist(&name).map(drop),
            Command::CreatePlaylistWith { name, songs, cover } => library
                .create_playlist_with(&name, &songs, cover.as_deref())
                .map(drop),
            Command::RenamePlaylist(playlist, name) => library.rename_playlist(playlist, &name),
            Command::DeletePlaylist(playlist) => library.delete_playlist(playlist),
            Command::AddToPlaylist(playlist, song) => library.add_to_playlist(playlist, song),
            Command::AddManyToPlaylist(playlist, songs) => {
                library.add_many_to_playlist(playlist, &songs)
            }
            Command::InsertEntry {
                playlist,
                song,
                index,
            } => library.insert_entry(playlist, song, index),
            Command::RemoveEntry(entry) => library.remove_entry(entry),
            Command::MoveEntry(playlist, entry, by) => library.move_entry(playlist, entry, by),
            command => unreachable!("{command:?} is handled elsewhere"),
        }
    }

    fn clean_artwork(&mut self) -> Result<()> {
        let snapshot = self.library.full_snapshot()?;
        let mut songs = snapshot.songs;
        songs.extend(snapshot.artwork.into_values().map(|cover| {
            Arc::new(Song {
                cover: Some(cover),
                ..Song::default()
            })
        }));
        scanner::cleanup_covers(&self.paths.covers, &songs)
            .context("Could not clean up artwork")?;
        Ok(())
    }
}

fn change_of(command: &Command) -> Change {
    match command {
        Command::Played(id) | Command::Favorite(id) => Change::Songs(vec![*id]),
        Command::SetFavorites(ids, _) => Change::Songs(ids.clone()),
        Command::Preferences(_) => Change::Preferences,
        Command::CreatePlaylist(_)
        | Command::CreatePlaylistWith { .. }
        | Command::InsertEntry { .. }
        | Command::RenamePlaylist(..)
        | Command::DeletePlaylist(_)
        | Command::AddToPlaylist(..)
        | Command::AddManyToPlaylist(..)
        | Command::RemoveEntry(_)
        | Command::MoveEntry(..) => Change::Curation,
        _ => Change::Everything,
    }
}
