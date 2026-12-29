// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What a search finds: collections by name, and tracks.

use super::{
    Request,
    collections::{UNKNOWN_GENRE, album_rows},
    reorder, tracks,
};
use crate::{
    browsing::BrowseRow as Row,
    model::Song,
    smart,
    text::{contains_folded, fold, natural_key},
    views::{PageView, SortKey, ViewKind},
};

pub fn search_rank(song: &Song, query: &str) -> u8 {
    rank(song, &fold(query.trim()))
}

/// How far down a track belongs for a query, which must already be folded.
fn rank(song: &Song, query: &str) -> u8 {
    let is = |text: &str| contains_folded(text, query) && fold(text) == query;
    let title = contains_folded(&song.title, query).then(|| fold(&song.title));
    match title {
        Some(title) if title == query => 0,
        Some(title) if title.starts_with(query) => 1,
        _ if is(&song.artist) || is(&song.album) => 2,
        Some(_) => 3,
        None => 4,
    }
}

impl Request<'_> {
    /// Everything with a matching name, by kind, followed by the matching tracks. The chosen order
    /// is for the tracks; collections beside them are in the order of their names.
    pub fn search(&self, query: &str) -> Vec<Row> {
        if self.folded.is_empty() {
            return Vec::new();
        }
        let by_name = PageView {
            sort: SortKey::Title,
            descending: false,
            ..ViewKind::Albums.default_view()
        };
        let mut rows = self.artists(by_name);
        rows.extend(album_rows(self.songs, &self.folded, by_name));
        rows.extend(self.playlists(by_name));
        let mut genres = self.genres(by_name);
        genres.retain(|row| !matches!(row, Row::Group { title, .. } if title == UNKNOWN_GENRE));
        rows.extend(genres);
        let query = smart::Query::parse(query);
        let mut selected = query.select(self.songs);
        if self.view.sort == SortKey::Default && !query.is_ordered() {
            selected.sort_by_cached_key(|s| (rank(s, &self.folded), natural_key(&s.title)));
        }
        reorder(&mut selected, self.view);
        rows.extend(tracks(selected));
        rows
    }
}
