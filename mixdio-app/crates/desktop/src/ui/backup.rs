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
    now: Entity<InputState>,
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
    _subscriptions: Vec<Subscription>,
}

impl BackupReview {
    fn mapping(&self, cx: &App) -> Mapping {
        Mapping::new(self.folders.iter().filter_map(|folder| {
            let now = folders::typed_folder(&folder.now.read(cx).value()).ok()?;
            Some((folder.path.clone(), now))
        }))
    }

    /// Find the tracks of the backup in the library.
    fn count(&mut self, snapshot: &Snapshot, revision: u64, cx: &App) {
        if self.counted == Some(revision) {
            return;
        }
        self.counted = Some(revision);
        let mapping = self.mapping(cx);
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
        let mut subscriptions = Vec::new();
        let folders: Vec<_> = document
            .roots
            .iter()
            .map(|path| {
                let suggested = document.suggest(path, &self.snapshot.roots, &known);
                let (found, tracks) = document.found_in(path, &Mapping::default(), &known);
                let now = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("Where is it now?")
                        .default_value(
                            suggested
                                .map_or(String::new(), |new| new.to_string_lossy().into_owned()),
                        )
                });
                subscriptions.push(cx.subscribe_in(&now, window, Self::moved_folder_typed));
                OldFolder {
                    path: path.clone(),
                    now,
                    asks: found < tracks,
                    found,
                    tracks,
                }
            })
            .collect();
        let first = folders
            .iter()
            .find(|folder: &&OldFolder| folder.asks)
            .map(|folder| folder.now.clone());
        self.backup_review = Some(BackupReview {
            document,
            folders,
            preferences: false,
            counted: None,
            _subscriptions: subscriptions,
        });
        self.open_overlay(Overlay::RestoreBackup, window, cx);
        if let Some(field) = first {
            field.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    fn moved_folder_typed(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                if let Some(review) = &mut self.backup_review {
                    review.counted = None;
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } => self.restore_backup(window, cx),
            _ => {}
        }
    }

    /// Use a folder that was chosen for one of the backup.
    pub(in crate::ui) fn choose_moved_folder(
        &mut self,
        index: usize,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let review = self.backup_review.as_mut();
        let Some(folder) = review.and_then(|review| review.folders.get(index)) else {
            return;
        };
        folder.now.clone().update(cx, |input, cx| {
            input.set_value(path.display().to_string(), window, cx);
            input.focus(window, cx);
        });
    }

    fn restore_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        let Some(review) = self.backup_review.take() else {
            return;
        };
        let restore = Restore {
            mapping: review.mapping(cx),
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
            review.count(&self.snapshot, self.snapshot_revision, cx);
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
        let typed = folder.now.read(cx).value();
        let problem = Some(typed.trim())
            .filter(|typed| !typed.is_empty())
            .and_then(|typed| folders::typed_folder(typed).err());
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
                            div().flex_1().min_w_0().child(
                                inputs::field(&folder.now).aria_label(format!(
                                    "New location for {}",
                                    folder.path.display()
                                )),
                            ),
                        )
                        .child(
                            Button::new(("choose-moved-folder", index))
                                .label("Choose…")
                                .disabled(self.picking_file)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.pick_file(file_tasks::FileTask::MovedFolder(index));
                                    cx.notify();
                                })),
                        ),
                )
                .children(problem.map(|problem| hint(problem, cx).text_color(cx.theme().danger)))
            })
    }
}
