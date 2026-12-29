// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Where playback starts and lands. The fixtures hold twelve seconds of a tone that rises by
//! 100 Hz every second from 200 Hz, so its pitch tells the time.

use mixdio_core::playback::decoder::UniversalDecoder;
use std::{path::Path, time::Duration};

const NAMES: [&str; 5] = [
    "sweep.webm",
    "sweep.opus",
    "sweep.mp3",
    "sweep.m4a",
    "sweep.ogg",
];

fn open(name: &str) -> UniversalDecoder {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    UniversalDecoder::open(&path).unwrap_or_else(|error| panic!("{name}: {error:#}"))
}

/// The time at the start of the sound that comes next, by its pitch.
fn time_heard(decoder: &mut UniversalDecoder) -> f64 {
    let rate = f64::from(decoder.sample_rate());
    let channels = usize::from(decoder.channels());
    let mut samples = Vec::new();
    decoder.read_samples(&mut samples, (rate * 0.1) as usize * channels);
    let rises: Vec<f64> = samples
        .chunks(channels)
        .map(|frame| frame[0])
        .collect::<Vec<_>>()
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0. && pair[1] >= 0.)
        .map(|(index, pair)| index as f64 + f64::from(pair[0] / (pair[0] - pair[1])))
        .collect();
    assert!(rises.len() > 2, "only {} samples, no tone", samples.len());
    let (first, last) = (rises[0], rises[rises.len() - 1]);
    let pitch = (rises.len() - 1) as f64 / (last - first) * rate;
    (pitch - 200.) / 100. - (first + last) / 2. / rate
}

#[test]
fn seeking_lands_where_it_should() {
    for name in NAMES {
        let mut decoder = open(name);
        for wanted in [1., 7.37, 3.5, 11.2, 5.01] {
            decoder.seek(Duration::from_secs_f64(wanted)).unwrap();
            let heard = time_heard(&mut decoder);
            assert!(
                (heard - wanted).abs() < 0.012,
                "{name} is at {heard:.3} s instead of {wanted} s"
            );
        }
    }
}

#[test]
fn the_silence_of_the_encoder_is_left_out() {
    for name in NAMES {
        let mut decoder = open(name);
        let length = decoder.total_duration().unwrap().as_secs_f64();
        assert!((length - 12.).abs() < 0.01, "{name} takes {length} s");
        let mut samples = Vec::new();
        let mut frames = 0;
        while decoder.read_samples(&mut samples, 8192) > 0 {
            frames += samples.len() / usize::from(decoder.channels());
        }
        let heard = frames as f64 / f64::from(decoder.sample_rate());
        assert!((heard - 12.).abs() < 0.015, "{name} plays for {heard} s");
    }
}

#[test]
fn a_track_can_be_played_again_after_its_end() {
    for name in NAMES {
        let mut decoder = open(name);
        let mut samples = Vec::new();
        for wanted in [9., 2.] {
            while decoder.read_samples(&mut samples, 65_536) > 0 {}
            decoder.seek(Duration::from_secs_f64(wanted)).unwrap();
            let heard = time_heard(&mut decoder);
            assert!((heard - wanted).abs() < 0.012, "{name} is at {heard:.3} s");
        }
    }
}
