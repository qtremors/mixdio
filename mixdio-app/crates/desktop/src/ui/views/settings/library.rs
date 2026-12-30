// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Watching folders, cleaning up, and starting over.

use super::*;

/// What can be played, by how it is stored, with the endings of its files.
const FORMATS: [(&str, &[(&str, &str)]); 3] = [
    (
        "Lossless",
        &[
            ("FLAC", "flac, ogg, oga"),
            ("Apple Lossless", "m4a, alac, caf"),
            ("WAV and AIFF", "wav, aif, aiff, aifc"),
            ("WavPack", "wv"),
            ("Monkey's Audio", "ape"),
            ("True Audio", "tta"),
            ("AU, Wave64, and RF64", "au, snd, w64, rf64"),
            ("DSD", "dsf, dff"),
        ],
    ),
    (
        "Compressed",
        &[
            ("AAC, also HE-AAC", "m4a, m4b, m4r, mp4, aac"),
            ("MP3, MP2, MP1", "mp3, mp2, mp1, mpa"),
            ("Opus", "opus, ogg, webm"),
            ("Vorbis", "ogg, oga, webm"),
        ],
    ),
    (
        "Containers",
        &[
            ("Matroska and WebM", "mka, webm"),
            ("Core Audio", "caf"),
            ("Cue sheet", "cue"),
        ],
    ),
];

fn formats_card(palette: theme::StudioPalette, cx: &App) -> Div {
    let mono = cx.theme().mono_font_family.clone();
    let mut formats = card(
        "What Mixdio plays",
        "Files with these endings join your library. Any sample rate, in mono, stereo, and surround.",
        palette,
        cx,
    );
    for (index, (kind, entries)) in FORMATS.into_iter().enumerate() {
        let mut list = div().flex().flex_col().gap_2().child(
            div()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(cx.theme().muted_foreground)
                .child(kind),
        );
        for (name, endings) in entries {
            list = list.child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap_4()
                    .child(div().text_sm().flex_shrink_0().child(*name))
                    .child(
                        hint(*endings, cx)
                            .min_w_0()
                            .truncate()
                            .font_family(mono.clone()),
                    ),
            );
        }
        formats = formats
            .when(index > 0, |card| card.child(divider(palette)))
            .child(list);
    }
    formats
}

impl MusicApp {
    pub(super) fn render_settings_library(&self, cx: &mut Context<Self>) -> Columns {
        let palette = self.studio_palette();
        let lib_card = card(
            "Music folders",
            "Where your music is, and how Mixdio keeps up with it.",
            palette,
            cx,
        )
        .child(setting(
            "Watch music folders",
            "Notice new, changed, and removed files at every start and as it happens",
            preference(
                "watch-toggle",
                "Watch music folders",
                self.preferences.watch_folders,
                |preferences| &mut preferences.watch_folders,
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Your folders",
            match self.snapshot.roots.len() {
                0 => "None yet. Choose where your music is".to_owned(),
                count => format!("Music from {}", count_label(count, "folder")),
            },
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("settings-add-folder")
                        .primary()
                        .label("Add music folder…")
                        .disabled(self.scanning || self.picking_file)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_folder();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("goto-folders")
                        .label("Manage")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate(Page::Folders, window, cx);
                        })),
                ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Library check-up",
            "Find duplicate tracks, split albums, and missing tags or artwork",
            Button::new("goto-checkup")
                .label("Open check-up")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.navigate(Page::CheckUp, window, cx);
                })),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Clean up artwork",
            "Remove stored covers that no track uses anymore",
            Button::new("clean-covers")
                .label("Clean up")
                .disabled(self.scanning)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send_library(LibraryCommand::CleanArtwork);
                    this.status = "Cleaning up artwork…".into();
                    cx.notify();
                })),
            cx,
        ));

        let reset_card = card(
            "Reset library",
            "Forgets all tracks, playlists, favorites, and play history. Your audio files are never deleted.",
            palette,
            cx,
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("reset-keep")
                        .label("Reset, keep folders")
                        .disabled(self.scanning)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_overlay(Overlay::Reset(false), window, cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("reset-all")
                        .label("Reset everything")
                        .disabled(self.scanning)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_overlay(Overlay::Reset(true), window, cx);
                            cx.notify();
                        })),
                ),
        );

        Columns::new(vec![lib_card, reset_card], vec![formats_card(palette, cx)])
    }
}
