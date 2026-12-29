// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The totals of a period, compared with the one before.

use super::*;

fn change_label(report: &Report) -> String {
    let Some(previous) = report.previous_seconds else {
        return report
            .since
            .as_ref()
            .map_or_else(String::new, |since| format!("Since {since}"));
    };
    let change = (report.seconds / previous - 1.) * 100.;
    let span = report.period.label();
    if change.abs() < 1. {
        format!("Same as the previous {span}")
    } else if change > 999. {
        format!("Far more than the previous {span}")
    } else {
        format!(
            "{:.0}% {} than the previous {span}",
            change.abs(),
            if change > 0. { "more" } else { "less" }
        )
    }
}

impl MusicApp {
    /// Time listened leads in the colour of the most played music, beside three smaller figures.
    pub(super) fn render_listening_totals(
        &mut self,
        report: &Report,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let light = self.preferences.light_theme;
        let cover = report
            .top_albums
            .iter()
            .chain(&report.top_tracks)
            .find_map(|item| item.cover.clone());
        let tint = self
            .artwork_tint(cover.as_ref(), cx)
            .unwrap_or(cx.theme().primary);
        // As wide as one of the lists below, and the figures as two with the gap between them.
        let hero = div()
            .flex_1()
            .min_w_0()
            .p_5()
            .rounded_2xl()
            .bg(linear_gradient(
                120.,
                linear_color_stop(tint.opacity(if light { 0.16 } else { 0.26 }), 0.),
                linear_color_stop(palette.card, 1.),
            ))
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .flex_col()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child("Listening time"),
            )
            .child(
                div()
                    .text_size(px(34.))
                    .line_height(px(40.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(time_label(report.seconds)),
            )
            .when_some(
                {
                    let change = change_label(report);
                    (!change.is_empty()).then_some(change)
                },
                |d, change| {
                    d.child(
                        div().flex().child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded_full()
                                .bg(cx.theme().foreground.opacity(0.09))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(change),
                        ),
                    )
                },
            );

        let mut figures = div()
            .flex_grow(2.)
            .flex_shrink(1.)
            .flex_basis(px(12.))
            .min_w(px(400.))
            .flex()
            .gap_3();
        for (icon, value, label, detail) in [
            (
                IconName::Play,
                grouped(report.plays),
                if report.plays == 1 { "play" } else { "plays" },
                format!("{} skipped early", report.skips),
            ),
            (
                IconName::Music,
                grouped(report.tracks),
                if report.tracks == 1 {
                    "track"
                } else {
                    "different tracks"
                },
                format!("by {}", count_label(report.artists, "artist")),
            ),
            (
                IconName::Flame,
                report.streak.to_string(),
                if report.streak == 1 {
                    "day in a row"
                } else {
                    "days in a row"
                },
                format!("Longest: {}", count_label(report.longest_streak, "day")),
            ),
        ] {
            figures = figures.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .p_5()
                    .rounded_2xl()
                    .bg(palette.card)
                    .border_1()
                    .border_color(palette.hairline)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .size(px(30.))
                            .mb_2()
                            .rounded_full()
                            .bg(cx.theme().primary.opacity(0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(icon).size_4().text_color(cx.theme().primary)),
                    )
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(value),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(detail),
                    ),
            );
        }
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            // Padding of its own would make it wider than the lists.
            .child(div().flex_1().min_w(px(270.)).flex().child(hero))
            .child(figures)
            .into_any_element()
    }
}
