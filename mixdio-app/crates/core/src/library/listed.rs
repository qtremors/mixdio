// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Reads tracks for lists. Their lyrics and most tags are passed over where they are stored, so a
//! large library opens quickly and takes little memory.

use super::song_with_details;
use crate::model::{AlbumArtist, Song, TrackDetails};
use rusqlite::types::ValueRef;
use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, MapAccess, Visitor},
};
use std::{borrow::Cow, collections::BTreeMap, fmt, path::PathBuf, sync::Arc};

/// A track without its long texts. See [`TrackDetails::shorten`].
pub(super) fn song(row: &rusqlite::Row<'_>) -> rusqlite::Result<Arc<Song>> {
    song_with_details(row, |text| {
        let ValueRef::Text(text) = text else {
            return TrackDetails::default();
        };
        serde_json::from_slice::<Listed>(text)
            .map(TrackDetails::from)
            .unwrap_or_default()
    })
    .map(Arc::new)
}

/// [`TrackDetails`] as they are stored, with only the parts lists need.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Listed {
    file_size: u64,
    modified_ns: u64,
    sidecar_modified_ns: u64,
    folder_art_stamp: u64,
    bitrate: Option<u32>,
    sample_rate: Option<u32>,
    channels: Option<u8>,
    bit_depth: Option<u8>,
    format: String,
    lyrics: HasText,
    tags: FewTags,
    composer: String,
    label: String,
    catalog_number: String,
    is_dsd: bool,
    dsd_rate: Option<u32>,
    cue_audio_path: Option<PathBuf>,
    cue_start_secs: Option<f64>,
    cue_end_secs: Option<f64>,
    album_artist: AlbumArtist,
}

impl From<Listed> for TrackDetails {
    fn from(listed: Listed) -> Self {
        let mut details = Self {
            file_size: listed.file_size,
            modified_ns: listed.modified_ns,
            sidecar_modified_ns: listed.sidecar_modified_ns,
            folder_art_stamp: listed.folder_art_stamp,
            bitrate: listed.bitrate,
            sample_rate: listed.sample_rate,
            channels: listed.channels,
            bit_depth: listed.bit_depth,
            format: listed.format,
            lyrics: String::new(),
            has_lyrics: false,
            tags: listed.tags.0,
            composer: listed.composer,
            label: listed.label,
            catalog_number: listed.catalog_number,
            is_dsd: listed.is_dsd,
            dsd_rate: listed.dsd_rate,
            cue_audio_path: listed.cue_audio_path,
            cue_start_secs: listed.cue_start_secs,
            cue_end_secs: listed.cue_end_secs,
            album_artist: listed.album_artist,
        };
        details.shorten();
        details.has_lyrics = listed.lyrics.0;
        details
    }
}

/// Whether a text holds more than blanks.
#[derive(Default)]
struct HasText(bool);

impl<'de> Deserialize<'de> for HasText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Look;
        impl Visitor<'_> for Look {
            type Value = HasText;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text")
            }

            fn visit_str<E>(self, text: &str) -> Result<HasText, E> {
                Ok(HasText(!text.trim_start().is_empty()))
            }
        }
        deserializer.deserialize_str(Look)
    }
}

/// The tags that [`TrackDetails::shorten`] makes use of.
#[derive(Default)]
struct FewTags(BTreeMap<String, String>);

impl<'de> Deserialize<'de> for FewTags {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Pick;
        impl<'de> Visitor<'de> for Pick {
            type Value = FewTags;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("tags")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FewTags, A::Error> {
                let mut tags = BTreeMap::new();
                while let Some(name) = map.next_key::<Cow<str>>()? {
                    if TrackDetails::is_listed_tag(&name) {
                        tags.insert(name.into_owned(), map.next_value()?);
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(FewTags(tags))
            }
        }
        deserializer.deserialize_map(Pick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_for_a_list_gives_what_shortening_would() {
        let full = TrackDetails {
            file_size: 7,
            sample_rate: Some(96_000),
            format: "FLAC".into(),
            lyrics: "One \"line\"\nand another".into(),
            tags: [
                ("Composer", "Ann\\Bo"),
                ("Comment", "Long"),
                ("ReplayGain track", "-6.50 dB"),
            ]
            .map(|(name, value)| (name.into(), value.into()))
            .into(),
            cue_start_secs: Some(1.5),
            ..Default::default()
        };
        for details in [full, TrackDetails::default()] {
            let stored = serde_json::to_vec(&details).unwrap();
            let read: TrackDetails = serde_json::from_slice::<Listed>(&stored).unwrap().into();
            let mut shortened = details;
            shortened.shorten();
            assert_eq!(read, shortened);
        }
    }
}
