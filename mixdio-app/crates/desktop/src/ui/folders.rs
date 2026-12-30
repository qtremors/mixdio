// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Adding, moving, and scanning music folders, and what the forms for that hold.

use super::*;
use std::{collections::HashSet, path::Path};

/// Longest duration that short tracks can be hidden below, a day.
const LONGEST_MINIMUM: u32 = 86_400;

pub(super) struct Folders {
    /// Where a folder to add is typed.
    pub path: Entity<InputState>,
    /// Where the new place of a folder is typed.
    pub new_place: Entity<InputState>,
    /// Tracks shorter than this many seconds are hidden.
    pub minimum: Entity<InputState>,
    /// What is wrong with the folder that was typed.
    pub refused: Option<String>,
    pub picking: bool,
    /// Folders that cannot be found at the moment.
    pub missing: HashSet<PathBuf>,
    /// A typed folder is with the library, which has not said yet whether it takes it.
    asked: bool,
}

impl Folders {
    pub fn new(window: &mut Window, cx: &mut Context<MusicApp>) -> Self {
        let mut field =
            |hint: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        Self {
            path: field("Folder path, e.g. C:\\Music or /home/you/Music"),
            new_place: field("New folder path, e.g. C:\\Music or /home/you/Music"),
            minimum: field("Seconds"),
            refused: None,
            picking: false,
            missing: HashSet::new(),
            asked: false,
        }
    }
}

/// Understand a folder as people type and paste it: in quotes, as Windows copies paths, or
/// starting from the home folder.
fn folder_in(text: &str, home: Option<&Path>) -> Result<PathBuf, &'static str> {
    let text = text.trim();
    let text = text
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(text)
        .trim();
    if text.is_empty() {
        return Err("Enter the path of a folder.");
    }
    let from_home = text
        .strip_prefix('~')
        .filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
    let path = match (from_home, home) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(text),
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err("Enter the whole path, starting with the drive or /.")
    }
}

/// Understand a folder that was typed on this computer.
pub(super) fn typed_folder(text: &str) -> Result<PathBuf, &'static str> {
    folder_in(text, std::env::home_dir().as_deref())
}

impl MusicApp {
    pub(in crate::ui) fn folder_inputs(
        folders: &Folders,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 3] {
        [
            cx.subscribe_in(&folders.path, window, |this, _, event, _, cx| {
                this.folder_typed(event, Self::submit_folder, cx);
            }),
            cx.subscribe_in(&folders.new_place, window, |this, _, event, _, cx| {
                this.folder_typed(event, Self::submit_new_place, cx);
            }),
            cx.subscribe_in(&folders.minimum, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply_minimum_duration(cx);
                }
            }),
        ]
    }

    fn folder_typed(
        &mut self,
        event: &InputEvent,
        submit: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => submit(self, cx),
            InputEvent::Change => {
                self.folders.refused = None;
                cx.notify();
            }
            _ => {}
        }
    }

    pub(in crate::ui) fn start_scan(&mut self) {
        self.change_folders(LibraryCommand::Scan);
    }

    pub(in crate::ui) fn add_folder(&mut self, folder: PathBuf) {
        self.change_folders(LibraryCommand::AddFolderAndScan(folder));
    }

    /// Commands that end in a scan. There is one at a time.
    fn change_folders(&mut self, command: LibraryCommand) {
        if self.scanning {
            return;
        }
        self.library.cancel.store(false, Ordering::Relaxed);
        self.scan_progress = Default::default();
        self.scanning = true;
        self.send_library(command);
    }

    pub(in crate::ui) fn pick_folder(&mut self) {
        if self.scanning || self.picking_file {
            return;
        }
        self.folders.picking = true;
        self.pick_file(file_tasks::FileTask::AddFolder);
    }

    /// Send a typed folder to the library, or say what is wrong with it. The text stays until the
    /// library takes it.
    fn submit_typed(
        &mut self,
        text: &str,
        command: impl FnOnce(PathBuf) -> LibraryCommand,
        cx: &mut Context<Self>,
    ) {
        if self.scanning {
            return;
        }
        match typed_folder(text) {
            Ok(folder) => {
                self.folders.refused = None;
                self.folders.asked = true;
                self.change_folders(command(folder));
            }
            Err(reason) => self.folders.refused = Some(reason.into()),
        }
        cx.notify();
    }

    pub(in crate::ui) fn submit_folder(&mut self, cx: &mut Context<Self>) {
        let text = self.folders.path.read(cx).value();
        self.submit_typed(&text, LibraryCommand::AddFolderAndScan, cx);
    }

    pub(in crate::ui) fn submit_new_place(&mut self, cx: &mut Context<Self>) {
        let Some(Overlay::RelocateFolder(old)) = self.overlay.clone() else {
            return;
        };
        let text = self.folders.new_place.read(cx).value();
        self.submit_typed(&text, |new| LibraryCommand::RelocateAndScan(old, new), cx);
    }

    /// Ask where a folder is now.
    pub(in crate::ui) fn relocate_folder(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.folders.refused = None;
        self.type_new_place(&folder, window, cx);
        self.open_overlay(Overlay::RelocateFolder(folder), window, cx);
    }

    pub(in crate::ui) fn type_new_place(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.folders.new_place.update(cx, |input, cx| {
            input.set_value(folder.display().to_string(), window, cx);
        });
    }

    /// A scan began, so the library took the folder that was typed.
    pub(in crate::ui) fn folder_taken(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.folders.asked) {
            return;
        }
        if matches!(self.overlay, Some(Overlay::RelocateFolder(_))) {
            self.close_overlay(window, cx);
        } else {
            self.folders
                .path
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    /// Say beside the field why the library did not take the folder that was typed. Returns
    /// whether the error was about that.
    pub(in crate::ui) fn folder_refused(&mut self, reason: &str) -> bool {
        let asked = std::mem::take(&mut self.folders.asked);
        if asked {
            self.folders.refused = Some(reason.to_owned());
        }
        asked
    }

    pub(in crate::ui) fn apply_minimum_duration(&mut self, cx: &mut Context<Self>) {
        let text = self.folders.minimum.read(cx).value();
        let seconds = match text.trim() {
            "" => Some(0),
            text => text.parse().ok(),
        };
        match seconds.filter(|seconds| *seconds <= LONGEST_MINIMUM) {
            Some(seconds) => {
                self.preferences.minimum_duration = seconds;
                self.persist_modes();
                self.status = if seconds == 0 {
                    "Tracks of every length are shown.".into()
                } else {
                    format!("Tracks shorter than {seconds} seconds are hidden.")
                };
            }
            None => {
                self.status =
                    format!("Enter a whole number of seconds, from 0 to {LONGEST_MINIMUM}.");
            }
        }
        cx.notify();
    }

    /// Fill in the field with the saved duration.
    pub(in crate::ui) fn show_minimum_duration(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let seconds = self.preferences.minimum_duration.to_string();
        self.folders
            .minimum
            .update(cx, |input, cx| input.set_value(seconds, window, cx));
    }

    pub(in crate::ui) fn exclude_folder(&mut self, folder: &Path) {
        let Some(folder) = Preferences::normalize_excluded_folder(folder) else {
            return;
        };
        if self.preferences.excluded_folders.contains(&folder) {
            self.status = "This folder is left out already.".into();
            return;
        }
        self.status = format!("Music in {} is left out now.", folder.display());
        self.preferences.excluded_folders.push(folder);
        self.persist_modes();
    }

    pub(in crate::ui) fn include_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        self.preferences
            .excluded_folders
            .retain(|other| other != folder);
        self.persist_modes();
        self.status = "Folder included. Scan to discover any new tracks.".into();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::folder_in;
    use core::prelude::v1::test;
    use std::path::{Path, PathBuf};

    #[test]
    fn folders_are_understood_as_people_write_them() {
        #[cfg(windows)]
        let (home, music) = (Path::new("C:\\Users\\you"), "C:\\Users\\you\\Music");
        #[cfg(not(windows))]
        let (home, music) = (Path::new("/home/you"), "/home/you/Music");
        let typed = |text: &str| folder_in(text, Some(home));
        let expected = Ok(PathBuf::from(music));
        assert_eq!(typed(music), expected);
        assert_eq!(typed(&format!("  {music} ")), expected);
        assert_eq!(typed(&format!("\"{music}\"")), expected);
        assert_eq!(typed("~/Music"), expected);
        assert_eq!(typed("~"), Ok(home.to_path_buf()));
        // A folder whose name begins like that is not the home folder.
        assert!(typed("~music").is_err());
        assert!(typed("Music").is_err());
        assert!(typed(" \"\" ").is_err());
    }
}
