// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What is known about a track and its file.

use super::*;

/// What to show about a track, as far as it is known.
fn facts(song: &Song) -> Vec<(&'static str, String)> {
    let details = &song.details;
    let tag = |names: [&str; 2]| {
        names
            .iter()
            .find_map(|name| details.tags.get(*name))
            .cloned()
    };
    // Parts that are known, with a dash when none is.
    let join = |parts: Vec<Option<String>>| {
        let known: Vec<_> = parts.into_iter().flatten().collect();
        if known.is_empty() {
            "—".to_owned()
        } else {
            known.join(" · ")
        }
    };
    let rate = if details.is_dsd {
        let rate = details.dsd_rate.unwrap_or(2_822_400);
        Some(format!("{:.2} MHz (DSD)", f64::from(rate) / 1_000_000.))
    } else {
        details
            .sample_rate
            .map(|rate| format!("{} kHz", f64::from(rate) / 1000.))
    };
    let channels = details.channels.map(|channels| match channels {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        many => format!("{many} channels"),
    });
    let size = (details.file_size > 0)
        .then(|| format!("{:.1} MiB", details.file_size as f64 / 1_048_576.));
    let genre = song.genre.trim();
    let mut facts = vec![
        ("Format", details.format.clone()),
        ("Sample rate", join(vec![rate])),
        (
            "Bit depth and channels",
            join(vec![
                details.bit_depth.map(|depth| format!("{depth}-bit")),
                channels,
            ]),
        ),
        (
            "Bitrate and size",
            join(vec![
                details.bitrate.map(|rate| format!("{rate} kbps")),
                size,
            ]),
        ),
        (
            "Loudness of the track",
            tag(["ReplayGain track", "ReplayGainTrackGain"])
                .unwrap_or_else(|| "Not measured".into()),
        ),
        (
            "Loudness of the album",
            tag(["ReplayGain album", "ReplayGainAlbumGain"])
                .unwrap_or_else(|| "Not measured".into()),
        ),
        (
            "Place and year",
            join(vec![
                song.track.map(|track| format!("Track {track}")),
                song.disc.map(|disc| format!("Disc {disc}")),
                song.year.map(|year| year.to_string()),
            ]),
        ),
        (
            "Genre and plays",
            join(vec![
                (!genre.is_empty()).then(|| genre.to_owned()),
                Some(count_label(song.play_count as usize, "play")),
            ]),
        ),
    ];
    if !details.composer.is_empty() {
        facts.push(("Composer", details.composer.clone()));
    }
    let label = format!("{} {}", details.label, details.catalog_number);
    if !label.trim().is_empty() {
        facts.push(("Label and catalog number", label.trim().to_owned()));
    }
    facts
}

impl MusicApp {
    pub(super) fn details_dialog(&self, song: Song, cx: &mut Context<Self>) -> Dialog {
        let mut dialog = Dialog::new();
        let palette = self.studio_palette();
        let badge = song.format_badge();
        let hires = song.is_hires();
        let is_cue = song.is_cue_track();
        let mono = cx.theme().mono_font_family.clone();
        let spec_cell = |label: &str, value: String| {
            div()
                .flex_1()
                .min_w_0()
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
                )
        };

        let mut specs = div().flex().flex_col().gap_2();
        for pair in facts(&song).chunks(2) {
            let mut row = div().flex().gap_2().children(
                pair.iter()
                    .map(|(label, value)| spec_cell(label, value.clone())),
            );
            if pair.len() < 2 {
                row = row.child(div().flex_1());
            }
            specs = specs.child(row);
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
                            .flex_shrink_0()
                            // Level with the first line of the title.
                            .mt(px(3.))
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
        dialog = dialog.action(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("details-scan-rg")
                        .label("Measure loudness")
                        .disabled(self.scanning || self.file_work.is_some() || song.is_outside())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.scanning || this.file_work.is_some() {
                                return;
                            }
                            this.library.cancel.store(false, Ordering::Relaxed);
                            this.file_work = Some(FileProgress {
                                task: Task::Loudness,
                                done: 0,
                                total: 1,
                                current: String::new(),
                            });
                            this.status = format!("Measuring the loudness of {title_for_rg}…");
                            this.send_library(LibraryCommand::ScanReplayGain {
                                song_ids: vec![id],
                                album_mode: false,
                            });
                            this.close_overlay(window, cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("details-edit-metadata")
                        .primary()
                        .label("Edit tags")
                        .disabled(is_cue || song.is_outside())
                        .tooltip(if is_cue {
                            "The .cue sheet names this track"
                        } else {
                            "Edit tags and artwork"
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_metadata(id, window, cx)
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
                        .child("TAGS IN THE FILE"),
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
