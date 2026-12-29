// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What went wrong with single files or folders the last time something was done with many.

/// Warnings are announced once, and stay on the Music folders page until they are dismissed there
/// or something else has its own.
#[derive(Default)]
pub(super) struct Warnings {
    list: Vec<String>,
    unread: bool,
}

impl Warnings {
    pub fn replace(&mut self, list: Vec<String>) {
        self.unread = !list.is_empty();
        self.list = list;
    }

    pub fn push(&mut self, warning: String) {
        self.list.push(warning);
        self.unread = true;
    }

    pub fn clear(&mut self) {
        self.replace(Vec::new());
    }

    /// They were seen, or the notice about them was dismissed.
    pub fn read(&mut self) {
        self.unread = false;
    }

    /// How many the notice should tell of.
    pub fn unread(&self) -> usize {
        if self.unread { self.list.len() } else { 0 }
    }

    pub fn all(&self) -> &[String] {
        &self.list
    }
}

#[cfg(test)]
mod tests {
    use super::Warnings;
    use core::prelude::v1::test;

    #[test]
    fn warnings_are_announced_until_they_were_read() {
        let mut warnings = Warnings::default();
        assert_eq!(warnings.unread(), 0);
        warnings.replace(vec!["One".into(), "Two".into()]);
        assert_eq!(warnings.unread(), 2);
        warnings.read();
        assert_eq!((warnings.unread(), warnings.all().len()), (0, 2));
        warnings.push("Three".into());
        assert_eq!(warnings.unread(), 3);
        warnings.replace(Vec::new());
        assert_eq!((warnings.unread(), warnings.all().len()), (0, 0));
    }
}
