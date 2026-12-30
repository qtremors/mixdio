// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Adding, moving, and scanning music folders, and what the forms for that hold.

use super::*;
use std::{collections::HashSet, path::Path};

/// Longest duration that short tracks can be hidden below, a day.
const LONGEST_MINIMUM: u32 = 86_400;

pub(super) struct Folders {
    /// Where the folder that is being relocated is now.
    pub new_place: Option<PathBuf>,
    /// Tracks shorter than this many seconds are hidden.
    pub minimum: Entity<InputState>,
    /// What is wrong with the new place that was chosen.
    pub refused: Option<String>,
    pub picking: bool,
    /// Folders that cannot be found at the moment.
    pub missing: HashSet<PathBuf>,
    /// The new place is with the library, which has not said yet whether it takes it.
    asked: bool,
}

impl Folders {
    pub fn new(window: &mut Window, cx: &mut Context<MusicApp>) -> Self {
        Self {
            new_place: None,
            minimum: cx.new(|cx| InputState::new(window, cx).placeholder("Seconds")),
            refused: None,
            picking: false,
            missing: HashSet::new(),
            asked: false,
        }
    }
}

impl MusicApp {
    pub(in crate::ui) fn folder_inputs(
        folders: &Folders,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(&folders.minimum, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.apply_minimum_duration(cx);
            }
        })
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

    /// Ask where a folder is now.
    pub(in crate::ui) fn relocate_folder(&mut self, folder: PathBuf) {
        if !self.scanning {
            self.pick_file(file_tasks::FileTask::NewPlace(folder));
        }
    }

    /// Show the place that was chosen for a folder, to be confirmed.
    pub(in crate::ui) fn choose_new_place(
        &mut self,
        folder: PathBuf,
        new: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.folders.refused = None;
        self.folders.new_place = Some(new);
        if !matches!(&self.overlay, Some(Overlay::RelocateFolder(open)) if *open == folder) {
            self.open_overlay(Overlay::RelocateFolder(folder), window, cx);
        }
    }

    pub(in crate::ui) fn submit_new_place(&mut self, cx: &mut Context<Self>) {
        let (Some(Overlay::RelocateFolder(old)), Some(new)) =
            (self.overlay.clone(), self.folders.new_place.clone())
        else {
            return;
        };
        if !self.scanning {
            self.folders.refused = None;
            self.folders.asked = true;
            self.change_folders(LibraryCommand::RelocateAndScan(old, new));
        }
        cx.notify();
    }

    /// A scan began, so the library took the new place.
    pub(in crate::ui) fn folder_taken(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.folders.asked)
            && matches!(self.overlay, Some(Overlay::RelocateFolder(_)))
        {
            self.close_overlay(window, cx);
        }
    }

    /// Say in the dialog why the library did not take the new place. Returns whether the error was
    /// about that.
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
