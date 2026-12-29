// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

use mixdio_core::{
    metadata,
    playback::{decoder::UniversalDecoder, holding::Holder},
    scanner,
};
use std::path::Path;

#[test]
fn common_formats_decode_seek_and_scan_with_the_production_libraries() {
    let temp = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for name in [
        "tone.wav",
        "tone.mp3",
        "tone.flac",
        "tone.ogg",
        "tone-aac.m4a",
        "tone-alac.m4a",
        "tone.aac",
    ] {
        let path = root.join(name);
        let mut decoder =
            UniversalDecoder::open(&path).unwrap_or_else(|e| panic!("{name} decoder: {e:#}"));
        assert!(decoder.next().is_some(), "{name}");
        decoder
            .seek(std::time::Duration::from_millis(100))
            .unwrap_or_else(|e| panic!("{name} seek: {e:#}"));
        assert!(
            decoder.take(512).any(|s| s.abs() > 0.001),
            "{name} must decode actual audio after seeking"
        );
        let song = scanner::read_song(&path, temp.path())
            .unwrap_or_else(|e| panic!("{name} metadata: {e:#}"));
        assert!(song.duration > 0.2, "{name} duration {}", song.duration);
        if name != "tone.aac" {
            assert_eq!(song.title, "Fixture Tone", "{name}");
            assert_eq!(song.artist, "Tremors Test", "{name}");
            assert_eq!(song.album, "Test Tone", "{name}");
        }
    }
}

#[test]
fn artwork_is_extracted_to_a_reusable_local_png() {
    let temp = tempfile::tempdir().unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone-art.flac");
    let first = scanner::read_song(&path, temp.path()).unwrap();
    let cover = first.cover.expect("embedded artwork should be cached");
    assert!(cover.starts_with(temp.path()));
    let image = image::open(&cover).unwrap();
    assert!(image.width() <= 512 && image.height() <= 512);
    let second = scanner::read_song(&path, temp.path()).unwrap();
    assert_eq!(second.cover, Some(cover));
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
}

#[test]
fn a_file_is_read_as_what_it_contains_whatever_its_name_says() {
    let temp = tempfile::tempdir().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (fixture, name) in [
        ("tone.flac", "a.mp3"),
        ("tone.mp3", "b.flac"),
        ("tone-aac.m4a", "c.mp3"),
        ("tone-alac.m4a", "d.alac"),
        ("tone.ogg", "e.oga"),
    ] {
        let path = temp.path().join(name);
        std::fs::copy(fixtures.join(fixture), &path).unwrap();
        let song = scanner::read_song(&path, temp.path())
            .unwrap_or_else(|error| panic!("{fixture} as {name}: {error:#}"));
        assert_eq!(song.title, "Fixture Tone", "{fixture} as {name}");

        let mut document = metadata::read(1, &path, temp.path()).unwrap();
        let title = document
            .fields
            .iter_mut()
            .find(|field| field.key == lofty::tag::ItemKey::TrackTitle)
            .unwrap();
        title.value = "New Name".into();
        metadata::save(&document, &Holder::default())
            .unwrap_or_else(|error| panic!("{fixture} as {name}: {error:#}"));
        let song = scanner::read_song(&path, temp.path()).unwrap();
        assert_eq!(song.title, "New Name", "{fixture} as {name}");
    }
}

#[test]
fn damaged_tags_do_not_hide_a_track_and_other_files_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.mp3");
    let sound = std::fs::read(&fixture).unwrap();
    // A tag that says it is longer than the file.
    let mut damaged = b"ID3\x04\x00\x00\x00\x00\x00\x20TIT2\x7f\x7f\x7f\x7f\x00\x00".to_vec();
    damaged.resize(42, 0);
    damaged.extend(&sound);
    let path = temp.path().join("Damaged.mp3");
    std::fs::write(&path, damaged).unwrap();
    let song = scanner::read_song(&path, temp.path()).unwrap();
    assert!(song.duration > 0.2);

    let page = "<!DOCTYPE html><p>Not music.</p>".repeat(400);
    let noise: Vec<u8> = (0..60_000u64)
        .map(|i| (i.wrapping_mul(6_364_136_223_846_793_005) >> 29) as u8)
        .collect();
    for (name, content) in [
        ("page.mp3", page.as_bytes()),
        ("noise.flac", &noise),
        ("empty.ogg", &[]),
    ] {
        let path = temp.path().join(name);
        std::fs::write(&path, content).unwrap();
        assert!(scanner::read_song(&path, temp.path()).is_err(), "{name}");
    }
}
