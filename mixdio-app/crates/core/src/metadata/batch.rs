// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The same tags for many files. Everything that is not named stays as it is in each file.

use super::{
    writer::{replace, write_copy},
    *,
};
use crate::{playback::holding::Holder, scanner::fingerprint};
use anyhow::ensure;
use lofty::tag::TagExt;
use std::path::Path;

/// New values for tags. An empty one removes the tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchMetadataPatch {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    pub year: Option<String>,
    pub disc: Option<String>,
    pub disc_total: Option<String>,
    pub cover_path: Option<PathBuf>,
}

impl BatchMetadataPatch {
    pub fn is_empty(&self) -> bool {
        self.artist.is_none()
            && self.album.is_none()
            && self.album_artist.is_none()
            && self.genre.is_none()
            && self.composer.is_none()
            && self.year.is_none()
            && self.disc.is_none()
            && self.disc_total.is_none()
            && self.cover_path.is_none()
    }
}

/// A patch that was checked, with its picture read, so that each file takes as little as possible.
pub struct BatchEdit {
    values: Vec<(ItemKey, String)>,
    picture: Option<Picture>,
}

impl BatchEdit {
    pub fn new(patch: BatchMetadataPatch, covers: &Path) -> Result<Self> {
        let mut values = Vec::new();
        for (key, value) in [
            (ItemKey::TrackArtist, patch.artist),
            (ItemKey::AlbumTitle, patch.album),
            (ItemKey::AlbumArtist, patch.album_artist),
            (ItemKey::Genre, patch.genre),
            (ItemKey::Composer, patch.composer),
            (ItemKey::RecordingDate, patch.year),
            (ItemKey::DiscNumber, patch.disc),
            (ItemKey::DiscTotal, patch.disc_total),
        ] {
            let Some(mut value) = value else { continue };
            ensure!(
                !value.contains('\0'),
                "{} contains a null character",
                label(key)
            );
            if matches!(key, ItemKey::DiscNumber | ItemKey::DiscTotal) {
                value = value.trim().to_owned();
                ensure!(
                    value.is_empty() || value.parse::<u32>().is_ok(),
                    "{} must be a whole number",
                    label(key)
                );
            }
            values.push((key, value));
        }
        let picture = patch.cover_path.map(|path| load_artwork(&path, covers));
        Ok(Self {
            values,
            picture: picture.transpose()?.map(|artwork| artwork.picture),
        })
    }

    pub fn apply(&self, path: &Path, holder: &Holder) -> Result<()> {
        if self.values.is_empty() && self.picture.is_none() {
            return Ok(());
        }
        ensure!(
            !std::fs::symlink_metadata(path)?.file_type().is_symlink(),
            "Symbolic links are not edited in place"
        );
        ensure!(
            !std::fs::metadata(path)?.permissions().readonly(),
            "The music file is read-only"
        );
        let stamp = fingerprint(path);
        let file = lofty::read_from_path(path)?;
        let mut tag = editing_tag(&file);
        let tag_type = tag.tag_type();
        for (key, value) in &self.values {
            tag.remove_key(*key);
            if !value.is_empty() && key.map_key(tag_type).is_some() {
                tag.insert_text(*key, value.clone());
            }
        }
        if let Some(picture) = &self.picture {
            let mut picture = picture.clone();
            if tag_type == TagType::Mp4Ilst {
                picture.set_pic_type(PictureType::Other);
                picture.set_description(None);
            }
            while tag.picture_count() > 0 {
                tag.remove_picture(0);
            }
            tag.push_picture(picture);
        }

        let (temporary, verified) = write_copy(path, &file, &tag)?;
        let written = verified.tag(tag_type);
        ensure!(
            written.is_some() || tag.is_empty(),
            "Edited tags could not be read back; original file was kept"
        );
        // Numbers may gain or lose zeros in front, and a total without its number is stored beside a 0.
        let plain = |text: &str| match text.trim().parse::<u64>() {
            Ok(0) => None,
            Ok(number) => Some(number.to_string()),
            Err(_) => Some(text.to_owned()),
        };
        for (key, _) in &self.values {
            if key.map_key(tag_type).is_none() {
                continue;
            }
            let stored = written.and_then(|written| written.get_string(*key));
            ensure!(
                stored.and_then(plain) == tag.get_string(*key).and_then(plain),
                "{} did not round trip in this file format; original file was kept",
                label(*key)
            );
        }
        replace(path, temporary, stamp, holder)
    }
}
