// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Typing goes to the next entry of a list that starts with what is typed.

use super::*;
use mixdio_core::text::fold;

/// Letters typed within this time of each other belong together.
const PAUSE: Duration = Duration::from_millis(1000);

#[derive(Default)]
pub(super) struct Typed {
    text: String,
    at: Option<Instant>,
}

impl Typed {
    fn is_recent(&self) -> bool {
        self.at.is_some_and(|at| at.elapsed() < PAUSE)
    }

    fn add(&mut self, letters: &str) {
        if !self.is_recent() {
            self.text.clear();
        }
        self.text.push_str(&fold(letters));
        self.at = Some(Instant::now());
    }
}

/// The entry to go to from the current one. Longer text may keep the entry it already is on,
/// while a single letter, also when repeated, goes on to the next.
fn find(names: &[&str], from: Option<usize>, typed: &str) -> Option<usize> {
    let mut letters = typed.chars();
    let first = letters.next()?;
    let repeated = letters.all(|letter| letter == first);
    let search = |text: &str, start: usize| {
        (0..names.len())
            .map(|step| (start + step) % names.len())
            .find(|index| fold(names[*index].trim_start()).starts_with(text))
    };
    let here = from.unwrap_or(0);
    let next = from.map_or(0, |from| from + 1);
    if repeated {
        // Something may really start with a doubled letter, such as "Aaron".
        let doubled = (typed.len() > first.len_utf8())
            .then(|| search(typed, here))
            .flatten();
        doubled.or_else(|| search(first.encode_utf8(&mut [0; 4]), next))
    } else {
        search(typed, here)
    }
}

impl MusicApp {
    /// Take in a key that was pressed while a list has the focus. Returns whether it was used.
    pub(in crate::ui) fn type_ahead(
        &mut self,
        key: &Keystroke,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = key.modifiers;
        let Some(letters) = key.key_char.as_deref() else {
            return false;
        };
        if modifiers.control
            || modifiers.alt
            || modifiers.platform
            || letters.chars().any(char::is_control)
            // A space belongs to a title only once that has begun.
            || (letters.trim().is_empty() && !self.typed.is_recent())
            || self.view_kind().is_none()
            || self.immersive
        {
            return false;
        }
        self.typed.add(letters);
        let sort = self.view().sort;
        let names: Vec<&str> = self
            .listed()
            .iter()
            .map(|row| match row {
                Row::Song { song, .. } => match sort {
                    SortKey::Artist => &song.artist,
                    SortKey::AlbumArtist => &song.album_artist,
                    SortKey::Album => &song.album,
                    SortKey::Genre => &song.genre,
                    _ => &song.title,
                },
                Row::Group {
                    page: Page::Album(_, artist),
                    ..
                } if sort == SortKey::Artist => artist,
                Row::Group { title, .. } => title,
                Row::Heading(_) => "",
            })
            .collect();
        if let Some(index) = find(&names, self.selection.cursor(), &self.typed.text) {
            self.go_to_entry(index, window);
            cx.notify();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::find;

    const NAMES: [&str; 6] = ["Aaron", "Abbey Road", "Älskar", "Blue", "blue train", "Zoo"];

    #[test]
    fn a_letter_goes_through_everything_that_starts_with_it() {
        assert_eq!(find(&NAMES, None, "a"), Some(0));
        assert_eq!(find(&NAMES, Some(0), "a"), Some(1));
        assert_eq!(find(&NAMES, Some(1), "a"), Some(2));
        assert_eq!(find(&NAMES, Some(2), "a"), Some(0));
        assert_eq!(find(&NAMES, Some(3), "bb"), Some(4));
        assert_eq!(find(&NAMES, Some(5), "z"), Some(5));
    }

    #[test]
    fn more_letters_narrow_it_down_from_where_the_list_is() {
        assert_eq!(find(&NAMES, Some(3), "bl"), Some(3));
        assert_eq!(find(&NAMES, Some(3), "blue "), Some(4));
        assert_eq!(find(&NAMES, Some(5), "aa"), Some(0));
        assert_eq!(find(&NAMES, Some(3), "x"), None);
        assert_eq!(find(&[], None, "a"), None);
    }
}
