// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The search language: words, comparisons, alternatives, and orders.

mod order;
mod token;

use crate::{model::Song, text::Words};
use order::Order;
use std::sync::Arc;
use token::Token;

/// A day in seconds.
const DAY: i64 = 24 * 60 * 60;

/// A query parsed once and evaluated against many songs.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// Every group must match; a group matches when any of its terms does.
    groups: Vec<Vec<Term>>,
    order: Option<(Order, bool)>,
    limit: Option<usize>,
    now: i64,
}

#[derive(Clone, Debug)]
struct Term {
    token: Token,
    excluded: bool,
}

impl Query {
    pub fn parse(query: &str) -> Self {
        Self::parse_at(query, crate::model::now())
    }

    /// Parse with a fixed current time, which ages and the daily random order depend on.
    pub fn parse_at(query: &str, now: i64) -> Self {
        let mut parsed = Self {
            now,
            ..Self::default()
        };
        let mut joined = false;
        for raw in split_tokens(query) {
            if !raw.quoted {
                if raw.text == "OR" {
                    joined = !parsed.groups.is_empty();
                    continue;
                }
                if parsed.parse_directive(&raw.text) {
                    continue;
                }
            }
            let excluded = !raw.quoted && raw.text.len() > 1 && raw.text.starts_with('-');
            let term = Term {
                token: if raw.quoted {
                    Token::Words(Words::new(&raw.text))
                } else {
                    Token::parse(&raw.text[usize::from(excluded)..])
                },
                excluded,
            };
            match parsed.groups.last_mut() {
                Some(group) if joined => group.push(term),
                _ => parsed.groups.push(vec![term]),
            }
            joined = false;
        }
        parsed
    }

    /// Read `sort:` and `limit:`, which shape the result instead of filtering it.
    fn parse_directive(&mut self, token: &str) -> bool {
        let lower = token.to_lowercase();
        if let Some(limit) = lower.strip_prefix("limit:") {
            let Ok(limit) = limit.parse() else {
                return false;
            };
            self.limit = Some(limit);
            return true;
        }
        let Some(order) = lower.strip_prefix("sort:") else {
            return false;
        };
        let (order, reversed) = match order.strip_prefix('-') {
            Some(order) => (order, true),
            None => (order, false),
        };
        let Some(order) = Order::named(order) else {
            return false;
        };
        self.order = Some((order, reversed));
        true
    }

    pub fn matches(&self, song: &Song) -> bool {
        self.groups.iter().all(|group| {
            group
                .iter()
                .any(|term| term.token.matches(song, self.now) != term.excluded)
        })
    }

    /// Whether every term is a rule, with no plain search words.
    pub fn is_structured(&self) -> bool {
        self.groups
            .iter()
            .flatten()
            .all(|term| !matches!(term.token, Token::Words(_)))
    }

    /// Whether any term is a rule.
    pub fn has_rules(&self) -> bool {
        self.groups
            .iter()
            .flatten()
            .any(|term| !matches!(term.token, Token::Words(_)))
    }

    /// Number of tracks `select` would return.
    pub fn count(&self, songs: &[Arc<Song>]) -> usize {
        let matching = songs.iter().filter(|song| self.matches(song)).count();
        self.limit.map_or(matching, |limit| matching.min(limit))
    }

    /// Whether the query chooses its own order, which replaces the one picked for the page.
    pub fn is_ordered(&self) -> bool {
        self.order.is_some()
    }

    /// Matching songs in the query's order, up to its limit.
    pub fn select(&self, songs: &[Arc<Song>]) -> Vec<Arc<Song>> {
        let mut selected: Vec<_> = songs.iter().filter(|s| self.matches(s)).cloned().collect();
        if let Some((order, reversed)) = self.order {
            order.sort(&mut selected, self.now);
            if reversed {
                selected.reverse();
            }
        }
        if let Some(limit) = self.limit {
            selected.truncate(limit);
        }
        selected
    }
}

#[derive(Default)]
struct RawToken {
    text: String,
    /// Starts with a quote, so it is plain text rather than an operator.
    quoted: bool,
}

fn split_tokens(input: &str) -> Vec<RawToken> {
    let mut tokens = Vec::new();
    let mut current = RawToken::default();
    let mut in_quotes = false;
    for ch in input.chars() {
        if ch == '"' {
            if current.text.is_empty() {
                current.quoted = !in_quotes;
            }
            in_quotes = !in_quotes;
        } else if ch.is_whitespace() && !in_quotes {
            let token = std::mem::take(&mut current);
            if !token.text.is_empty() {
                tokens.push(token);
            }
        } else {
            current.text.push(ch);
        }
    }
    if !current.text.is_empty() {
        tokens.push(current);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::{super::*, *};
    use crate::model::TrackDetails;

    #[test]
    fn evaluates_audiophile_smart_queries() {
        let mut flac = Song {
            title: "Kind of Blue".into(),
            artist: "Miles Davis; John Coltrane".into(),
            year: Some(1959),
            favorite: true,
            details: TrackDetails {
                format: "FLAC".into(),
                sample_rate: Some(96_000),
                bit_depth: Some(24),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(matches_query(
            &flac,
            "hires:true format:flac rate>=96000 bits>=24"
        ));
        assert!(matches_query(
            &flac,
            "lossless:true rg:missing favorite:true"
        ));
        assert!(!matches_query(&flac, "rg:present"));
        flac.details
            .tags
            .insert("ReplayGain track".into(), "-6.50 dB".into());
        assert!(matches_query(
            &flac,
            "rg:present artist:\"Miles Davis\" year<=1960"
        ));
    }

    const NOW: i64 = 1_000 * DAY;

    fn library() -> Vec<Arc<Song>> {
        [
            (1, "Blue Train", "Jazz", 1957, 9, Some(NOW - 90 * DAY), 640.),
            (2, "Hoochie Man", "Blues", 1954, 2, Some(NOW - DAY), 170.),
            (3, "Blue Monday", "Electronic", 1983, 0, None, 450.),
            (
                4,
                "Live Cut",
                "Jazz; Live",
                1964,
                5,
                Some(NOW - 10 * DAY),
                900.,
            ),
        ]
        .into_iter()
        .map(|(id, title, genre, year, plays, played, duration)| {
            Arc::new(Song {
                id,
                title: title.into(),
                genre: genre.into(),
                year: Some(year),
                play_count: plays,
                last_played: played,
                duration,
                added_at: NOW - id * 10 * DAY,
                path: format!("/music/{genre}/{id}.flac").into(),
                ..Default::default()
            })
        })
        .collect()
    }

    fn select(query: &str) -> Vec<i64> {
        Query::parse_at(query, NOW)
            .select(&library())
            .iter()
            .map(|song| song.id)
            .collect()
    }

    #[test]
    fn alternatives_bind_tighter_than_spaces_and_terms_can_be_excluded() {
        assert_eq!(select("genre:jazz OR genre:blues"), [1, 2, 4]);
        assert_eq!(select("genre:jazz OR genre:blues year<1960"), [1, 2]);
        assert_eq!(select("genre:jazz -genre:live"), [1]);
        assert_eq!(select("blue -monday"), [1, 2]);
        assert_eq!(select("genre:blues OR -plays>0"), [2, 3]);
        // Operators with nothing to act on, and quoted operators, do no harm.
        assert_eq!(select("OR blue OR"), [1, 2, 3]);
        assert_eq!(select("\"OR\""), Vec::<i64>::new());
        assert_eq!(select("\"-monday\""), Vec::<i64>::new());
        assert_eq!(select(""), [1, 2, 3, 4]);
    }

    #[test]
    fn ages_and_lengths_accept_units() {
        assert_eq!(select("added<21d"), [1, 2]);
        assert_eq!(select("added>=1m"), [3, 4]);
        assert_eq!(select("lastplayed<2w"), [2, 4]);
        assert_eq!(select("lastplayed>60d"), [1, 3]);
        assert_eq!(select("duration>10m"), [1, 4]);
        assert_eq!(select("duration<=2:50"), [2]);
        assert_eq!(select("cover:missing folder:electronic"), [3]);
        // Unreadable values are searched for as text instead of matching everything.
        assert_eq!(select("added<soon"), Vec::<i64>::new());
        assert_eq!(select("duration>99999999h"), Vec::<i64>::new());
    }

    #[test]
    fn results_can_be_ordered_and_limited() {
        assert_eq!(select("sort:plays limit:2"), [1, 4]);
        assert_eq!(select("sort:-plays"), [3, 2, 4, 1]);
        assert_eq!(select("sort:title"), [3, 1, 2, 4]);
        assert_eq!(select("sort:added"), [1, 2, 3, 4]);
        assert_eq!(select("sort:lastplayed -unplayed:true"), [2, 4, 1]);
        assert_eq!(select("limit:0"), Vec::<i64>::new());
        assert!(Query::parse("sort:year").is_ordered());
        assert!(!Query::parse("limit:5").is_ordered());
        // Misspelled directives stay visible as an empty result.
        assert_eq!(select("sort:loudness"), Vec::<i64>::new());
    }

    #[test]
    fn random_order_holds_for_a_day_and_built_in_mixes_parse() {
        let songs: Vec<_> = (0..200)
            .map(|id| {
                Arc::new(Song {
                    id,
                    duration: 200.,
                    ..Default::default()
                })
            })
            .collect();
        let order = |now| -> Vec<i64> {
            let query = Query::parse_at("sort:random limit:50", now);
            query.select(&songs).iter().map(|song| song.id).collect()
        };
        assert_eq!(order(NOW), order(NOW + DAY - 1));
        assert_ne!(order(NOW), order(NOW + DAY));
        assert_eq!(order(NOW).len(), 50);
        for mix in builtin_smart_playlists() {
            assert!(!Query::parse(&mix.query).groups.is_empty(), "{}", mix.name);
        }
        assert_eq!(
            select("favorite:true OR plays>=5 lastplayed>60d sort:lastplayed"),
            [1]
        );
    }
}
