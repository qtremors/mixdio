// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

use mixdio_core::{
    library::Library,
    model::Song,
    scanner,
    settings::{Preferences, RepeatMode},
};
use std::{
    collections::HashSet,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

fn track(root: &Path, name: &str) -> Song {
    Song {
        path: root.join(name),
        title: name.into(),
        artist: "Artist".into(),
        album: "Album".into(),
        album_artist: "Artist".into(),
        duration: 1.,
        ..Default::default()
    }
}

fn wav(path: &Path) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for _ in 0..8000 {
        writer.write_sample(100_i16).unwrap();
    }
    writer.finalize().unwrap();
}

#[test]
fn rescanning_preserves_identity_favorites_and_play_counts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let db = root.join("library.sqlite");
    let mut library = Library::open(&db).unwrap();
    let mut song = track(root, "one.mp3");
    let seen = HashSet::from([song.path.clone()]);
    library
        .apply_scan(root, &[song.clone()], &seen, true)
        .unwrap();
    let original = library.snapshot().unwrap().songs.remove(0);
    library.favorite(original.id).unwrap();
    library.played(original.id).unwrap();
    song.title = "Updated tag".into();
    library.apply_scan(root, &[song], &seen, true).unwrap();
    let current = library.snapshot().unwrap().songs.remove(0);
    assert_eq!(current.id, original.id);
    assert_eq!(current.added_at, original.added_at);
    assert!(current.favorite);
    assert_eq!(current.play_count, 1);
    assert_eq!(current.title, "Updated tag");
    drop(library);
    assert_eq!(
        Library::open(&db).unwrap().snapshot().unwrap().songs[0],
        current
    );
}

#[test]
fn duplicate_playlist_entries_can_be_reordered_and_removed_individually() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut library = Library::open(&root.join("library.sqlite")).unwrap();
    let tracks = vec![track(root, "a.mp3"), track(root, "b.mp3")];
    library
        .apply_scan(
            root,
            &tracks,
            &tracks.iter().map(|s| s.path.clone()).collect(),
            true,
        )
        .unwrap();
    let songs = library.snapshot().unwrap().songs;
    let playlist = library.create_playlist("  Test  ").unwrap();
    for id in [songs[0].id, songs[1].id, songs[0].id] {
        library.add_to_playlist(playlist, id).unwrap();
    }
    let entries = library.snapshot().unwrap().playlists[0].entries.clone();
    library.move_entry(playlist, entries[2].id, -1).unwrap();
    let changed = library.snapshot().unwrap().playlists[0].entries.clone();
    assert_eq!(
        changed.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![entries[0].id, entries[2].id, entries[1].id]
    );
    library.remove_entry(entries[0].id).unwrap();
    assert_eq!(library.snapshot().unwrap().playlists[0].entries.len(), 2);
    library.rename_playlist(playlist, "Renamed").unwrap();
    assert_eq!(library.snapshot().unwrap().playlists[0].name, "Renamed");
    assert!(library.create_playlist(" ").is_err());
    assert!(library.add_to_playlist(playlist, 9999).is_err());
    library.delete_playlist(playlist).unwrap();
    assert!(library.snapshot().unwrap().playlists.is_empty());
}

#[test]
fn prune_only_removes_missing_tracks_inside_the_scanned_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    let other = temp.path().join("other");
    std::fs::create_dir_all(&root).unwrap();
    let mut library = Library::open(&temp.path().join("library.sqlite")).unwrap();
    let tracks = vec![
        track(&root, "a.mp3"),
        track(&root, "b.mp3"),
        track(&other, "c.mp3"),
    ];
    library
        .apply_scan(
            temp.path(),
            &tracks,
            &tracks.iter().map(|s| s.path.clone()).collect(),
            false,
        )
        .unwrap();
    let playlist = library.create_playlist("Pruning").unwrap();
    let songs = library.snapshot().unwrap().songs;
    library.add_to_playlist(playlist, songs[1].id).unwrap();
    library
        .apply_scan(&root, &[], &HashSet::from([tracks[0].path.clone()]), true)
        .unwrap();
    let snapshot = library.snapshot().unwrap();
    assert_eq!(snapshot.songs.len(), 2);
    assert!(snapshot.songs.iter().any(|s| s.path == tracks[2].path));
    assert!(snapshot.playlists[0].entries.is_empty());
}

#[test]
fn failed_or_partial_traversal_can_disable_pruning() {
    let temp = tempfile::tempdir().unwrap();
    let mut library = Library::open(&temp.path().join("library.sqlite")).unwrap();
    let song = track(temp.path(), "a.mp3");
    library
        .apply_scan(temp.path(), &[song], &HashSet::new(), false)
        .unwrap();
    library
        .apply_scan(temp.path(), &[], &HashSet::new(), false)
        .unwrap();
    assert_eq!(library.snapshot().unwrap().songs.len(), 1);
}

#[test]
fn removing_overlapping_roots_preserves_tracks_covered_by_remaining_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap();
    let nested = root.join("album");
    std::fs::create_dir(&nested).unwrap();
    let mut library = Library::open(&root.join("library.sqlite")).unwrap();
    library.add_root(&root).unwrap();
    library.add_root(&nested).unwrap();
    let tracks = vec![track(&root, "a.mp3"), track(&nested, "b.mp3")];
    library
        .apply_scan(
            &root,
            &tracks,
            &tracks.iter().map(|s| s.path.clone()).collect(),
            true,
        )
        .unwrap();
    library.remove_root(&root).unwrap();
    assert_eq!(library.snapshot().unwrap().songs[0].path, tracks[1].path);
    library.remove_root(&nested).unwrap();
    assert!(library.snapshot().unwrap().songs.is_empty());
}

#[test]
fn preferences_survive_reopening() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db.sqlite");
    let mut library = Library::open(&path).unwrap();
    library
        .save_preferences(&Preferences {
            volume: 0.25,
            shuffle: true,
            repeat: RepeatMode::One,
            ..Default::default()
        })
        .unwrap();
    drop(library);
    let prefs = Library::open(&path)
        .unwrap()
        .snapshot()
        .unwrap()
        .preferences;
    assert_eq!(prefs.volume, 0.25);
    assert!(prefs.shuffle);
    assert_eq!(prefs.repeat, RepeatMode::One);
}

#[test]
fn scanner_reads_real_audio_and_keeps_corrupt_paths_seen() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    wav(&root.join("Track.WAV"));
    std::fs::write(root.join("bad.mp3"), "not audio").unwrap();
    std::fs::write(root.join("ignored.wma"), "not supported").unwrap();
    let cancel = AtomicBool::new(false);
    let mut last = None;
    let scan = scanner::scan(&root, &temp.path().join("covers"), &cancel, |p| {
        last = Some(p)
    })
    .unwrap();
    assert_eq!(scan.songs.len(), 1);
    assert_eq!(scan.songs[0].title, "Track");
    assert!((scan.songs[0].duration - 1.).abs() < 0.01);
    assert_eq!(scan.seen.len(), 2);
    assert_eq!(scan.warnings.len(), 1);
    assert_eq!(last.unwrap().skipped, 1);
    assert!(scan.can_prune);
    assert!(!scan.cancelled);
}

#[test]
fn cancellation_does_not_return_a_completed_scan() {
    let temp = tempfile::tempdir().unwrap();
    let cancel = AtomicBool::new(true);
    wav(&temp.path().join("track.wav"));
    let scan = scanner::scan(temp.path(), &temp.path().join("covers"), &cancel, |_| {}).unwrap();
    assert!(scan.cancelled);
    assert!(scan.songs.is_empty());
    cancel.store(false, Ordering::Relaxed);
    assert!(scanner::scan(&temp.path().join("missing"), temp.path(), &cancel, |_| {}).is_err());
}

#[test]
fn wav_decoding_and_seeking_use_the_actual_playback_decoder() {
    use mixdio_core::playback::decoder::UniversalDecoder;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("audio.wav");
    wav(&path);
    let mut source = UniversalDecoder::open(&path).unwrap();
    assert_eq!(source.total_duration().unwrap().as_secs(), 1);
    assert!(source.next().unwrap() > 0.);
    source.seek(std::time::Duration::from_millis(500)).unwrap();
    assert!(source.count() > 0);
}

#[test]
fn unreadable_tracks_seen_during_rescan_keep_existing_user_data() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let path = root.join("track.wav");
    wav(&path);
    let mut library = Library::open(&temp.path().join("library.sqlite")).unwrap();
    let cancel = AtomicBool::new(false);
    let first = scanner::scan(&root, &temp.path().join("covers"), &cancel, |_| {}).unwrap();
    library
        .apply_scan(&root, &first.songs, &first.seen, first.can_prune)
        .unwrap();
    let id = library.snapshot().unwrap().songs[0].id;
    library.favorite(id).unwrap();
    library.played(id).unwrap();
    std::fs::write(path, "temporarily unreadable audio").unwrap();
    let second = scanner::scan(&root, &temp.path().join("covers"), &cancel, |_| {}).unwrap();
    assert_eq!(second.warnings.len(), 1);
    assert!(second.songs.is_empty());
    library
        .apply_scan(&root, &second.songs, &second.seen, second.can_prune)
        .unwrap();
    let song = library.snapshot().unwrap().songs.remove(0);
    assert_eq!(song.id, id);
    assert!(song.favorite);
    assert_eq!(song.play_count, 1);
}

#[test]
fn song_and_playlist_ids_are_never_reused_after_deletion() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let mut library = Library::open(&temp.path().join("library.sqlite")).unwrap();
    let a = track(&root, "a.mp3");
    library
        .apply_scan(
            &root,
            std::slice::from_ref(&a),
            &HashSet::from([a.path.clone()]),
            true,
        )
        .unwrap();
    let first_id = library.full_snapshot().unwrap().songs[0].id;
    // Delete the highest-ID song by pruning it.
    library
        .apply_scan(&root, &[], &HashSet::new(), true)
        .unwrap();
    assert!(library.full_snapshot().unwrap().songs.is_empty());
    // Import a brand-new track; it must not recycle first_id.
    let b = track(&root, "b.mp3");
    library
        .apply_scan(
            &root,
            std::slice::from_ref(&b),
            &HashSet::from([b.path.clone()]),
            true,
        )
        .unwrap();
    let second_id = library.full_snapshot().unwrap().songs[0].id;
    assert!(second_id > first_id, "song ID {first_id} was reused");

    let p1 = library.create_playlist("First").unwrap();
    library.delete_playlist(p1).unwrap();
    let p2 = library.create_playlist("Second").unwrap();
    assert!(p2 > p1, "playlist ID {p1} was reused");
}

#[test]
fn truncated_cached_cover_is_regenerated_on_rescan() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    let covers = temp.path().join("covers");
    std::fs::create_dir(&root).unwrap();
    let path = root.join("track.mp3");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.mp3"),
        &path,
    )
    .unwrap();
    image::RgbImage::from_pixel(16, 16, image::Rgb([100, 120, 140]))
        .save(root.join("cover.png"))
        .unwrap();
    let cancel = AtomicBool::new(false);
    let first = scanner::scan(&root, &covers, &cancel, |_| {}).unwrap();
    let cover_path = first.songs[0].cover.clone().expect("cover cached");
    let valid_len = std::fs::metadata(&cover_path).unwrap().len();
    assert!(valid_len > 33);
    // Truncate the cached PNG to simulate an interrupted write.
    std::fs::write(&cover_path, b"\x89PNG\r\n\x1a\ntruncated").unwrap();
    let second = scanner::scan_cached(&root, &covers, &cancel, &first.songs, |_| {}).unwrap();
    assert_eq!(
        second.songs.len(),
        1,
        "rescan must regenerate truncated cover instead of skipping"
    );
    assert!(image::open(&cover_path).is_ok());
}

#[cfg(unix)]
#[test]
fn non_utf8_unix_paths_round_trip_without_colliding() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let mut library = Library::open(&temp.path().join("library.sqlite")).unwrap();
    let p1 = root.join(OsString::from_vec(b"track_\xff.mp3".to_vec()));
    let p2 = root.join(OsString::from_vec(b"track_\xfe.mp3".to_vec()));
    let s1 = Song {
        path: p1.clone(),
        title: "One".into(),
        ..Default::default()
    };
    let s2 = Song {
        path: p2.clone(),
        title: "Two".into(),
        ..Default::default()
    };
    library
        .apply_scan(
            &root,
            &[s1, s2],
            &HashSet::from([p1.clone(), p2.clone()]),
            false,
        )
        .unwrap();
    let songs = library.full_snapshot().unwrap().songs;
    assert_eq!(songs.len(), 2);
    let paths: HashSet<_> = songs.iter().map(|s| s.path.clone()).collect();
    assert!(paths.contains(&p1));
    assert!(paths.contains(&p2));
}

#[test]
fn replace_root_preserves_metadata_and_remaps_exclusions_and_offsets() {
    let temp = tempfile::tempdir().unwrap();
    let old = dunce::canonicalize(temp.path()).unwrap().join("old");
    let new = dunce::canonicalize(temp.path()).unwrap().join("new");
    std::fs::create_dir_all(old.join("Hidden")).unwrap();
    std::fs::create_dir_all(new.join("Hidden")).unwrap();
    wav(&old.join("song.wav"));
    wav(&new.join("song.wav"));
    let mut library = Library::open(&temp.path().join("library.sqlite")).unwrap();
    library.add_root(&old).unwrap();
    let mut song = track(&old, "song.wav");
    song.details.lyrics = "[00:01.00]Kept lyrics".into();
    library
        .apply_scan(&old, &[song.clone()], &HashSet::from([song.path]), false)
        .unwrap();
    let mut prefs = library.full_snapshot().unwrap().preferences;
    prefs.excluded_folders.push(old.join("Hidden"));
    prefs.lyric_offsets.insert(old.join("song.wav"), 250);
    library.save_preferences(&prefs).unwrap();
    library.replace_root(&old, &new).unwrap();
    let after = library.full_snapshot().unwrap();
    assert_eq!(after.songs.len(), 1);
    assert_eq!(after.songs[0].path, new.join("song.wav"));
    let kept = library.get_song(after.songs[0].id).unwrap().unwrap();
    assert_eq!(kept.details.lyrics, "[00:01.00]Kept lyrics");
    assert_eq!(after.preferences.excluded_folders, vec![new.join("Hidden")]);
    assert_eq!(after.preferences.lyric_offsets[&new.join("song.wav")], 250);
}

struct Batches<'a> {
    cancel: &'a AtomicBool,
    cancel_after: usize,
    batches: Vec<Vec<Song>>,
    last: scanner::ScanProgress,
}

impl scanner::Listener for Batches<'_> {
    fn progress(&mut self, progress: scanner::ScanProgress) {
        self.last = progress;
    }

    fn save(&mut self, songs: Vec<Song>) -> anyhow::Result<()> {
        self.batches.push(songs);
        let enough = self.batches.len() >= self.cancel_after;
        self.cancel.store(enough, Ordering::Relaxed);
        Ok(())
    }
}

/// Counts attempts to save, which all fail.
struct FullDisk(usize);

impl scanner::Listener for FullDisk {
    fn save(&mut self, _: Vec<Song>) -> anyhow::Result<()> {
        self.0 += 1;
        anyhow::bail!("disk full")
    }
}

#[test]
fn scans_hand_over_tracks_in_batches_and_keep_them_when_cancelled() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    wav(&root.join("000.wav"));
    for index in 1..450 {
        std::fs::copy(root.join("000.wav"), root.join(format!("{index:03}.wav"))).unwrap();
    }
    std::fs::write(root.join("broken.flac"), b"not audio").unwrap();
    let scan = |cancel_after: usize| {
        let cancel = AtomicBool::new(false);
        let mut found = Batches {
            cancel: &cancel,
            cancel_after,
            batches: Vec::new(),
            last: scanner::ScanProgress::default(),
        };
        let result = scanner::scan_batched::<Song>(
            &root,
            &temp.path().join("covers"),
            &cancel,
            &[],
            &Preferences::default(),
            &mut found,
        )
        .unwrap();
        (result, found.batches, found.last)
    };

    let (result, batches, last) = scan(usize::MAX);
    assert!(!result.cancelled && result.can_prune);
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(result.seen.len(), 451);
    assert!(batches.len() > 1);
    let paths: HashSet<_> = batches.iter().flatten().map(|s| &s.path).collect();
    assert_eq!(paths.len(), 450);
    assert_eq!(
        (last.total, last.discovered, last.imported),
        (451, 451, 450)
    );

    let (result, batches, _) = scan(1);
    assert!(result.cancelled);
    let read = batches.iter().flatten().count();
    assert!((200..450).contains(&read), "{read}");
}

#[test]
fn a_failed_save_stops_the_scan() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("music");
    std::fs::create_dir(&root).unwrap();
    wav(&root.join("000.wav"));
    for index in 1..300 {
        std::fs::copy(root.join("000.wav"), root.join(format!("{index:03}.wav"))).unwrap();
    }
    let mut disk = FullDisk(0);
    let result = scanner::scan_batched::<Song>(
        &root,
        &temp.path().join("covers"),
        &AtomicBool::new(false),
        &[],
        &Preferences::default(),
        &mut disk,
    );
    assert!(result.is_err());
    assert_eq!(disk.0, 1);
}

#[test]
fn saved_preferences_are_read_without_touching_the_library() {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("library.sqlite3");
    let read = mixdio_core::library::saved_preferences;
    assert!(!read(&database).light_theme);
    assert!(!database.exists(), "looking must not create a library");

    let mut library = Library::open(&database).unwrap();
    let preferences = Preferences {
        light_theme: true,
        ..Default::default()
    };
    library.save_preferences(&preferences).unwrap();
    assert!(read(&database).light_theme, "also while it is open");
    drop(library);
    assert!(read(&database).light_theme);

    std::fs::write(&database, "not a database").unwrap();
    assert!(!read(&database).light_theme);
}

#[test]
fn one_unreadable_setting_does_not_reset_the_others() {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("library.sqlite3");
    let mut library = Library::open(&database).unwrap();
    let preferences = Preferences {
        light_theme: true,
        volume: 0.25,
        ..Default::default()
    };
    library.save_preferences(&preferences).unwrap();
    drop(library);
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute(
            "UPDATE settings SET value=json_set(value,'$.repeat','Backwards') WHERE key='preferences'",
            [],
        )
        .unwrap();
    let read = mixdio_core::library::saved_preferences(&database);
    assert!(read.light_theme);
    assert_eq!(read.volume, 0.25);
    assert_eq!(read.repeat, mixdio_core::settings::RepeatMode::Off);
}

#[test]
fn replace_root_preserves_cue_sheet_tracks_and_updates_audio_path() {
    let temp = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(temp.path()).unwrap();
    let old = base.join("old");
    let new = base.join("new");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();

    let cue_text = "PERFORMER \"Band\"\nTITLE \"Album\"\nFILE \"album.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"First\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Second\"\n    INDEX 01 00:00:50\n";
    for dir in [&old, &new] {
        wav(&dir.join("album.wav"));
        std::fs::write(dir.join("album.cue"), cue_text).unwrap();
    }

    let mut library = Library::open(&base.join("library.sqlite")).unwrap();
    library.add_root(&old).unwrap();
    let scanned =
        scanner::scan(&old, &base.join("covers"), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(scanned.songs.len(), 2);
    library
        .apply_scan(&old, &scanned.songs, &scanned.seen, true)
        .unwrap();

    library.replace_root(&old, &new).unwrap();
    let after = library.full_snapshot().unwrap();
    assert_eq!(after.songs.len(), 2);
    for song in &after.songs {
        assert!(song.is_cue_track());
        let (cue_path, _) = mixdio_core::cue::split_virtual_track_path(&song.path).unwrap();
        assert_eq!(cue_path, new.join("album.cue"));
        let full = library.get_song(song.id).unwrap().unwrap();
        assert_eq!(full.details.cue_audio_path, Some(new.join("album.wav")));
    }
}

#[test]
fn scanner_skips_os_trash_directories() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("drive");
    std::fs::create_dir_all(&root).unwrap();
    wav(&root.join("real.wav"));
    for trash_dir in [
        ".Trash-1000/files",
        ".Trash/1000/files",
        ".Trashes/501",
        "$RECYCLE.BIN/S-1-5-21",
        "System Volume Information",
    ] {
        let dir = root.join(trash_dir);
        std::fs::create_dir_all(&dir).unwrap();
        wav(&dir.join("deleted.wav"));
    }
    let scan = scanner::scan(
        &root,
        &temp.path().join("covers"),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(scan.songs.len(), 1);
    assert_eq!(scan.songs[0].path, root.join("real.wav"));
    assert_eq!(scan.seen.len(), 1);
}

#[test]
fn cue_sheet_cannot_escape_its_folder_or_hide_unrelated_tracks() {
    let temp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temp.path()).unwrap().join("music");
    let album_dir = root.join("Album");
    let other_dir = root.join("Other");
    std::fs::create_dir_all(&album_dir).unwrap();
    std::fs::create_dir_all(&other_dir).unwrap();
    let secret = other_dir.join("secret.wav");
    wav(&secret);

    let traversal_cue = album_dir.join("escape.cue");
    std::fs::write(
        &traversal_cue,
        "TITLE \"Escape\"\nFILE \"../Other/secret.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Stolen\"\n    INDEX 01 00:00:00\n",
    )
    .unwrap();
    assert!(mixdio_core::cue::parse_cue_file(&traversal_cue).is_err());

    let abs_cue = album_dir.join("abs.cue");
    std::fs::write(
        &abs_cue,
        format!(
            "TITLE \"Abs\"\nFILE \"{}\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Stolen\"\n    INDEX 01 00:00:00\n",
            secret.display()
        ),
    )
    .unwrap();
    assert!(mixdio_core::cue::parse_cue_file(&abs_cue).is_err());

    let scan = scanner::scan(
        &root,
        &temp.path().join("covers"),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(scan.songs.len(), 1);
    assert_eq!(scan.songs[0].path, secret);
    assert!(!scan.songs[0].is_cue_track());
    assert_eq!(scan.warnings.len(), 2);
}

#[test]
fn schema_creates_playlist_entries_song_index_and_rejects_newer_versions() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("library.sqlite3");
    let library = Library::open(&db).unwrap();
    drop(library);

    let conn = rusqlite::Connection::open(&db).unwrap();
    let has_index: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_playlist_entries_song_id')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(has_index, "idx_playlist_entries_song_id must exist");

    // Simulate a database written by a newer Mixdio version.
    conn.execute_batch("PRAGMA user_version = 999;").unwrap();
    drop(conn);
    let err = Library::open(&db)
        .err()
        .expect("newer schema version must fail");
    assert!(
        err.to_string().contains("newer version"),
        "unexpected error: {err}"
    );
}

#[test]
fn preferences_sanitized_clamps_non_finite_and_out_of_range_floats() {
    let mut prefs = Preferences {
        volume: f32::NAN,
        playback_speed: f32::INFINITY,
        crossfade: 99,
        ..Default::default()
    };
    prefs.audio_effects.preamp_db = f32::NAN;
    prefs.audio_effects.balance = f32::NEG_INFINITY;
    prefs.audio_effects.bands[0] = f32::INFINITY;
    let sanitized = prefs.sanitized();
    assert!(sanitized.volume.is_finite() && (0. ..=1.).contains(&sanitized.volume));
    assert!(sanitized.playback_speed.is_finite() && (0.5..=2.).contains(&sanitized.playback_speed));
    assert_eq!(sanitized.crossfade, Preferences::LONGEST_CROSSFADE);
    assert!(sanitized.audio_effects.preamp_db.is_finite());
    assert!(sanitized.audio_effects.balance.is_finite());
    assert!(sanitized.audio_effects.bands[0].is_finite());

    let clamped = Preferences {
        volume: 5.0,
        playback_speed: 0.1,
        ..Default::default()
    }
    .sanitized();
    assert_eq!(clamped.volume, 1.0);
    assert_eq!(clamped.playback_speed, 0.5);
}

#[test]
fn an_album_stays_whole_when_its_files_do_not_name_its_artist() {
    use mixdio_core::model::AlbumArtist;
    let temp = tempfile::tempdir().unwrap();
    let mut library = Library::open(&temp.path().join("library.sqlite3")).unwrap();
    let guess = |number: u32, artist: &str| {
        let mut song = track(temp.path(), &format!("{number}.mp3"));
        song.artist = artist.into();
        song.album_artist = artist.into();
        song.track = Some(number);
        song.details.album_artist = AlbumArtist::Guessed;
        song
    };
    let artists = |library: &Library| -> Vec<String> {
        let mut songs = library.snapshot().unwrap().songs;
        songs.sort_by_key(|song| song.track);
        songs.iter().map(|song| song.album_artist.clone()).collect()
    };
    let songs = [guess(1, "Ana"), guess(2, "Ana; Ben"), guess(3, "Ana")];
    library
        .apply_scan(temp.path(), &songs, &HashSet::new(), false)
        .unwrap();
    assert_eq!(artists(&library), ["Ana"; 3]);
    // The tracks keep their own artists.
    assert!(
        library
            .snapshot()
            .unwrap()
            .songs
            .iter()
            .any(|song| song.artist == "Ana; Ben")
    );

    // Later tracks can show that it is a compilation.
    let more = [guess(4, "Cy"), guess(5, "Dee"), guess(6, "Eve")];
    library.store(&more).unwrap();
    assert_eq!(artists(&library), ["Various Artists"; 6]);

    // As soon as one file names the artist, it counts for all.
    let mut named = guess(6, "Eve");
    named.album_artist = "The Collective".into();
    named.details.album_artist = AlbumArtist::Tagged;
    library.store(&[named]).unwrap();
    assert_eq!(artists(&library), ["The Collective"; 6]);

    // Reading a changed file again does not take it off the album.
    library.store(&[guess(2, "Ana; Ben")]).unwrap();
    assert_eq!(artists(&library), ["The Collective"; 6]);
}
