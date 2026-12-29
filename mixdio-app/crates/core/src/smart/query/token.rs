// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Single conditions of a query, such as `year>=1990`, `lossless:true`, or a word.

use super::DAY;
use crate::{
    model::Song,
    text::{Words, contains_folded, fold},
};

#[derive(Clone, Debug)]
pub enum Token {
    Number {
        field: NumberField,
        op: &'static str,
        value: u32,
    },
    /// Time since an event, compared in seconds.
    Age {
        field: AgeField,
        op: &'static str,
        seconds: i64,
    },
    Flag(Flag, bool),
    Text(TextField, String),
    Words(Words),
}

#[derive(Clone, Copy, Debug)]
pub enum AgeField {
    Added,
    LastPlayed,
}

#[derive(Clone, Copy, Debug)]
pub enum NumberField {
    Rate,
    Bits,
    Bitrate,
    Year,
    Plays,
    Duration,
}

#[derive(Clone, Copy, Debug)]
pub enum Flag {
    Lossless,
    HiRes,
    Dsd,
    Cue,
    Favorite,
    Unplayed,
    ReplayGain,
    Cover,
    Lyrics,
}

#[derive(Clone, Copy, Debug)]
pub enum TextField {
    Format,
    Artist,
    Album,
    Genre,
    Composer,
    Title,
    Folder,
}

fn compare<T: PartialOrd>(actual: T, op: &str, target: T) -> bool {
    match op {
        ">=" => actual >= target,
        "<=" => actual <= target,
        ">" => actual > target,
        "<" => actual < target,
        "=" | "==" => actual == target,
        _ => false,
    }
}

fn split_comparison(token: &str) -> Option<(&str, &'static str, &str)> {
    [">=", "<=", "==", ">", "<", "="]
        .into_iter()
        .find_map(|op| {
            let (field, value) = token.split_once(op)?;
            Some((field.trim(), op, value.trim()))
        })
}

/// Seconds in an age such as `30d`, `2w`, `6m`, or `1y`. A bare number is days.
fn parse_age(value: &str) -> Option<i64> {
    let digits = value.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let days = match &value[digits.len()..] {
        "" | "d" => 1,
        "w" => 7,
        "m" => 30,
        "y" => 365,
        _ => return None,
    };
    Some(i64::from(digits.parse::<u32>().ok()?) * days * DAY)
}

/// Seconds in a length such as `90`, `90s`, `10m`, `1h`, or `3:30`.
fn parse_length(value: &str) -> Option<u32> {
    if let Some((minutes, seconds)) = value.split_once(':') {
        let minutes: u32 = minutes.parse().ok()?;
        return minutes.checked_mul(60)?.checked_add(seconds.parse().ok()?);
    }
    let digits = value.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = match &value[digits.len()..] {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3_600,
        _ => return None,
    };
    digits.parse::<u32>().ok()?.checked_mul(unit)
}

impl Token {
    pub fn parse(token: &str) -> Self {
        let lower = token.to_lowercase();
        let words = || Self::Words(Words::new(token));
        if let Some((field, op, value)) = split_comparison(&lower) {
            let age = |field| parse_age(value).map(|seconds| Self::Age { field, op, seconds });
            let number = |field| {
                let value = match field {
                    NumberField::Duration => parse_length(value),
                    _ => value.parse().ok(),
                };
                value.map(|value| Self::Number { field, op, value })
            };
            return match field {
                "rate" | "sr" | "hz" => number(NumberField::Rate),
                "bits" | "depth" | "bitdepth" => number(NumberField::Bits),
                "bitrate" | "kbps" => number(NumberField::Bitrate),
                "year" => number(NumberField::Year),
                "played" | "plays" => number(NumberField::Plays),
                "duration" | "secs" => number(NumberField::Duration),
                "added" => age(AgeField::Added),
                "lastplayed" => age(AgeField::LastPlayed),
                _ => None,
            }
            .unwrap_or_else(words);
        }
        let Some((field, value)) = lower.split_once(':') else {
            return words();
        };
        let value = value.trim();
        let on = value != "false" && value != "0";
        let present = !matches!(value, "missing" | "none" | "false" | "0");
        let text = |field| Self::Text(field, fold(value));
        match field.trim() {
            "lossless" => Self::Flag(Flag::Lossless, on),
            "hires" | "hi-res" => Self::Flag(Flag::HiRes, on),
            "dsd" => Self::Flag(Flag::Dsd, on),
            "cue" => Self::Flag(Flag::Cue, on),
            "favorite" | "fav" => Self::Flag(Flag::Favorite, on),
            "unplayed" => Self::Flag(Flag::Unplayed, on),
            "rg" | "replaygain" => Self::Flag(Flag::ReplayGain, present),
            "cover" | "artwork" => Self::Flag(Flag::Cover, present),
            "lyrics" => Self::Flag(Flag::Lyrics, present),
            "folder" | "path" => text(TextField::Folder),
            "format" | "codec" => text(TextField::Format),
            "artist" => text(TextField::Artist),
            "album" => text(TextField::Album),
            "genre" => text(TextField::Genre),
            "composer" => text(TextField::Composer),
            "title" => text(TextField::Title),
            _ => words(),
        }
    }

    pub fn matches(&self, song: &Song, now: i64) -> bool {
        let details = &song.details;
        match self {
            Self::Number { field, op, value } => match field {
                NumberField::Rate => details.sample_rate,
                NumberField::Bits => details.bit_depth.map(u32::from),
                NumberField::Bitrate => details.bitrate,
                NumberField::Year => song.year,
                NumberField::Plays => Some(song.play_count),
                NumberField::Duration => Some(song.duration.max(0.) as u32),
            }
            .is_some_and(|actual| compare(actual, op, *value)),
            Self::Age { field, op, seconds } => {
                let since = match field {
                    AgeField::Added => Some(song.added_at),
                    AgeField::LastPlayed => song.last_played,
                };
                // A track that was never played is longer ago than any age.
                let age = since.map_or(i64::MAX, |since| now.saturating_sub(since).max(0));
                compare(age, op, *seconds)
            }
            Self::Flag(flag, on) => {
                *on == match flag {
                    Flag::Lossless => song.is_lossless(),
                    Flag::HiRes => song.is_hires(),
                    Flag::Dsd => details.is_dsd,
                    Flag::Cue => song.is_cue_track(),
                    Flag::Favorite => song.favorite,
                    Flag::Unplayed => song.play_count == 0,
                    Flag::Cover => song.cover.is_some(),
                    Flag::Lyrics => details.has_lyrics,
                    Flag::ReplayGain => {
                        details.tags.contains_key("ReplayGain track")
                            || details.tags.contains_key("ReplayGain album")
                    }
                }
            }
            Self::Text(field, value) => {
                let has = |text: &str| contains_folded(text, value);
                match field {
                    TextField::Format => has(&details.format),
                    TextField::Artist => has(&song.artist) || has(&song.album_artist),
                    TextField::Album => has(&song.album),
                    TextField::Genre => has(&song.genre),
                    TextField::Composer => has(&details.composer),
                    TextField::Title => has(&song.title),
                    TextField::Folder => song
                        .path
                        .parent()
                        .is_some_and(|folder| has(&folder.to_string_lossy())),
                }
            }
            Self::Words(words) => song.matches_words(words),
        }
    }
}
