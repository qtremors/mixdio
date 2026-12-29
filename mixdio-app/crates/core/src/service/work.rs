// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Going through many music files: how far it is, what went wrong, and what it came to.

use super::LibraryEvent as Event;
use crate::{
    model::{count_label, warning_suffix},
    trash,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const MAX_WARNINGS: usize = 100;
/// Least time between two reports. More often than this, nobody can read them.
const REPORT_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Loudness,
    Tags,
    Discarding,
}

/// How far the work on many files is.
#[derive(Clone, Debug)]
pub struct FileProgress {
    pub task: Task,
    pub done: usize,
    pub total: usize,
    /// Name of the file at hand.
    pub current: String,
}

pub(super) struct Tally {
    task: Task,
    pub done: usize,
    total: usize,
    pub updated: usize,
    warnings: Vec<String>,
    unnamed: usize,
    next_report: Instant,
}

impl Tally {
    pub fn new(task: Task, total: usize) -> Self {
        Self {
            task,
            done: 0,
            total,
            updated: 0,
            warnings: Vec::new(),
            unnamed: 0,
            next_report: Instant::now(),
        }
    }

    pub fn warn(&mut self, warning: String) {
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(warning);
        } else {
            self.unnamed += 1;
        }
    }

    /// How far it is, unless that was told a moment ago.
    pub fn report(&mut self, file: &Path) -> Option<Event> {
        let now = Instant::now();
        if now < self.next_report {
            return None;
        }
        self.next_report = now + REPORT_INTERVAL;
        let name = file.file_name().unwrap_or_default();
        Some(Event::FileProgress(FileProgress {
            task: self.task,
            done: self.done,
            total: self.total,
            current: name.to_string_lossy().into_owned(),
        }))
    }

    pub fn finish(mut self, cancelled: bool) -> Event {
        let problems = warning_suffix(self.warnings.len() + self.unnamed);
        if self.unnamed > 0 {
            self.warnings.push(format!("... and {} more", self.unnamed));
        }
        let updated = count_label(self.updated, "file");
        let message = match (self.task, cancelled) {
            (Task::Loudness, false) => format!("Loudness of {updated} saved{problems}."),
            (Task::Loudness, true) => {
                format!("Measuring cancelled. Loudness of {updated} saved{problems}.")
            }
            (Task::Tags, false) => format!("Saved tags to {updated}{problems}."),
            (Task::Tags, true) => {
                format!("Saving tags cancelled after {updated}{problems}.")
            }
            (Task::Discarding, false) => {
                format!("Moved {updated} to the {}{problems}.", trash::NAME)
            }
            (Task::Discarding, true) => {
                format!(
                    "Cancelled. Moved {updated} to the {}{problems}.",
                    trash::NAME
                )
            }
        };
        Event::OperationFinished {
            message,
            warnings: self.warnings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_is_counted_but_not_every_one_is_named() {
        let mut tally = Tally::new(Task::Tags, 200);
        tally.updated = 1;
        for number in 0..MAX_WARNINGS + 5 {
            tally.warn(format!("Problem {number}"));
        }
        let Event::OperationFinished { message, warnings } = tally.finish(false) else {
            panic!("not finished")
        };
        assert_eq!(message, "Saved tags to 1 file, 105 warnings.");
        assert_eq!(warnings.len(), MAX_WARNINGS + 1);
        assert_eq!(warnings.last().unwrap(), "... and 5 more");
    }

    #[test]
    fn progress_is_not_told_for_each_of_many_quick_files() {
        let mut tally = Tally::new(Task::Tags, 2);
        assert!(tally.report(Path::new("a.flac")).is_some());
        assert!(tally.report(Path::new("b.flac")).is_none());
    }
}
