// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What is known about a track and its file.

use super::*;

impl MusicApp {
    pub(super) fn details_dialog(&self, song: Song, cx: &mut Context<Self>) -> Dialog {
        let mut dialog = Dialog::new();
        let palette = self.studio_palette();
        let fmt_opt = |value: Option<u32>, suffix: &str| match value {
            Some(v) => format!("{v}{suffix}"),
            None => "—".to_owned(),
        };
        let badge = song.format_badge();
        let hires = song.is_hires();
        let is_cue = song.is_cue_track();
        let mono = cx.theme().mono_font_family.clone();
        let rg_track = song
            .details
            .tags
            .get("ReplayGain track")
            .or_else(|| song.details.tags.get("ReplayGainTrackGain"))
            .cloned()
            .unwrap_or_else(|| "Not scanned".into());
        let rg_album = song
            .details
            .tags
            .get("ReplayGain album")
            .or_else(|| song.details.tags.get("ReplayGainAlbumGain"))
            .cloned()
            .unwrap_or_else(|| "—".into());
        let spec_cell = |label: &str, value: String| {
            div().w(relative(0.5)).px_1().pb_2().child(
                div()
                    .p_3()
                    .rounded_xl()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(palette.hairline)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(label.to_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .font_family(mono.clone())
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(value),
                    ),
            )
        };

        let mut specs = div()
            .flex()
            .flex_wrap()
            .mx_neg_1()
            .child(spec_cell("Format", song.details.format.clone()))
            .child(spec_cell(
                "Sample Rate",
                if song.details.is_dsd {
                    format!(
                        "{:.2} MHz (DSD)",
                        song.details.dsd_rate.unwrap_or(2_822_400) as f64 / 1_000_000.0
                    )
                } else {
                    fmt_opt(song.details.sample_rate, " Hz")
                },
            ))
            .child(spec_cell(
                "Bit Depth & Channels",
                format!(
                    "{} · {}",
                    fmt_opt(song.details.bit_depth.map(u32::from), "-bit"),
                    fmt_opt(song.details.channels.map(u32::from), " ch")
                ),
            ))
            .child(spec_cell(
                "Bitrate & Size",
                format!(
                    "{} · {:.1} MiB",
                    fmt_opt(song.details.bitrate, " kbps"),
                    song.details.file_size as f64 / 1048576.
                ),
            ))
            .child(spec_cell("ReplayGain (Track)", rg_track))
            .child(spec_cell("ReplayGain (Album)", rg_album))
            .child(spec_cell(
                "Track / Disc / Year",
                format!(
                    "#{} · Disc {} · {}",
                    fmt_opt(song.track, ""),
                    fmt_opt(song.disc, ""),
                    fmt_opt(song.year, "")
                ),
            ))
            .child(spec_cell(
                "Genre & Plays",
                format!(
                    "{} · {} plays",
                    if song.genre.trim().is_empty() {
                        "—"
                    } else {
                        song.genre.as_str()
                    },
                    song.play_count
                ),
            ));
        if !song.details.composer.is_empty() {
            specs = specs.child(spec_cell("Composer", song.details.composer.clone()));
        }
        if !song.details.label.is_empty() || !song.details.catalog_number.is_empty() {
            specs = specs.child(spec_cell(
                "Label / Catalog",
                format!("{} {}", song.details.label, song.details.catalog_number)
                    .trim()
                    .to_owned(),
            ));
        }

        dialog = dialog
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .child(song.title.clone()),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{} · {}", song.artist, song.album)),
                            ),
                    )
                    .child(
                        div()
                            .px_3()
                            .py(px(3.))
                            .rounded_full()
                            .bg(if hires { palette.gold_bg } else { palette.pill })
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(if hires {
                                palette.gold
                            } else {
                                cx.theme().muted_foreground
                            })
                            .child(badge),
                    ),
            )
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(song.path.display().to_string()),
            )
            .child(specs);

        let id = song.id;
        let title_for_rg = song.title.clone();
        dialog = dialog.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(
                    Button::new("details-edit-metadata")
                        .primary()
                        .small()
                        .rounded_full()
                        .px_4()
                        .label("Edit metadata")
                        .disabled(is_cue || song.is_outside())
                        .tooltip(if is_cue {
                            "CUE virtual tracks are defined by their .cue sheet"
                        } else {
                            "Edit tags & embedded artwork"
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_metadata(id, window, cx)
                        })),
                )
                .child(
                    Button::new("details-scan-rg")
                        .small()
                        .rounded_full()
                        .label("Scan ReplayGain")
                        .disabled(self.rg_progress.is_some() || song.is_outside())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.library.cancel.store(false, Ordering::Relaxed);
                            this.status = format!("Scanning ReplayGain for {title_for_rg}…");
                            this.send_library(LibraryCommand::ScanReplayGain {
                                song_ids: vec![id],
                                album_mode: false,
                            });
                            this.close_overlay(window, cx);
                            cx.notify();
                        })),
                ),
        );
        if !song.details.tags.is_empty() {
            let mut raw_tags = div()
                .p_3()
                .rounded_xl()
                .bg(cx.theme().background)
                .border_1()
                .border_color(palette.hairline)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child("RAW FILE TAGS"),
                );
            for (key, value) in song.details.tags {
                raw_tags = raw_tags.child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{key}: {value}")),
                );
            }
            dialog = dialog.child(raw_tags);
        }
        dialog
    }
}
