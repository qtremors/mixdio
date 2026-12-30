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
        "tone.tta",
        "tone-surround.m4a",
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

/// Samples of a tone as a file holds them, and whether its bytes are in the order of the network.
fn tone(frames: usize, big_endian: bool) -> Vec<u8> {
    (0..frames)
        .flat_map(|at| {
            let sample = ((at as f32 * 0.1).sin() * 12_000.) as i16;
            match big_endian {
                true => sample.to_be_bytes(),
                false => sample.to_le_bytes(),
            }
        })
        .collect()
}

/// The `fmt ` chunk of 16-bit mono sound at 8 kHz.
fn format_chunk() -> Vec<u8> {
    let mut chunk = Vec::new();
    for field in [1_u16, 1] {
        chunk.extend(field.to_le_bytes());
    }
    for field in [8_000_u32, 16_000] {
        chunk.extend(field.to_le_bytes());
    }
    for field in [2_u16, 16] {
        chunk.extend(field.to_le_bytes());
    }
    chunk
}

#[test]
fn plain_sound_is_read_from_au_wave64_and_rf64() {
    const FRAMES: usize = 8_000;
    let temp = tempfile::tempdir().unwrap();

    let mut au = b".snd".to_vec();
    for field in [28_u32, u32::MAX, 3, 8_000, 1, 0] {
        au.extend(field.to_be_bytes());
    }
    au.extend(tone(FRAMES, true));

    let tail = b"\xf3\xac\xd3\x11\x8c\xd1\x00\xc0\x4f\x8e\xdb\x8a";
    let mut w64 = b"riff\x2e\x91\xcf\x11\xa5\xd6\x28\xdb\x04\xc1\x00\x00".to_vec();
    w64.extend([0; 8]);
    w64.extend(b"wave");
    w64.extend(tail);
    // The first chunk has an odd length, which the next one is moved for.
    for (name, body) in [
        (b"junk", vec![1; 3]),
        (b"fmt ", format_chunk()),
        (b"data", tone(FRAMES, false)),
    ] {
        w64.extend(name);
        w64.extend(tail);
        w64.extend((body.len() as u64 + 24).to_le_bytes());
        w64.extend(&body);
        w64.resize(w64.len().next_multiple_of(8), 0);
    }

    let mut rf64 = b"RF64\xff\xff\xff\xffWAVEds64\x1c\0\0\0".to_vec();
    let sound = tone(FRAMES, false);
    for field in [0, sound.len() as u64, FRAMES as u64] {
        rf64.extend(field.to_le_bytes());
    }
    rf64.extend([0; 4]);
    rf64.extend(b"fmt \x10\0\0\0");
    rf64.extend(format_chunk());
    rf64.extend(b"data\xff\xff\xff\xff");
    rf64.extend(sound);

    for (name, bytes, format) in [
        ("tone.au", au, "AU"),
        ("tone.w64", w64, "W64"),
        ("tone.wav", rf64, "WAV"),
    ] {
        let path = temp.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let song = scanner::read_song(&path, temp.path()).unwrap();
        assert_eq!(song.details.format, format, "{name}");
        assert_eq!(song.duration, 1., "{name}");
        assert!(song.is_lossless(), "{name}");
        let mut decoder = UniversalDecoder::open(&path).unwrap();
        let mut sound = Vec::new();
        assert_eq!(decoder.read_samples(&mut sound, 2 * FRAMES), FRAMES);
        let expected = |at: usize| (at as f32 * 0.1).sin() * 12_000. / 32_768.;
        let near = |value: f32, at: usize| (value - expected(at)).abs() < 1e-3;
        assert!(sound.iter().enumerate().all(|(at, value)| near(*value, at)));
        decoder.seek(std::time::Duration::from_millis(500)).unwrap();
        assert!(near(decoder.next().unwrap(), 4_000), "{name}");
        // What is cut off is missing, and the rest still plays.
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() - 8_000]).unwrap();
        let mut decoder = UniversalDecoder::open(&path).unwrap();
        assert_eq!(decoder.read_samples(&mut sound, 2 * FRAMES), 4_000);
    }
}

#[test]
fn true_audio_is_restored_exactly_from_every_place() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.tta");
    let mut decoder = UniversalDecoder::open(&path).unwrap();
    let mut whole = Vec::new();
    // Two channels at 8 kHz for 0.4 seconds.
    assert_eq!(decoder.read_samples(&mut whole, 100_000), 6_400);
    let loudest = whole
        .iter()
        .fold(0_f32, |most, sample| most.max(sample.abs()));
    assert!((0.1..1.).contains(&loudest));
    assert!(whole.chunks(2).all(|frame| frame[0] == frame[1]));
    let mut rest = Vec::new();
    decoder.seek(std::time::Duration::from_millis(300)).unwrap();
    decoder.read_samples(&mut rest, 100_000);
    assert_eq!(rest, whole[4_800..]);

    // Damage leaves silence, and does not end in an error.
    let temp = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle..middle + 400].fill(0xff);
    let damaged = temp.path().join("damaged.tta");
    std::fs::write(&damaged, bytes).unwrap();
    let mut decoder = UniversalDecoder::open(&damaged).unwrap();
    assert_eq!(decoder.read_samples(&mut rest, 100_000), 6_400);
}

#[test]
fn aac_plays_at_the_rate_and_in_the_channels_it_was_made_for() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let decoder = UniversalDecoder::open(&root.join("tone-surround.m4a")).unwrap();
    assert_eq!((decoder.sample_rate(), decoder.channels()), (48_000, 6));

    // HE-AAC keeps the lower half of the sound as plain AAC, and says so in its setup.
    let mut bytes = std::fs::read(root.join("tone-aac.m4a")).unwrap();
    let setup = bytes
        .windows(3)
        .position(|bytes| bytes == [0x56, 0xe5, 0])
        .unwrap();
    bytes[setup + 2] = 0x88;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("tone-he.m4a");
    std::fs::write(&path, bytes).unwrap();
    let plain = UniversalDecoder::open(&root.join("tone-aac.m4a")).unwrap();
    let mut decoder = UniversalDecoder::open(&path).unwrap();
    assert_eq!(decoder.sample_rate(), 2 * plain.sample_rate());
    assert!(
        decoder
            .by_ref()
            .take(20_000)
            .any(|sample| sample.abs() > 0.05)
    );
    let song = scanner::read_song(&path, temp.path()).unwrap();
    assert_eq!(song.title, "Fixture Tone");
}
