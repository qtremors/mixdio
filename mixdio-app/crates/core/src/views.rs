// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! How each kind of page lays out and orders its content. Choices are remembered per kind, so
//! albums can stay a wall of covers while playlists stay a compact list.

mod columns;
mod kind;
mod order;
mod sorting;

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

pub use columns::Column;
pub(crate) use columns::lenient_columns;
pub use kind::ViewKind;
pub use order::SortKey;
pub use sorting::sort_songs;
pub(crate) use sorting::{GroupLabel, sort_collections};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    LargeGrid,
    #[default]
    Grid,
    SmallGrid,
    List,
    Compact,
}

impl Layout {
    pub const ALL: [Self; 5] = [
        Self::LargeGrid,
        Self::Grid,
        Self::SmallGrid,
        Self::List,
        Self::Compact,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::LargeGrid => "Large covers",
            Self::Grid => "Covers",
            Self::SmallGrid => "Small covers",
            Self::List => "List",
            Self::Compact => "Compact list",
        }
    }

    pub fn is_grid(self) -> bool {
        matches!(self, Self::LargeGrid | Self::Grid | Self::SmallGrid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageView {
    pub layout: Layout,
    pub sort: SortKey,
    pub descending: bool,
}

impl PageView {
    /// Order by `key`. Choosing the current key again turns the order around.
    pub fn sort_by(&mut self, key: SortKey) {
        self.descending = if self.sort == key {
            !self.descending
        } else {
            key.starts_descending()
        };
        self.sort = key;
    }
}

/// Views that differ from their defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Views(BTreeMap<ViewKind, PageView>);

impl Views {
    pub fn get(&self, kind: ViewKind) -> PageView {
        self.0
            .get(&kind)
            .copied()
            .unwrap_or_else(|| kind.default_view())
    }

    /// Remember a view, ignoring an order the page does not offer.
    pub fn set(&mut self, kind: ViewKind, mut view: PageView) {
        let default = kind.default_view();
        if !kind.sorts().contains(&view.sort) {
            view.sort = default.sort;
            view.descending = default.descending;
        }
        if view == default {
            self.0.remove(&kind);
        } else {
            self.0.insert(kind, view);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl<'de> Deserialize<'de> for Views {
    /// Skip entries this version does not know, so one of them cannot discard every preference.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = BTreeMap::<String, serde_json::Value>::deserialize(deserializer)?;
        let mut views = Self::default();
        for (kind, view) in raw {
            if let (Ok(kind), Ok(view)) = (
                serde_json::from_value(serde_json::Value::String(kind)),
                serde_json::from_value(view),
            ) {
                views.set(kind, view);
            }
        }
        Ok(views)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_offers_its_default_order() {
        for kind in ViewKind::ALL {
            let view = kind.default_view();
            if kind == ViewKind::Queue {
                assert!(kind.sorts().is_empty());
            } else {
                assert!(kind.sorts().contains(&view.sort), "{kind:?}");
            }
            for key in kind.sorts() {
                let (up, down) = key.directions();
                assert_ne!(up, down);
            }
        }
    }

    #[test]
    fn choosing_the_same_order_twice_turns_it_around() {
        let mut view = ViewKind::Songs.default_view();
        view.sort_by(SortKey::Plays);
        assert!(view.sort == SortKey::Plays && view.descending);
        view.sort_by(SortKey::Plays);
        assert!(!view.descending);
        view.sort_by(SortKey::Artist);
        assert!(!view.descending);
    }

    #[test]
    fn unknown_or_unsuitable_saved_views_are_ignored() {
        let views: Views = serde_json::from_str(
            r#"{"Albums":{"layout":"Compact","sort":"Year","descending":true},
                "Artists":{"layout":"Compact","sort":"Bitrate","descending":true},
                "Songs":{"layout":"Hologram","sort":"Title","descending":true},
                "Podcasts":{"layout":"List","sort":"Title","descending":false}}"#,
        )
        .unwrap();
        assert_eq!(views.get(ViewKind::Albums).sort, SortKey::Year);
        let artists = views.get(ViewKind::Artists);
        assert_eq!(artists.layout, Layout::Compact);
        assert_eq!(artists.sort, SortKey::Title);
        assert_eq!(views.get(ViewKind::Songs), ViewKind::Songs.default_view());
        let saved = serde_json::to_string(&views).unwrap();
        assert_eq!(serde_json::from_str::<Views>(&saved).unwrap(), views);
    }
}
