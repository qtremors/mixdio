// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The optional columns of a track list.

use super::SortKey;
use serde::{Deserialize, Deserializer, Serialize};

/// Optional columns of a track list, in the order they are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Column {
    Artist,
    Album,
    Genre,
    Year,
    Plays,
    LastPlayed,
    Added,
    Size,
    Format,
}

impl Column {
    pub const ALL: [Self; 9] = [
        Self::Artist,
        Self::Album,
        Self::Genre,
        Self::Year,
        Self::Plays,
        Self::LastPlayed,
        Self::Added,
        Self::Size,
        Self::Format,
    ];
    pub const DEFAULT: [Self; 3] = [Self::Artist, Self::Album, Self::Format];

    pub fn label(self) -> &'static str {
        match self {
            Self::Plays => "Plays",
            Self::Added => "Added",
            Self::Size => "Size",
            Self::Format => "Format",
            _ => self.sort_key().label(),
        }
    }

    pub fn sort_key(self) -> SortKey {
        match self {
            Self::Artist => SortKey::Artist,
            Self::Album => SortKey::Album,
            Self::Genre => SortKey::Genre,
            Self::Year => SortKey::Year,
            Self::Plays => SortKey::Plays,
            Self::LastPlayed => SortKey::LastPlayed,
            Self::Added => SortKey::Added,
            Self::Size => SortKey::Size,
            Self::Format => SortKey::Quality,
        }
    }
}

/// Read known columns and ignore the rest, for the same reason as [`Views`].
pub(crate) fn lenient_columns<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Column>, D::Error> {
    let raw = Vec::<serde_json::Value>::deserialize(deserializer)?;
    let mut columns: Vec<Column> = raw
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect();
    columns.sort_unstable();
    columns.dedup();
    Ok(columns)
}
