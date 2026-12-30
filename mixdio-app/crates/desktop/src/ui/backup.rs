// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Looking through a backup before it is restored, and saying where its folders are now.

use super::{
    dialogs::dialog_option,
    views::controls::{dialog_text, dialog_title, hint},
    *,
};
use mixdio_core::backup::{Backup, Mapping, Restore};
use std::{collections::HashSet, path::Path};

/// A music folder of the backup.
struct OldFolder {
    path: PathBuf,
    /// Where it is now, if it is not where it was.
    now: Option<PathBuf>,
    /// Whether its tracks were not all found when the backup was opened.
    asks: bool,
    found: usize,
    tracks: usize,
}

pub(super) struct BackupReview {
    document: Backup,
    folders: Vec<OldFolder>,
    preferences: bool,
    /// Snapshot in which the tracks were counted.
    counted: Option<u64>,
}

impl BackupReview {
    fn mapping(&self) -> Mapping {
        Mapping::new(
            self.folders
                .iter()
                .filter_map(|folder| Some((folder.path.clone(), folder.now.clone()?))),
        )
    }

    /// Find the tracks of the backup in the library.
    fn count(&mut self, snapshot: &Snapshot, revision: u64) {
        if self.counted == Some(revision) {
            return;
        }
        self.counted = Some(revision);
        let mapping = self.mapping();
        let known = known_paths(snapshot);
        for folder in &mut self.folders {
            (folder.found, folder.tracks) = self.document.found_in(&folder.path, &mapping, &known);
        }
    }
}

fn known_paths(snapshot: &Snapshot) -> HashSet<&Path> {
    snapshot
        .songs
        .iter()
        .map(|song| song.path.as_path())
        .collect()
}

impl MusicApp {
    pub(in crate::ui) fn review_backup(
        &mut self,
        document: Backup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.overlay,
            Some(Overlay::CloseUnsaved | Overlay::DiscardEdits(..))
        ) {
            self.status = "Finish or discard your unsaved edits before restoring a backup.".into();
            return;
        }
        let known = known_paths(&self.snapshot);
        let folders: Vec<_> = document
            .roots
            .iter()
            .map(|path| {
                let suggested = document.suggest(path, &self.snapshot.roots, &known);
                let (found, tracks) = document.found_in(path, &Mapping::default(), &known);
                OldFolder {
                    path: path.clone(),
                    now: suggested,
                    asks: found < tracks,
                    found,
                    tracks,
                }
            })
            .collect();
        self.backup_review = Some(BackupReview {
            document,
            folders,
            preferences: false,
            counted: None,
        });
        self.open_overlay(Overlay::RestoreBackup, window, cx);
    }

    /// Use a folder that was chosen for one of the backup.
    pub(in crate::ui) fn choose_moved_folder(&mut self, index: usize, path: PathBuf) {
        if let Some(review) = &mut self.backup_review
            && let Some(folder) = review.folders.get_mut(index)
        {
            folder.now = Some(path);
            review.counted = None;
        }
    }

    fn restore_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        let Some(review) = self.backup_review.take() else {
            return;
        };
        let restore = Restore {
            mapping: review.mapping(),
            backup: review.document,
            preferences: review.preferences,
        };
        self.send_library(LibraryCommand::RestoreBackup(Box::new(restore)));
        self.status = "Restoring the backup…".into();
        self.close_overlay(window, cx);
    }

    /// The dialog's contents and the button that starts the restore.
    pub(in crate::ui) fn render_backup_review(
        &mut self,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Option<AnyElement>) {
        if let Some(review) = &mut self.backup_review {
            review.count(&self.snapshot, self.snapshot_revision);
        }
        let Some(review) = &self.backup_review else {
            return (div().into_any_element(), None);
        };
        let document = &review.document;
        let preferences = Switch::new("restore-preferences")
            .checked(review.preferences)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                if let Some(review) = &mut this.backup_review {
                    review.preferences = *checked;
                }
                cx.notify();
            }));
        let restore = Button::new("apply-restore")
            .primary()
            .label("Restore")
            .disabled(self.scanning)
            .on_click(cx.listener(|this, _, window, cx| this.restore_backup(window, cx)));
        let holds: Vec<_> = [
            (document.playlists.len(), "playlist"),
            (document.songs.len(), "track"),
            (document.artwork.len(), "custom image"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, noun)| count_label(count, noun))
        .collect();
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(dialog_title("Restore a backup"))
            .child(
                hint(holds.join(" · "), cx)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().primary),
            )
            .child(dialog_text(
                "This adds new playlists and merges favorites and play history. Playlists you have now stay, and so do your music files. Tracks that are not in your library are skipped.",
                cx,
            ))
            .children(
                review
                    .folders
                    .iter()
                    .enumerate()
                    .map(|(index, folder)| self.render_old_folder(index, folder, cx)),
            )
            .child(dialog_option("Also restore preferences", preferences))
            .into_any_element();
        (body, Some(restore.into_any_element()))
    }

    fn render_old_folder(&self, index: usize, folder: &OldFolder, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let complete = folder.found == folder.tracks;
        let found = match folder.tracks {
            0 => "No tracks".to_owned(),
            tracks if complete => format!("All {} found", count_label(tracks, "track")),
            tracks => format!("{} of {} found", folder.found, count_label(tracks, "track")),
        };
        let color = if complete {
            palette.emerald
        } else {
            palette.gold
        };
        div()
            .p_3()
            .rounded_xl()
            .bg(palette.card_high)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(folder.path.display().to_string()),
                    )
                    .child(hint(found, cx).flex_shrink_0().text_color(color)),
            )
            .when(folder.asks, |row| {
                row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            hint(
                                match &folder.now {
                                    Some(now) => format!("Now in {}", now.display()),
                                    None => "Choose where it is now, if it was moved.".into(),
                                },
                                cx,
                            )
                            .flex_1()
                            .min_w_0(),
                        )
                        .child(
                            Button::new(("choose-moved-folder", index))
                                .label("Choose folder…")
                                .disabled(self.picking_file)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.pick_file(file_tasks::FileTask::MovedFolder(index));
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
}
