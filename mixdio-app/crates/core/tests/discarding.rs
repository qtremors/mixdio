// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Moving music to the trash. Alone in its file, because it moves the folder the trash is in.

use mixdio_core::{
    service::{self, LibraryCommand, LibraryEvent},
    settings::AppPaths,
};
use std::{path::Path, time::Duration};

#[test]
#[cfg_attr(windows, ignore = "uses the Recycle Bin of whoever runs it")]
fn discarded_tracks_leave_the_library_and_wait_in_the_trash() {
    let temp = tempfile::tempdir().unwrap();
    // SAFETY: nothing else runs in this process yet.
    unsafe { std::env::set_var("XDG_DATA_HOME", temp.path().join("share")) };
    let music = temp.path().join("music");
    std::fs::create_dir(&music).unwrap();
    let tone = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.flac");
    for name in ["one.flac", "two.flac"] {
        std::fs::copy(&tone, music.join(name)).unwrap();
    }
    std::fs::write(music.join("one.lrc"), "[00:01.00]Line").unwrap();

    let handle = service::spawn(
        AppPaths {
            database: temp.path().join("library.sqlite3"),
            covers: temp.path().join("covers"),
            data: temp.path().to_path_buf(),
        },
        &Default::default(),
        Default::default(),
    );
    let send = |command| handle.commands.send(command).unwrap();
    let next = || handle.events.recv_timeout(Duration::from_secs(20)).unwrap();
    send(LibraryCommand::AddFolderAndScan(music.clone()));
    while !matches!(next(), LibraryEvent::ScanFinished { .. }) {}
    send(LibraryCommand::Refresh);
    let songs = loop {
        if let LibraryEvent::Snapshot(snapshot) = next()
            && snapshot.songs.len() == 2
        {
            break snapshot.songs.clone();
        }
    };
    let one = songs
        .iter()
        .find(|song| song.path.ends_with("one.flac"))
        .unwrap();
    send(LibraryCommand::Discard(vec![one.id, one.id]));
    let message = loop {
        if let LibraryEvent::OperationFinished { message, warnings } = next() {
            // The second time, the file is gone already.
            assert!(warnings.len() <= 1, "{warnings:?}");
            break message;
        }
    };
    assert!(message.starts_with("Moved 1 file to the "), "{message}");
    let left = loop {
        if let LibraryEvent::Snapshot(snapshot) = next() {
            break snapshot.songs.clone();
        }
    };
    assert_eq!(left.len(), 1);
    assert!(left[0].path.ends_with("two.flac"));
    let files = |folder: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    assert_eq!(files(&music), ["two.flac"]);
    if cfg!(unix) {
        let trash = temp.path().join("share/Trash/files");
        assert_eq!(files(&trash), ["one.flac", "one.lrc"]);
    }
}
