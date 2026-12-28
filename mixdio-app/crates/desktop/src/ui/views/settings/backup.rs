// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Saving and restoring what the library knows beyond the files.

use super::*;

impl MusicApp {
    pub(super) fn render_settings_backup(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        card(
            "Local Curation Backup & Restore",
            "Export playlists, smart mixes, favorites, play history, DSP/EQ presets, and custom artwork into a portable archive. Your audio files stay untouched.",
            palette,
            cx,
        )
        .child(
            div()
                .flex()
                .gap_3()
                .child(
                    Button::new("backup-curation")
                        .primary()
                        .small()
                        .rounded_full()
                        .px_4()
                        .label("Save backup")
                        .disabled(self.picking_file || self.scanning)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_file(file_tasks::FileTask::Backup);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("restore-curation")
                        .small()
                        .rounded_full()
                        .label("Review & restore backup…")
                        .disabled(self.picking_file || self.scanning)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_file(file_tasks::FileTask::RestoreBackup);
                            cx.notify();
                        })),
                ),
        )
    }
}
