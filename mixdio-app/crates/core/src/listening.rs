// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Local listening history: what counts as a play, and reports over a period of time.
//!
//! Everything here stays in the library database. Nothing is sent anywhere.

mod calendar;
mod tracker;

use crate::drawing::Drawing;
use crate::library::Library;
use anyhow::Result;
use calendar::{civil_from_days, day_name, month_name, month_start};
use rusqlite::params;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
};

pub use calendar::{age_label, time_label};
pub use tracker::{Listen, Tracker};

/// How many tracks, artists, and albums a report names.
const RANKED: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    Week,
    #[default]
    Month,
    Year,
    AllTime,
}

impl Period {
    pub const ALL: [Self; 4] = [Self::Week, Self::Month, Self::Year, Self::AllTime];

    pub fn label(self) -> &'static str {
        match self {
            Self::Week => "7 days",
            Self::Month => "30 days",
            Self::Year => "12 months",
            Self::AllTime => "All time",
        }
    }

    /// First local day of the period ending today, as days since 1970.
    fn first_day(self, today: i64) -> Option<i64> {
        match self {
            Self::Week => Some(today - 6),
            Self::Month => Some(today - 29),
            Self::Year => {
                let (year, month, _) = civil_from_days(today);
                Some(month_start(year, month - 11))
            }
            Self::AllTime => None,
        }
    }
}

/// One bar of the activity chart.
#[derive(Clone, Debug, PartialEq)]
pub struct Bucket {
    /// Short axis label, such as `12` or `Mar`.
    pub label: String,
    /// Full label, such as `12 Mar 2026`.
    pub name: String,
    pub seconds: f64,
    pub plays: usize,
}

/// A ranked track, artist, or album.
#[derive(Clone, Debug, PartialEq)]
pub struct Ranked {
    pub title: String,
    pub subtitle: String,
    pub cover: Option<PathBuf>,
    pub plays: usize,
    pub seconds: f64,
    /// The track, when it is still in the library.
    pub song_id: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub period: Period,
    pub seconds: f64,
    /// Listening time of the equally long period before this one, when there was any.
    pub previous_seconds: Option<f64>,
    pub plays: usize,
    /// Tracks left before they counted as played.
    pub skips: usize,
    pub tracks: usize,
    pub artists: usize,
    pub buckets: Vec<Bucket>,
    /// Seconds heard in each hour of the day.
    pub hours: Vec<f64>,
    pub top_tracks: Vec<Ranked>,
    pub top_artists: Vec<Ranked>,
    pub top_albums: Vec<Ranked>,
    /// Consecutive days with music up to today or yesterday, over the whole history.
    pub streak: usize,
    pub longest_streak: usize,
    /// Local date of the first remembered listen.
    pub since: Option<String>,
}

impl Report {
    pub fn is_empty(&self) -> bool {
        self.plays == 0 && self.skips == 0
    }

    /// Hour of the day with the most listening.
    pub fn favorite_hour(&self) -> Option<usize> {
        (0..self.hours.len())
            .max_by(|a, b| {
                self.hours[*a]
                    .total_cmp(&self.hours[*b])
                    // Prefer the earlier hour on a tie.
                    .then(b.cmp(a))
            })
            .filter(|hour| self.hours[*hour] > 0.)
    }
}

/// A listen joined with the track's current tags, falling back to those saved with it.
struct Heard {
    day: i64,
    hour: usize,
    seconds: f64,
    counted: bool,
    song_id: Option<i64>,
    title: String,
    artist: String,
    album: String,
    album_artist: String,
    cover: Option<PathBuf>,
}

#[derive(Default)]
struct Total {
    plays: usize,
    seconds: f64,
    cover: Option<PathBuf>,
    song_id: Option<i64>,
}

impl Total {
    fn add(&mut self, heard: &Heard) {
        self.plays += usize::from(heard.counted);
        self.seconds += heard.seconds;
        if self.cover.is_none() {
            // An album without a picture shows the one drawn for it.
            let drawn = || Drawing::for_album(&heard.album_artist, &heard.album).path();
            self.cover = heard.cover.clone().or_else(|| Some(drawn()));
        }
        self.song_id = self.song_id.or(heard.song_id);
    }
}

fn rank<K>(
    totals: HashMap<K, Total>,
    describe: impl Fn(&K, &Total) -> (String, String),
) -> Vec<Ranked> {
    let mut ranked: Vec<_> = totals
        .into_iter()
        .filter(|(_, total)| total.plays > 0)
        .map(|(key, total)| {
            let (title, subtitle) = describe(&key, &total);
            Ranked {
                title,
                subtitle,
                cover: total.cover,
                plays: total.plays,
                seconds: total.seconds,
                song_id: total.song_id,
            }
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.plays
            .cmp(&a.plays)
            .then(b.seconds.total_cmp(&a.seconds))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.subtitle.cmp(&b.subtitle))
    });
    ranked.truncate(RANKED);
    ranked
}

/// Reasonable Unix timestamp bounds (1970-01-01 through 2100-12-31 UTC) so corrupted dates
/// never produce SQLite NULL julian days or runaway calendar loops.
pub(crate) const MIN_VALID_TIMESTAMP: i64 = 0;
pub(crate) const MAX_VALID_TIMESTAMP: i64 = 4_133_980_799;
const MIN_VALID_DAY: i64 = 0;
const MAX_VALID_DAY: i64 = 47_846;

pub(crate) fn is_valid_timestamp(timestamp: i64) -> bool {
    (MIN_VALID_TIMESTAMP..=MAX_VALID_TIMESTAMP).contains(&timestamp)
}

impl Library {
    /// Remember a listen. Tags are saved with it so the history outlives removed files.
    pub fn add_listen(&mut self, listen: &Listen) -> Result<()> {
        if !is_valid_timestamp(listen.started_at)
            || !listen.seconds.is_finite()
            || listen.seconds < 0.
        {
            return Ok(());
        }
        self.connection.execute(
            "INSERT INTO listens(song_id,title,artist,album,album_artist,started_at,seconds,counted)
             SELECT id,title,artist,album,album_artist,?2,?3,?4 FROM songs WHERE id=?1",
            params![
                listen.song_id,
                listen.started_at,
                listen.seconds,
                listen.counted
            ],
        )?;
        Ok(())
    }

    /// Forget all listening: the history itself, play counts, and recently played tracks.
    pub fn clear_listening(&mut self) -> Result<()> {
        let tx = self.connection.transaction()?;
        tx.execute_batch("DELETE FROM listens; UPDATE songs SET play_count=0,last_played=NULL;")?;
        tx.commit()?;
        Ok(())
    }

    /// Summarize listening during a period ending at `now`, using local calendar days.
    pub fn listening_report(&self, period: Period, now: i64) -> Result<Report> {
        let now = now.clamp(MIN_VALID_TIMESTAMP, MAX_VALID_TIMESTAMP);
        let today: i64 = self.connection.query_row(
            "SELECT CAST(julianday(date(?,'unixepoch','localtime'))-2440587.5 AS INTEGER)",
            [now],
            |row| row.get(0),
        )?;
        let first_day: Option<i64> = self
            .connection
            .query_row(
                "SELECT CAST(julianday(date(MIN(started_at),'unixepoch','localtime'))-2440587.5 AS INTEGER)
                 FROM listens
                 WHERE started_at BETWEEN ?1 AND ?2",
                params![MIN_VALID_TIMESTAMP, now],
                |row| row.get::<_, Option<i64>>(0),
            )?
            .filter(|day| (MIN_VALID_DAY..=MAX_VALID_DAY).contains(day));

        let mut days_stmt = self.connection.prepare(
            "SELECT DISTINCT CAST(julianday(date(started_at,'unixepoch','localtime'))-2440587.5 AS INTEGER)
             FROM listens
             WHERE counted != 0
               AND started_at BETWEEN ?1 AND ?2
               AND julianday(date(started_at,'unixepoch','localtime')) IS NOT NULL",
        )?;
        let counted_days: HashSet<i64> = days_stmt
            .query_map(params![MIN_VALID_TIMESTAMP, now], |row| {
                row.get::<_, Option<i64>>(0)
            })?
            .filter_map(|row| row.ok().flatten())
            .filter(|day| (MIN_VALID_DAY..=MAX_VALID_DAY).contains(day))
            .collect();

        // Filter bounded periods in SQL (with a 2-day timezone margin) so 7-day / 30-day / 12-month
        // reports do not scan and join the entire lifetime listening table.
        let min_ts = match period.first_day(today) {
            Some(start) => {
                let length = (today - start + 1).max(1);
                let window_start_day = start.saturating_sub(length).saturating_sub(2);
                window_start_day
                    .saturating_mul(86_400)
                    .max(MIN_VALID_TIMESTAMP)
            }
            None => MIN_VALID_TIMESTAMP,
        };

        let mut statement = self.connection.prepare(
            "SELECT CAST(julianday(date(l.started_at,'unixepoch','localtime'))-2440587.5 AS INTEGER),
                    CAST(strftime('%H',l.started_at,'unixepoch','localtime') AS INTEGER),
                    l.seconds,l.counted,s.id,
                    COALESCE(s.title,l.title),COALESCE(s.artist,l.artist),
                    COALESCE(s.album,l.album),COALESCE(s.album_artist,l.album_artist),s.cover
             FROM listens l LEFT JOIN songs s ON s.id=l.song_id
             WHERE l.started_at BETWEEN ?1 AND ?2
               AND julianday(date(l.started_at,'unixepoch','localtime')) IS NOT NULL",
        )?;
        let window = statement
            .query_map(params![min_ts, now], |row| {
                let day: Option<i64> = row.get(0)?;
                let hour: Option<i64> = row.get(1)?;
                let seconds: f64 = row.get(2)?;
                Ok(day.zip(hour).and_then(|(day, hour)| {
                    if !(MIN_VALID_DAY..=MAX_VALID_DAY).contains(&day)
                        || !seconds.is_finite()
                        || seconds < 0.
                    {
                        return None;
                    }
                    Some(Heard {
                        day,
                        hour: hour.clamp(0, 23) as usize,
                        seconds,
                        counted: row.get(3).ok()?,
                        song_id: row.get(4).ok()?,
                        title: row.get(5).ok()?,
                        artist: row.get(6).ok()?,
                        album: row.get(7).ok()?,
                        album_artist: row.get(8).ok()?,
                        cover: row
                            .get::<_, Option<String>>(9)
                            .ok()?
                            .map(|path| crate::library::decode_path(&path)),
                    })
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        Ok(summarize(&window, &counted_days, first_day, period, today))
    }
}

fn summarize(
    window: &[Heard],
    counted_days: &HashSet<i64>,
    first_day: Option<i64>,
    period: Period,
    today: i64,
) -> Report {
    let mut report = Report {
        period,
        hours: vec![0.; 24],
        ..Default::default()
    };
    (report.streak, report.longest_streak) = streaks(counted_days, today);
    let Some(first) = first_day.or_else(|| window.iter().map(|heard| heard.day).min()) else {
        return report;
    };
    report.since = Some(day_name(first));
    let start = period.first_day(today).unwrap_or(first);
    if period != Period::AllTime {
        let length = today - start + 1;
        let previous: f64 = window
            .iter()
            .filter(|heard| (start - length..start).contains(&heard.day))
            .map(|heard| heard.seconds)
            .sum();
        report.previous_seconds = (previous > 0.).then_some(previous);
    }

    let mut buckets = Buckets::new(period, start, today);
    let mut tracks: HashMap<(&str, &str), Total> = HashMap::new();
    let mut albums: HashMap<(&str, &str), Total> = HashMap::new();
    // Artists are credited individually and matched without regard to case.
    let mut artists: HashMap<String, (String, Total)> = HashMap::new();
    for heard in window.iter().filter(|heard| heard.day >= start) {
        report.seconds += heard.seconds;
        report.plays += usize::from(heard.counted);
        report.skips += usize::from(!heard.counted);
        report.hours[heard.hour] += heard.seconds;
        buckets.add(heard);
        tracks
            .entry((&heard.title, &heard.artist))
            .or_default()
            .add(heard);
        if heard.album != "Unknown Album" {
            albums
                .entry((&heard.album, &heard.album_artist))
                .or_default()
                .add(heard);
        }
        for artist in crate::model::split_multi_value(&heard.artist) {
            if artist != "Unknown Artist" {
                artists
                    .entry(artist.to_lowercase())
                    .or_insert_with(|| (artist, Total::default()))
                    .1
                    .add(heard);
            }
        }
    }
    report.tracks = tracks.values().filter(|total| total.plays > 0).count();
    report.artists = artists
        .values()
        .filter(|(_, total)| total.plays > 0)
        .count();
    report.buckets = buckets.finish();
    report.top_tracks = rank(tracks, |(title, artist), _| {
        ((*title).to_owned(), (*artist).to_owned())
    });
    report.top_albums = rank(albums, |(album, artist), _| {
        ((*album).to_owned(), (*artist).to_owned())
    });
    report.top_artists = rank(
        artists.into_values().collect::<HashMap<String, Total>>(),
        |artist, total| (artist.clone(), time_label(total.seconds)),
    );
    report
}

/// Current and longest runs of consecutive days. Today may still be silent.
fn streaks(days: &HashSet<i64>, today: i64) -> (usize, usize) {
    let run = |mut day: i64| {
        let mut length = 0;
        while days.contains(&day) {
            length += 1;
            day -= 1;
        }
        length
    };
    let current = run(today).max(run(today - 1));
    let longest = days
        .iter()
        .filter(|day| !days.contains(&(**day + 1)))
        .map(|day| run(*day))
        .max()
        .unwrap_or(0);
    (current, longest)
}

/// Chart bars covering the whole period, including silent ones.
struct Buckets {
    unit: Unit,
    bars: BTreeMap<i64, Bucket>,
}

#[derive(Clone, Copy)]
enum Unit {
    Day,
    Month,
    Year,
}

impl Buckets {
    fn new(period: Period, start: i64, today: i64) -> Self {
        let today = today.clamp(MIN_VALID_DAY, MAX_VALID_DAY);
        let start = start.clamp(MIN_VALID_DAY, today);
        let unit = match period {
            Period::Week | Period::Month => Unit::Day,
            Period::Year => Unit::Month,
            Period::AllTime => match today - start {
                ..=31 => Unit::Day,
                32..=730 => Unit::Month,
                _ => Unit::Year,
            },
        };
        let mut bars = BTreeMap::new();
        match unit {
            Unit::Day => {
                // Clamp day-level span defensively so no malformed range can iterate unboundedly.
                let first = start.max(today - 365);
                for day in first..=today {
                    let (_, _, date) = civil_from_days(day);
                    bars.insert(
                        day,
                        Bucket {
                            label: date.to_string(),
                            name: day_name(day),
                            seconds: 0.,
                            plays: 0,
                        },
                    );
                }
            }
            Unit::Month => {
                let (start_year, start_month, _) = civil_from_days(start);
                let (end_year, end_month, _) = civil_from_days(today);
                let first_key = start_year * 12 + start_month;
                let last_key = end_year * 12 + end_month;
                for key in first_key..=last_key {
                    let year = (key - 1).div_euclid(12);
                    let month = (key - 1).rem_euclid(12) + 1;
                    let month_label = month_name(month);
                    bars.insert(
                        key,
                        Bucket {
                            label: month_label.to_owned(),
                            name: format!("{month_label} {year}"),
                            seconds: 0.,
                            plays: 0,
                        },
                    );
                }
            }
            Unit::Year => {
                let (start_year, _, _) = civil_from_days(start);
                let (end_year, _, _) = civil_from_days(today);
                for year in start_year..=end_year {
                    bars.insert(
                        year,
                        Bucket {
                            label: year.to_string(),
                            name: year.to_string(),
                            seconds: 0.,
                            plays: 0,
                        },
                    );
                }
            }
        }
        Self { unit, bars }
    }

    fn add(&mut self, heard: &Heard) {
        if let Some(bar) = self.bars.get_mut(&self.unit.key(heard.day)) {
            bar.seconds += heard.seconds;
            bar.plays += usize::from(heard.counted);
        }
    }

    fn finish(self) -> Vec<Bucket> {
        self.bars.into_values().collect()
    }
}

impl Unit {
    fn key(self, day: i64) -> i64 {
        let (year, month, _) = civil_from_days(day);
        match self {
            Self::Day => day,
            Self::Month => year * 12 + month,
            Self::Year => year,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaks_survive_a_silent_morning() {
        let days = HashSet::from([10, 11, 12, 20, 21]);
        assert_eq!(streaks(&days, 21), (2, 3));
        assert_eq!(streaks(&days, 22), (2, 3));
        assert_eq!(streaks(&days, 23), (0, 3));
        assert_eq!(streaks(&HashSet::new(), 5), (0, 0));
    }
}
