// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

use mixdio_core::{
    service::{self, LibraryCommand, LibraryEvent},
    settings::AppPaths,
};
use std::{sync::atomic::Ordering, time::Duration};

fn snapshot(handle: &service::LibraryHandle) -> std::sync::Arc<mixdio_core::model::Snapshot> {
    loop {
        match handle
            .events
            .recv_timeout(Duration::from_secs(15))
            .expect("worker must respond")
        {
            LibraryEvent::Snapshot(snapshot) => return snapshot,
            LibraryEvent::Error(error)
            | LibraryEvent::MetadataError(_, error)
            | LibraryEvent::LyricsError(_, error) => panic!("{error}"),
            _ => {}
        }
    }
}

#[test]
fn library_worker_runs_folder_scan_and_reports_real_results() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.flac"),
        root.join("song.flac"),
    )
    .unwrap();
    let handle = service::spawn(
        AppPaths::at(temp.path().join("data")).unwrap(),
        &Default::default(),
        Default::default(),
    );
    assert!(snapshot(&handle).songs.is_empty());
    handle
        .commands
        .send(LibraryCommand::AddFolder(root))
        .unwrap();
    assert_eq!(snapshot(&handle).roots.len(), 1);
    handle.commands.send(LibraryCommand::Scan).unwrap();
    let mut started = false;
    let mut progress = false;
    let mut finished = false;
    loop {
        match handle.events.recv_timeout(Duration::from_secs(15)).unwrap() {
            LibraryEvent::ScanStarted => started = true,
            LibraryEvent::ScanProgress(p) => {
                progress = true;
                assert_eq!(p.imported, 1);
            }
            LibraryEvent::ScanFinished { warnings, .. } => {
                finished = true;
                assert!(warnings.is_empty());
            }
            LibraryEvent::Snapshot(snapshot) => {
                assert_eq!(snapshot.songs.len(), 1);
                assert_eq!(snapshot.songs[0].title, "Fixture Tone");
                break;
            }
            LibraryEvent::Error(error) => panic!("{error}"),
            LibraryEvent::Warning(warning) => panic!("{warning}"),
            _ => {}
        }
    }
    assert!(started && progress && finished);
}

#[test]
fn early_cancellation_is_honored_and_next_scan_can_run() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.flac"),
        root.join("song.flac"),
    )
    .unwrap();
    let handle = service::spawn(
        AppPaths::at(temp.path().join("data")).unwrap(),
        &Default::default(),
        Default::default(),
    );
    snapshot(&handle);
    handle
        .commands
        .send(LibraryCommand::AddFolder(root))
        .unwrap();
    snapshot(&handle);
    handle.cancel.store(true, Ordering::Relaxed);
    handle.commands.send(LibraryCommand::Scan).unwrap();
    assert!(snapshot(&handle).songs.is_empty());
    handle.cancel.store(false, Ordering::Relaxed);
    handle.commands.send(LibraryCommand::Scan).unwrap();
    assert_eq!(snapshot(&handle).songs.len(), 1);
}

#[test]
fn command_error_does_not_kill_the_library_worker() {
    let temp = tempfile::tempdir().unwrap();
    let handle = service::spawn(
        AppPaths::at(temp.path().join("data")).unwrap(),
        &Default::default(),
        Default::default(),
    );
    snapshot(&handle);
    handle
        .commands
        .send(LibraryCommand::CreatePlaylist(" ".into()))
        .unwrap();
    assert!(matches!(
        handle.events.recv_timeout(Duration::from_secs(15)).unwrap(),
        LibraryEvent::Error(_)
    ));
    assert!(snapshot(&handle).playlists.is_empty());
    handle
        .commands
        .send(LibraryCommand::CreatePlaylist("Recovered".into()))
        .unwrap();
    assert_eq!(snapshot(&handle).playlists[0].name, "Recovered");
}

#[test]
fn metadata_and_playlist_operations_update_the_library_without_losing_curation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let music = root.join("track.mp3");
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.mp3"),
        &music,
    )
    .unwrap();
    let handle = service::spawn(
        AppPaths::at(temp.path().join("data")).unwrap(),
        &Default::default(),
        Default::default(),
    );
    snapshot(&handle);
    handle
        .commands
        .send(LibraryCommand::AddFolderAndScan(root))
        .unwrap();
    snapshot(&handle);
    let first = snapshot(&handle);
    let id = first.songs[0].id;
    handle.commands.send(LibraryCommand::Favorite(id)).unwrap();
    snapshot(&handle);
    handle.commands.send(LibraryCommand::Played(id)).unwrap();
    snapshot(&handle);
    handle
        .commands
        .send(LibraryCommand::ReadMetadata(id))
        .unwrap();
    let mut doc = loop {
        match handle.events.recv_timeout(Duration::from_secs(15)).unwrap() {
            LibraryEvent::MetadataLoaded(doc) => break doc,
            LibraryEvent::MetadataError(_, message) => panic!("{message}"),
            _ => {}
        }
    };
    doc.fields
        .iter_mut()
        .find(|f| f.label == "Title")
        .unwrap()
        .value = "Saved title".into();
    handle
        .commands
        .send(LibraryCommand::SaveMetadata(doc))
        .unwrap();
    let saved = snapshot(&handle);
    assert_eq!(saved.songs[0].id, id);
    assert_eq!(saved.songs[0].title, "Saved title");
    assert!(saved.songs[0].favorite);
    assert_eq!(saved.songs[0].play_count, 1);
    let playlist = temp.path().join("mix.m3u8");
    std::fs::write(
        &playlist,
        format!("#EXTM3U\n{}\n{}\n", music.display(), music.display()),
    )
    .unwrap();
    handle
        .commands
        .send(LibraryCommand::ImportPlaylist(playlist))
        .unwrap();
    let imported = snapshot(&handle);
    assert_eq!(imported.songs.len(), 1);
    assert_eq!(imported.playlists[0].entries.len(), 2);
    let output = temp.path().join("export.m3u8");
    handle
        .commands
        .send(LibraryCommand::ExportPlaylist(
            imported.playlists[0].id,
            output.clone(),
            true,
        ))
        .unwrap();
    loop {
        match handle.events.recv_timeout(Duration::from_secs(15)).unwrap() {
            LibraryEvent::OperationFinished { .. } => break,
            LibraryEvent::Error(e) => panic!("{e}"),
            _ => {}
        }
    }
    assert_eq!(
        mixdio_core::playlist_file::read(&output)
            .unwrap()
            .entries
            .into_iter()
            .map(|entry| entry.path)
            .collect::<Vec<_>>(),
        vec![music.clone(), music]
    );
    let image = temp.path().join("custom.png");
    image::RgbImage::from_pixel(16, 16, image::Rgb([20, 40, 60]))
        .save(&image)
        .unwrap();
    let key = format!("playlist:{}", imported.playlists[0].id);
    handle
        .commands
        .send(LibraryCommand::SetArtwork(key.clone(), Some(image)))
        .unwrap();
    let customized = snapshot(&handle);
    let cached = customized.artwork[&key].clone();
    handle.commands.send(LibraryCommand::CleanArtwork).unwrap();
    snapshot(&handle);
    assert!(cached.is_file(), "Cleanup must preserve custom artwork");
    handle
        .commands
        .send(LibraryCommand::DeletePlaylist(imported.playlists[0].id))
        .unwrap();
    assert!(!snapshot(&handle).artwork.contains_key(&key));
}

#[test]
fn lyric_and_curation_commands_round_trip_through_the_worker() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let music = root.join("song.flac");
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.flac"),
        &music,
    )
    .unwrap();
    let handle = service::spawn(
        AppPaths::at(temp.path().join("data")).unwrap(),
        &Default::default(),
        Default::default(),
    );
    snapshot(&handle);
    handle
        .commands
        .send(LibraryCommand::AddFolderAndScan(root))
        .unwrap();
    let mut scanned = snapshot(&handle);
    if scanned.songs.is_empty() {
        scanned = snapshot(&handle);
    }
    let id = scanned.songs[0].id;
    handle
        .commands
        .send(LibraryCommand::ReadLyrics(id))
        .unwrap();
    let mut document = loop {
        if let LibraryEvent::LyricsLoaded(document) =
            handle.events.recv_timeout(Duration::from_secs(15)).unwrap()
        {
            break document;
        }
    };
    document.text = "[00:00.10]<00:00.10>Worker <00:00.20>lyrics".into();
    handle
        .commands
        .send(LibraryCommand::SaveLyrics(document))
        .unwrap();
    assert!(snapshot(&handle).songs[0].details.has_lyrics);
    handle.commands.send(LibraryCommand::ReadSong(id)).unwrap();
    let whole = loop {
        if let LibraryEvent::SongRead(song) =
            handle.events.recv_timeout(Duration::from_secs(15)).unwrap()
        {
            break song;
        }
    };
    assert!(whole.details.lyrics.contains("Worker"));
    assert!(music.with_extension("lrc").is_file());
    handle
        .commands
        .send(LibraryCommand::SetFavorites(vec![id], true))
        .unwrap();
    snapshot(&handle);
    handle
        .commands
        .send(LibraryCommand::CreatePlaylist("Worker mix".into()))
        .unwrap();
    let pl = snapshot(&handle).playlists[0].id;
    handle
        .commands
        .send(LibraryCommand::AddManyToPlaylist(pl, vec![id, id]))
        .unwrap();
    snapshot(&handle);
    let file = temp.path().join("library.mixdio-backup");
    handle
        .commands
        .send(LibraryCommand::Backup(file.clone()))
        .unwrap();
    loop {
        match handle.events.recv_timeout(Duration::from_secs(15)).unwrap() {
            LibraryEvent::OperationFinished { .. } => break,
            LibraryEvent::Error(e) => panic!("{e}"),
            _ => {}
        }
    }
    assert!(file.is_file());
    handle
        .commands
        .send(LibraryCommand::ReadBackup(file))
        .unwrap();
    let backup = loop {
        if let LibraryEvent::BackupLoaded(backup) =
            handle.events.recv_timeout(Duration::from_secs(15)).unwrap()
        {
            break backup;
        }
    };
    handle
        .commands
        .send(LibraryCommand::RestoreBackup(Box::new(
            mixdio_core::backup::Restore {
                backup: *backup,
                mapping: Default::default(),
                preferences: false,
            },
        )))
        .unwrap();
    let result = snapshot(&handle);
    // The playlist is still there, so restoring does not add another.
    assert_eq!(result.playlists.len(), 1);
    assert_eq!(result.playlists[0].entries.len(), 2);
    assert!(result.songs[0].favorite);
}

#[test]
fn ordered_shutdown_flushes_session_and_preferences_after_queued_commands() {
    let temp = tempfile::tempdir().unwrap();
    let paths = AppPaths::at(temp.path().join("data")).unwrap();
    let handle = service::spawn(paths.clone(), &Default::default(), Default::default());
    snapshot(&handle);
    let final_prefs = mixdio_core::settings::Preferences {
        volume: 0.42,
        ..Default::default()
    };
    let final_session = mixdio_core::queue::QueueState {
        song_ids: vec![7],
        order: vec![0],
        cursor: Some(0),
        position: 12.5,
    };
    let (ack_tx, ack_rx) = std::sync::mpsc::channel();
    handle
        .commands
        .send(LibraryCommand::Shutdown {
            session: final_session.clone(),
            preferences: final_prefs.clone(),
            ack: ack_tx,
        })
        .unwrap();
    ack_rx
        .recv_timeout(Duration::from_secs(15))
        .unwrap()
        .unwrap();
    let reopened = mixdio_core::library::Library::open(&paths.database)
        .unwrap()
        .full_snapshot()
        .unwrap();
    assert!((reopened.preferences.volume - 0.42).abs() < 0.001);
    assert_eq!(reopened.session.position, 12.5);
    assert_eq!(reopened.session.song_ids, vec![7]);
}

fn send(handle: &service::LibraryHandle, command: LibraryCommand) {
    handle.commands.send(command).unwrap();
}

/// The library after a scan of all folders, and what the scan said.
fn rescan(
    handle: &service::LibraryHandle,
) -> (
    std::sync::Arc<mixdio_core::model::Snapshot>,
    String,
    Vec<String>,
) {
    send(handle, LibraryCommand::Scan);
    let (message, warnings) = loop {
        match handle.events.recv_timeout(Duration::from_secs(15)).unwrap() {
            LibraryEvent::ScanFinished { message, warnings } => break (message, warnings),
            LibraryEvent::Error(error) => panic!("{error}"),
            _ => {}
        }
    };
    (snapshot(handle), message, warnings)
}

/// A library that watches nothing, with `names` as copies of one track in its only folder.
fn library_with(
    temp: &std::path::Path,
    names: &[&str],
) -> (service::LibraryHandle, std::path::PathBuf) {
    let root = dunce::canonicalize(temp).unwrap().join("music");
    std::fs::create_dir(&root).unwrap();
    for name in names {
        std::fs::copy(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.flac"),
            root.join(name),
        )
        .unwrap();
    }
    let handle = service::spawn(
        AppPaths::at(temp.join("data")).unwrap(),
        &Default::default(),
        Default::default(),
    );
    snapshot(&handle);
    let preferences = mixdio_core::settings::Preferences {
        watch_folders: false,
        ..Default::default()
    };
    send(&handle, LibraryCommand::Preferences(preferences));
    snapshot(&handle);
    send(&handle, LibraryCommand::AddFolder(root.clone()));
    snapshot(&handle);
    (handle, root)
}

#[test]
fn moved_and_renamed_files_keep_their_history_and_playlists() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["one.flac", "two.flac", "three.flac"]);
    let (first, _, _) = rescan(&handle);
    let id = |name: &str| {
        let song = first.songs.iter().find(|song| song.path.ends_with(name));
        song.unwrap().id
    };
    let (one, two, three) = (id("one.flac"), id("two.flac"), id("three.flac"));
    send(&handle, LibraryCommand::Favorite(one));
    snapshot(&handle);
    send(&handle, LibraryCommand::Played(one));
    snapshot(&handle);
    send(
        &handle,
        LibraryCommand::CreatePlaylistWith {
            name: "Mix".into(),
            songs: vec![two, one],
            cover: None,
        },
    );
    snapshot(&handle);

    std::fs::create_dir(root.join("Album")).unwrap();
    let new = root.join("Album").join("01 renamed.flac");
    std::fs::rename(root.join("one.flac"), &new).unwrap();
    std::fs::remove_file(root.join("three.flac")).unwrap();
    let (after, message, warnings) = rescan(&handle);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(message.contains("1 track moved"), "{message}");
    assert_eq!(after.songs.len(), 2);
    assert!(after.songs.iter().all(|song| song.id != three));
    let moved = after.songs.iter().find(|song| song.id == one).unwrap();
    assert_eq!(moved.path, new);
    assert!(moved.favorite);
    assert_eq!(moved.play_count, 1);
    let entries: Vec<_> = after.playlists[0]
        .entries
        .iter()
        .map(|entry| entry.song_id)
        .collect();
    assert_eq!(entries, [two, one]);
    assert!(rescan(&handle).1.contains("nothing new"));
}

#[test]
fn an_empty_folder_does_not_empty_the_library() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["one.flac", "two.flac"]);
    assert_eq!(rescan(&handle).0.songs.len(), 2);
    let away = temp.path().join("unplugged");
    std::fs::rename(&root, &away).unwrap();
    std::fs::create_dir(&root).unwrap();
    let (kept, _, warnings) = rescan(&handle);
    assert_eq!(kept.songs.len(), 2);
    assert!(warnings[0].contains("is empty"), "{warnings:?}");
    // One file that is gone while others remain was deleted.
    std::fs::rename(away.join("one.flac"), root.join("one.flac")).unwrap();
    assert_eq!(rescan(&handle).0.songs.len(), 1);
}

#[test]
fn favorites_do_not_wait_for_a_scan() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["first.flac"]);
    let id = rescan(&handle).0.songs[0].id;
    for index in 0..600 {
        std::fs::copy(root.join("first.flac"), root.join(format!("{index}.flac"))).unwrap();
    }
    send(&handle, LibraryCommand::Scan);
    send(&handle, LibraryCommand::Favorite(id));
    loop {
        match handle.events.recv_timeout(Duration::from_secs(20)).unwrap() {
            LibraryEvent::Snapshot(snapshot) => {
                let song = snapshot.songs.iter().find(|song| song.id == id).unwrap();
                assert!(song.favorite);
                break;
            }
            LibraryEvent::ScanFinished { .. } => panic!("the favorite waited"),
            _ => {}
        }
    }
    handle.cancel.store(true, Ordering::Relaxed);
}

#[test]
fn an_unreadable_sheet_keeps_its_tracks() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["album.flac"]);
    let sheet = root.join("album.cue");
    std::fs::write(
        &sheet,
        "TITLE \"Album\"\nFILE \"album.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n",
    )
    .unwrap();
    let (first, _, _) = rescan(&handle);
    assert_eq!(first.songs.len(), 1);
    assert!(first.songs[0].is_cue_track());
    std::fs::write(&sheet, "").unwrap();
    let (kept, _, warnings) = rescan(&handle);
    assert_eq!(warnings.len(), 1);
    assert_eq!(kept.songs.len(), 1);
    assert_eq!(kept.songs[0].id, first.songs[0].id);
}

#[test]
fn a_library_that_cannot_be_opened_waits_for_a_decision() {
    use mixdio_core::library::safety::Recovery;
    let temp = tempfile::tempdir().unwrap();
    let paths = AppPaths::at(temp.path().join("data")).unwrap();
    std::fs::write(&paths.database, vec![7; 8_192]).unwrap();
    let handle = service::spawn(paths, &Default::default(), Default::default());
    let unavailable = || match handle.events.recv_timeout(Duration::from_secs(15)).unwrap() {
        LibraryEvent::Unavailable { copied_at, .. } => assert_eq!(copied_at, None),
        _ => panic!("the library cannot be opened"),
    };
    unavailable();
    // There is no copy, and trying again changes nothing.
    for recovery in [Recovery::UseCopy, Recovery::TryAgain] {
        handle
            .commands
            .send(LibraryCommand::Recover(recovery))
            .unwrap();
        unavailable();
    }
    handle
        .commands
        .send(LibraryCommand::Recover(Recovery::StartEmpty))
        .unwrap();
    assert!(snapshot(&handle).songs.is_empty());
}

/// The next event that `pick` recognizes. Library errors end the test.
fn wait_for<T>(
    handle: &service::LibraryHandle,
    mut pick: impl FnMut(LibraryEvent) -> Option<T>,
) -> T {
    loop {
        let event = handle.events.recv_timeout(Duration::from_secs(15)).unwrap();
        if let LibraryEvent::Error(error) = &event {
            panic!("{error}");
        }
        if let Some(found) = pick(event) {
            return found;
        }
    }
}

#[test]
fn tags_of_many_files_are_saved_together_and_reported() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["one.flac", "two.flac", "gone.flac"]);
    let (songs, ..) = rescan(&handle);
    std::fs::remove_file(root.join("gone.flac")).unwrap();
    let patch = mixdio_core::metadata::BatchMetadataPatch {
        genre: Some("Folk".into()),
        ..Default::default()
    };
    // What was cancelled earlier does not stop this.
    handle
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let ids = songs.songs.iter().map(|song| song.id).collect();
    send(&handle, LibraryCommand::ApplyBatchMetadata(ids, patch));
    let total = wait_for(&handle, |event| match event {
        LibraryEvent::FileProgress(progress) => Some(progress.total),
        _ => None,
    });
    assert_eq!(total, 3);
    let (message, warnings) = wait_for(&handle, |event| match event {
        LibraryEvent::OperationFinished { message, warnings } => Some((message, warnings)),
        _ => None,
    });
    assert_eq!(message, "Saved tags to 2 files, 1 warning.");
    assert!(
        warnings[0]
            .ends_with("Cannot find gone.flac. It was moved, or its drive is not connected.")
    );
    let folk = snapshot(&handle);
    let folk = folk.songs.iter().filter(|song| song.genre == "Folk");
    assert_eq!(folk.count(), 2);
}

#[test]
fn folders_that_are_not_there_are_refused_or_named() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["one.flac"]);
    rescan(&handle);
    let nowhere = temp.path().join("nowhere");
    send(&handle, LibraryCommand::AddFolderAndScan(nowhere));
    let reason = wait_for(&handle, |event| match event {
        LibraryEvent::ScanFailed(reason) => Some(reason),
        LibraryEvent::ScanStarted => panic!("scanned a folder that does not exist"),
        _ => None,
    });
    assert!(reason.starts_with("Music folder does not exist"));

    let missing = || {
        send(&handle, LibraryCommand::FindFolders);
        wait_for(&handle, |event| match event {
            LibraryEvent::MissingFolders(missing) => Some(missing),
            _ => None,
        })
    };
    assert!(missing().is_empty());
    std::fs::rename(&root, temp.path().join("elsewhere")).unwrap();
    assert_eq!(missing(), [root]);
}

#[test]
fn unmounted_root_is_protected_even_when_excluded_folders_exist() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["one.flac", "two.flac"]);
    let excluded = root.join("Excluded");
    std::fs::create_dir(&excluded).unwrap();
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.flac"),
        excluded.join("hidden.flac"),
    )
    .unwrap();
    assert_eq!(rescan(&handle).0.songs.len(), 3);

    // Exclude one subfolder so excluded tracks exist in the database.
    let prefs = mixdio_core::settings::Preferences {
        watch_folders: false,
        excluded_folders: vec![excluded],
        ..Default::default()
    };
    send(&handle, LibraryCommand::Preferences(prefs));
    assert_eq!(snapshot(&handle).songs.len(), 2);

    // Simulate the drive being unplugged (mountpoint exists as an empty directory).
    let away = temp.path().join("unplugged");
    std::fs::rename(&root, &away).unwrap();
    std::fs::create_dir(&root).unwrap();

    let (kept, _, warnings) = rescan(&handle);
    assert_eq!(kept.songs.len(), 2);
    assert!(
        warnings.iter().any(|w| w.contains("is empty")),
        "{warnings:?}"
    );
}

#[test]
fn saving_lyrics_on_a_cue_track_fails_without_overwriting_album_lrc() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["album.flac", "other.flac"]);
    let sheet = root.join("album.cue");
    std::fs::write(
        &sheet,
        "TITLE \"Album\"\nFILE \"album.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n",
    )
    .unwrap();
    let album_lrc = root.join("album.lrc");
    std::fs::write(&album_lrc, "original album lyrics").unwrap();

    let (scanned, ..) = rescan(&handle);
    let cue_song = scanned.songs.iter().find(|s| s.is_cue_track()).unwrap();
    let other_song = scanned.songs.iter().find(|s| !s.is_cue_track()).unwrap();

    send(&handle, LibraryCommand::ReadLyrics(cue_song.id));
    let err_id = wait_for(&handle, |event| match event {
        LibraryEvent::LyricsError(id, _) => Some(id),
        LibraryEvent::LyricsLoaded(_) => panic!("CUE track must not open shared lyric document"),
        _ => None,
    });
    assert_eq!(err_id, cue_song.id);

    // Even if a SaveLyrics command targeting the CUE track is sent directly, Album.lrc stays untouched.
    send(&handle, LibraryCommand::ReadLyrics(other_song.id));
    let mut doc = wait_for(&handle, |event| match event {
        LibraryEvent::LyricsLoaded(doc) => Some(doc),
        _ => None,
    });
    doc.song_id = cue_song.id;
    doc.path = album_lrc.clone();
    doc.text = "overwritten".into();
    send(&handle, LibraryCommand::SaveLyrics(doc));
    let err_id = wait_for(&handle, |event| match event {
        LibraryEvent::LyricsError(id, _) => Some(id),
        LibraryEvent::LyricsSaved(_) => panic!("CUE track must not save shared lyric document"),
        _ => None,
    });
    assert_eq!(err_id, cue_song.id);
    assert_eq!(
        std::fs::read_to_string(&album_lrc).unwrap(),
        "original album lyrics"
    );
}

#[test]
fn queued_discard_does_not_run_after_shutdown_is_requested() {
    let temp = tempfile::tempdir().unwrap();
    let (handle, root) = library_with(temp.path(), &["keep.flac"]);
    let (scanned, ..) = rescan(&handle);
    let id = scanned.songs[0].id;
    let file = root.join("keep.flac");
    assert!(file.is_file());
    for index in 0..200 {
        std::fs::copy(&file, root.join(format!("extra_{index}.flac"))).unwrap();
    }

    // Queue Discard followed immediately by Shutdown while a scan is in flight; shutdown must
    // prevent the queued file deletion from running.
    let (ack_tx, ack_rx) = std::sync::mpsc::channel();
    send(&handle, LibraryCommand::Scan);
    send(&handle, LibraryCommand::Discard(vec![id]));
    send(
        &handle,
        LibraryCommand::Shutdown {
            session: Default::default(),
            preferences: Default::default(),
            ack: ack_tx,
        },
    );
    handle.cancel.store(true, Ordering::Relaxed);
    ack_rx
        .recv_timeout(Duration::from_secs(15))
        .unwrap()
        .unwrap();
    assert!(file.is_file(), "queued Discard ran after Shutdown");
}
