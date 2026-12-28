// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Watching folders, cleaning up, and starting over.

use super::*;

impl MusicApp {
    pub(super) fn render_settings_library(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let lib_card = card(
            "Library Monitoring & Formats",
            "Supports FLAC, ALAC, WAV, AIFF, CAF, WavPack (.wv), Monkey's Audio (.ape), DSD (.dsf/.dff), Opus, Ogg Vorbis, MP3/MP2/MP1, AAC/M4A, MKA/WebM, and CUE sheets.",
            palette,
            cx,
        )
        .child(setting(
            "Automatically watch music folders",
            "Detect added, modified, or removed audio files and CUE sheets in the background",
            preference("watch-toggle", self.preferences.watch_folders, |preferences| &mut preferences.watch_folders, cx),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Manage music folders & exclusions",
            "Add folders, relocate drives, or configure minimum track duration filters",
            Button::new("goto-folders")
                .small()
                .rounded_full()
                .label("Open Music folders")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.navigate(Page::Folders, window, cx);
                })),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Library check-up",
            "Find duplicate tracks, split albums, and missing tags or artwork",
            Button::new("goto-checkup")
                .small()
                .rounded_full()
                .label("Open check-up")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.navigate(Page::CheckUp, window, cx);
                })),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Clean unused artwork cache",
            "Remove orphaned thumbnail PNGs from the local cover cache",
            Button::new("clean-covers")
                .small()
                .rounded_full()
                .label("Clean cache")
                .disabled(self.scanning)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send_library(LibraryCommand::CleanArtwork);
                    this.status = "Unused artwork cleanup requested.".into();
                    cx.notify();
                })),
            cx,
        ));

        let reset_card = card(
            "Reset Library Database",
            "Clears indexed tracks, playlists, favorites, and play history. Your audio files on disk are never deleted.",
            palette,
            cx,
        )
        .child(
            div()
                .flex()
                .gap_3()
                .child(
                    Button::new("reset-keep")
                        .danger()
                        .small()
                        .rounded_full()
                        .label("Reset, keep folders")
                        .disabled(self.scanning)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_overlay(Overlay::Reset(false), window, cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("reset-all")
                        .danger()
                        .small()
                        .rounded_full()
                        .label("Reset everything")
                        .disabled(self.scanning)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_overlay(Overlay::Reset(true), window, cx);
                            cx.notify();
                        })),
                ),
        );

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(lib_card)
            .child(reset_card)
    }
}
