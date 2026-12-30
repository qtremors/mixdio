// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Dialogs that ask before something is lost.

use super::*;
use mixdio_core::trash;
use std::path::Path;

impl MusicApp {
    pub(super) fn clear_listening_dialog(&self, cx: &mut Context<Self>) -> Dialog {
        Dialog::question(
            "Clear listening history?",
            "This forgets every play, including play counts and recently played tracks. Favorites and playlists stay. It cannot be undone.",
            cx,
        )
        .action(confirm(
            "Clear history",
            true,
            |this, window, cx| {
                this.send_library(LibraryCommand::ClearListening);
                this.status = "Listening history cleared.".into();
                this.close_overlay(window, cx);
            },
            cx,
        ))
    }

    pub(super) fn close_unsaved_dialog(&self, cx: &mut Context<Self>) -> Dialog {
        if let Some(work) = &self.file_work {
            let doing = match work.task {
                Task::Loudness => "measuring loudness",
                Task::Tags => "saving tags",
                Task::Discarding => "moving files",
            };
            let body = if self.draft_dirty() {
                format!(
                    "Mixdio is currently {doing} and you also have unsaved edits. Closing now will cancel the remaining file work and discard your edits."
                )
            } else {
                format!(
                    "Mixdio is currently {doing}. Closing now will cancel the remaining file work."
                )
            };
            return Dialog::new()
                .child(dialog_title("Close while Mixdio is working?"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(body),
                )
                .action(confirm(
                    "Cancel work and close",
                    true,
                    |this, window, cx| {
                        this.library.cancel.store(true, Ordering::Relaxed);
                        this.file_work = None;
                        this.forget_drafts();
                        this.leave_mini_player(window, cx);
                        window.remove_window();
                    },
                    cx,
                ));
        }
        Dialog::question(
            "Close without saving?",
            "Your edits have not been saved.",
            cx,
        )
        .action(confirm(
            "Discard edits and close",
            true,
            |this, window, cx| {
                this.forget_drafts();
                this.leave_mini_player(window, cx);
                window.remove_window();
            },
            cx,
        ))
    }

    /// Leave an editor, for a page or for the one before.
    pub(super) fn discard_edits_dialog(
        &self,
        page: Page,
        back: bool,
        cx: &mut Context<Self>,
    ) -> Dialog {
        Dialog::question(
            "Discard unsaved changes?",
            "Your edits have not been saved.",
            cx,
        )
        .action(confirm(
            "Discard changes",
            true,
            move |this, window, cx| {
                this.forget_drafts();
                this.close_overlay(window, cx);
                if back {
                    this.go_back(window, cx);
                } else {
                    this.navigate(page.clone(), window, cx);
                }
            },
            cx,
        ))
    }

    pub(super) fn relocate_folder_dialog(&self, folder: &Path, cx: &mut Context<Self>) -> Dialog {
        let palette = self.studio_palette();
        let old = folder.to_path_buf();
        let place = |label: &'static str, path: &Path| {
            div()
                .p_3()
                .rounded_xl()
                .bg(palette.card_high)
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(hint(label, cx))
                .child(div().text_sm().child(path.display().to_string()))
        };
        let new = self.folders.new_place.as_deref().unwrap_or(folder);
        Dialog::new()
            .child(dialog_title("Relocate music folder"))
            .child(dialog_text(
                "Tracks that are in the same places inside the new folder keep their playlists, favorites, and play counts.",
                cx,
            ))
            .child(place("Before", folder))
            .child(
                place("Now", new).child(
                    Button::new("choose-new-place")
                        .mt_2()
                        .label("Choose another folder…")
                        .disabled(self.picking_file)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.relocate_folder(old.clone());
                            cx.notify();
                        })),
                ),
            )
            .children(
                self.folders
                    .refused
                    .clone()
                    .map(|reason| hint(reason, cx).text_color(cx.theme().danger)),
            )
            .action(
                confirm(
                    "Relocate and scan",
                    false,
                    |this, _, cx| this.submit_new_place(cx),
                    cx,
                )
                .disabled(self.scanning || new == folder),
            )
    }

    pub(super) fn reset_dialog(&self, all: bool, cx: &mut Context<Self>) -> Dialog {
        Dialog::question(
            "Reset your library?",
            if all {
                "Playlists, favorites, play counts, and the list of music folders will be removed. Your music files remain untouched."
            } else {
                "Playlists, favorites and play counts will be removed. Your music files remain untouched."
            },
            cx,
        )
        .action(confirm(
            "Reset library",
            true,
            move |this, window, cx| {
                this.undo = None;
                this.queue.clear();
                this.selection.clear_queued();
                this.stop();
                this.send_library(LibraryCommand::Reset(all));
                this.close_overlay(window, cx);
            },
            cx,
        ))
    }

    pub(super) fn delete_playlist_dialog(&self, id: i64, cx: &mut Context<Self>) -> Dialog {
        let name = self
            .snapshot
            .playlists
            .iter()
            .find(|playlist| playlist.id == id)
            .map_or("this playlist", |playlist| playlist.name.as_str());
        Dialog::question(
            format!("Delete {name}?"),
            "This removes the playlist, and can be undone. Your music files remain untouched.",
            cx,
        )
        .answer(
            "Delete playlist",
            move |this, window, cx| {
                this.delete_playlist(id);
                this.close_overlay(window, cx);
            },
            cx,
        )
    }

    pub(super) fn discard_dialog(&self, songs: Vec<Arc<Song>>, cx: &mut Context<Self>) -> Dialog {
        let what = match &songs[..] {
            [song] => song.title.clone(),
            _ => count_label(songs.len(), "file"),
        };
        Dialog::new()
            .child(dialog_title(format!("Move {what} to the {}?", trash::NAME)))
            .children((songs.len() == 1).then(|| {
                hint(songs[0].path.display().to_string(), cx)
                    .font_family(cx.theme().mono_font_family.clone())
            }))
            .child(dialog_text(
                if songs.len() == 1 {
                    "A lyric file beside it goes along, and the track leaves your library and playlists. You can put the file back later, but not its favorite mark, play count, and places in playlists."
                } else {
                    "Lyric files beside them go along, and the tracks leave your library and playlists. You can put the files back later, but not their favorite marks, play counts, and places in playlists."
                },
                cx,
            ))
            .answer(
                if cfg!(windows) {
                    "Move to Recycle Bin"
                } else {
                    "Move to trash"
                },
                move |this, window, cx| {
                    this.discard(&songs);
                    this.close_overlay(window, cx);
                },
                cx,
            )
    }

    pub(super) fn remove_folder_dialog(&self, root: PathBuf, cx: &mut Context<Self>) -> Dialog {
        let path = root.display().to_string();
        Dialog::new()
            .child(dialog_title("Remove this music folder?"))
            .child(hint(path, cx).font_family(cx.theme().mono_font_family.clone()))
            .child(dialog_text(
                "Tracks unique to this folder will leave your library and playlists. Files on disk remain untouched.",
                cx,
            ))
            .action(confirm(
                "Remove folder",
                true,
                move |this, window, cx| {
                    this.undo = None;
                    this.send_library(LibraryCommand::RemoveFolder(root.clone()));
                    this.close_overlay(window, cx);
                },
                cx,
            ))
    }
}
