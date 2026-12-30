// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Saving and restoring what the library knows beyond the files.

use super::*;

impl MusicApp {
    pub(super) fn render_settings_backup(&self, cx: &mut Context<Self>) -> Columns {
        let palette = self.studio_palette();
        let backup = card(
            "Backup",
            "Save playlists, smart mixes, favorites, play history, sound settings, and custom artwork in one file. Your audio files are not included.",
            palette,
            cx,
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("backup-curation")
                        .primary()
                        .label("Save backup")
                        .disabled(self.picking_file || self.scanning)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_file(file_tasks::FileTask::Backup);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("restore-curation")
                        .label("Restore a backup…")
                        .disabled(self.picking_file || self.scanning)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_file(file_tasks::FileTask::RestoreBackup);
                            cx.notify();
                        })),
                ),
        );
        let playlists = card(
            "Playlists of other players",
            "Mixdio reads and writes M3U files, which most players understand.",
            palette,
            cx,
        )
        .child(setting(
            "Import a playlist",
            "Tracks are found by their place on this computer",
            Button::new("settings-import-playlist")
                .label("Import M3U…")
                .disabled(self.picking_file || self.scanning)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pick_file(file_tasks::FileTask::ImportPlaylist);
                    cx.notify();
                })),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Export a playlist",
            "Open a playlist and choose Export M3U from its menu",
            Button::new("settings-playlists")
                .label("Show playlists")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.navigate(Page::Playlists, window, cx);
                })),
            cx,
        ));
        Columns::new(vec![backup], vec![playlists])
    }
}
