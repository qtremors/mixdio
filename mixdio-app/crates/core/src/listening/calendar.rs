// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Days, months, and lengths of time in words.

/// A short age for a column, such as `5 h ago` or, further back, `Mar 2024`.
pub fn age_label(time: i64, now: i64) -> String {
    let seconds = (now - time).max(0);
    let days = seconds / 86_400;
    if seconds < 3600 {
        "Just now".into()
    } else if days == 0 {
        format!("{} h ago", seconds / 3600)
    } else if days < 14 {
        format!("{} ago", crate::model::count_label(days as usize, "day"))
    } else if days < 70 {
        format!("{} weeks ago", days / 7)
    } else {
        let (year, month, _) = civil_from_days(time.div_euclid(86_400));
        format!("{} {year}", month_name(month))
    }
}

pub(super) fn month_name(month: i64) -> &'static str {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    NAMES[(month - 1).rem_euclid(12) as usize]
}

pub(super) fn day_name(day: i64) -> String {
    let (year, month, date) = civil_from_days(day);
    format!("{date} {} {year}", month_name(month))
}

/// Year, month, and day of a day counted from 1970 in the proleptic Gregorian calendar.
pub(super) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    // Count from March so the leap day ends the year, in 400-year cycles of 146,097 days.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let date = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, date)
}

/// First day of a month. `month` may fall outside 1 to 12 to reach neighbouring years.
pub(super) fn month_start(year: i64, month: i64) -> i64 {
    let year = year + (month - 1).div_euclid(12);
    let month = (month - 1).rem_euclid(12) + 1;
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year.rem_euclid(400);
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// `3 h 12 min`, `45 min`, or `30 s`.
pub fn time_label(seconds: f64) -> String {
    let seconds = seconds.max(0.).round() as u64;
    match (seconds / 3600, seconds / 60 % 60) {
        (0, 0) => format!("{seconds} s"),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_stay_short_and_fall_back_to_the_month() {
        const DAY: i64 = 86_400;
        let now = 1_766_448_000; // 23 December 2025
        for (age, label) in [
            (-5, "Just now"),
            (30, "Just now"),
            (5 * 3600, "5 h ago"),
            (DAY, "1 day ago"),
            (13 * DAY, "13 days ago"),
            (15 * DAY, "2 weeks ago"),
            (100 * DAY, "Sep 2025"),
        ] {
            assert_eq!(super::age_label(now - age, now), label);
        }
    }

    #[test]
    fn calendar_conversions_round_trip() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(day_name(20_809), "22 Dec 2026");
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        for (year, month) in [(1970, 1), (2000, 2), (2024, 3), (2100, 12)] {
            assert_eq!(civil_from_days(month_start(year, month)), (year, month, 1));
        }
        assert_eq!(month_start(2026, -10), month_start(2025, 2));
        assert_eq!(month_start(2026, 13), month_start(2027, 1));
    }

    #[test]
    fn listening_time_is_readable() {
        assert_eq!(time_label(30.), "30 s");
        assert_eq!(time_label(45. * 60.), "45 min");
        assert_eq!(time_label(7_200.), "2 h");
        assert_eq!(time_label(11_520.), "3 h 12 min");
    }
}
