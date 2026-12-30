// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

mod discarding;
mod operations;
mod replaygain;
mod scan;
mod tagging;
mod watch;
mod work;
mod worker;

pub use work::{FileProgress, Task};

use crate::{
    model::Snapshot,
    playback::holding::Holder,
    queue::QueueState,
    scanner::ScanProgress,
    settings::{AppPaths, Preferences},
    signal::{self, Signal},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{self, Receiver, Sender},
    },
};

#[derive(Debug)]
pub enum LibraryCommand {
    Refresh,
    /// Answers `Unavailable`.
    Recover(crate::library::safety::Recovery),
    /// Something changed in a watched folder. The watcher sends this itself.
    #[doc(hidden)]
    FoldersChanged,
    Shutdown {
        session: QueueState,
        preferences: Preferences,
        ack: Sender<Result<(), String>>,
    },
    Backup(PathBuf),
    ReadBackup(PathBuf),
    RestoreBackup(Box<crate::backup::Restore>),
    ReadMetadata(i64),
    /// Everything about one track, including what lists leave out. Answered by `SongRead`.
    ReadSong(i64),
    ReadLyrics(i64),
    SaveLyrics(crate::lyrics::file::Document),
    SaveMetadata(Box<crate::metadata::MetadataDocument>),
    ApplyBatchMetadata(Vec<i64>, crate::metadata::BatchMetadataPatch),
    ScanReplayGain {
        song_ids: Vec<i64>,
        album_mode: bool,
    },
    /// Move the files of these tracks to the trash.
    Discard(Vec<i64>),
    LoadPicture(i64, PathBuf),
    SetArtwork(String, Option<PathBuf>),
    ImportPlaylist(PathBuf),
    ExportPlaylist(i64, PathBuf, bool),
    Session(QueueState),
    /// Remember the playback position without rewriting the queue.
    Position(f64),
    ReplaceFolder(PathBuf, PathBuf),
    Reset(bool),
    CleanArtwork,
    AddFolder(PathBuf),
    AddFolderAndScan(PathBuf),
    RelocateAndScan(PathBuf, PathBuf),
    RemoveFolder(PathBuf),
    Scan,
    Favorite(i64),
    SetFavorites(Vec<i64>, bool),
    AddManyToPlaylist(i64, Vec<i64>),
    Played(i64),
    /// Remember a finished listen.
    Listened(crate::listening::Listen),
    ListeningReport(crate::listening::Period),
    ClearListening,
    CheckUp,
    /// Look which music folders are there. Answers `MissingFolders`.
    FindFolders,
    Preferences(Preferences),
    CreatePlaylist(String),
    CreatePlaylistWith {
        name: String,
        songs: Vec<i64>,
        cover: Option<PathBuf>,
    },
    /// Put a track back at an index within a playlist.
    InsertEntry {
        playlist: i64,
        song: i64,
        index: usize,
    },
    RenamePlaylist(i64, String),
    DeletePlaylist(i64),
    AddToPlaylist(i64, i64),
    RemoveEntry(i64),
    MoveEntry(i64, i64, isize),
}

pub enum LibraryEvent {
    Snapshot(Arc<Snapshot>),
    /// The library cannot be opened. Nothing else works until `Recover` succeeds.
    Unavailable {
        reason: String,
        /// When the last safety copy was made.
        copied_at: Option<i64>,
    },
    /// Files or folders are somewhere else now. The library follows, and so should preferences.
    Relocated(Vec<(PathBuf, PathBuf)>),
    BackupLoaded(Box<crate::backup::Backup>),
    BackupRestored {
        preferences: Option<Box<Preferences>>,
        warnings: Vec<String>,
    },
    ScanStarted,
    ScanProgress(ScanProgress),
    ScanFinished {
        message: String,
        warnings: Vec<String>,
    },
    /// A folder could not be added or moved, or its music could not be scanned.
    ScanFailed(String),
    /// Work on many music files is under way. `OperationFinished` follows.
    FileProgress(FileProgress),
    ListeningReport(Box<crate::listening::Report>),
    CheckUp(Vec<crate::checkup::Finding>),
    /// Music folders that cannot be found, such as those on a drive that is not connected.
    MissingFolders(Vec<PathBuf>),
    SongRead(Box<crate::model::Song>),
    LyricsLoaded(crate::lyrics::file::Document),
    LyricsSaved(crate::lyrics::file::Document),
    LyricsError(i64, String),
    MetadataLoaded(Box<crate::metadata::MetadataDocument>),
    MetadataSaved(Box<crate::metadata::MetadataDocument>),
    MetadataError(i64, String),
    PictureLoaded(i64, crate::metadata::Artwork),
    OperationFinished {
        message: String,
        warnings: Vec<String>,
    },
    Error(String),
    Warning(String),
}

pub struct LibraryHandle {
    pub commands: Sender<LibraryCommand>,
    pub events: Receiver<LibraryEvent>,
    pub cancel: Arc<AtomicBool>,
}

/// Start the library's own thread. It raises `signal` whenever it has something to tell, and asks
/// `holder` for files that it replaces.
pub fn spawn(paths: AppPaths, signal: &Signal, holder: Holder) -> LibraryHandle {
    let (commands, inbox) = mpsc::channel();
    let (events, receiver) = signal.channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let context = worker::Context {
        paths,
        holder,
        inbox,
        own_commands: commands.clone(),
        events,
        cancel: Arc::clone(&cancel),
    };
    std::thread::Builder::new()
        .name("mixdio-library".into())
        .spawn(move || worker::run(context))
        .expect("Could not start library worker");
    LibraryHandle {
        commands,
        events: receiver,
        cancel,
    }
}

type Events = signal::Sender<LibraryEvent>;
