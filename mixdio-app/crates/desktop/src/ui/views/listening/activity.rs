// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Charts of when music was played.

use super::*;

const CHART_HEIGHT: f32 = 132.;

/// One bar of a chart: axis label, tooltip, and value.
struct Bar {
    label: Option<String>,
    tooltip: String,
    value: f64,
}

impl MusicApp {
    pub(super) fn render_activity(&self, report: &Report, cx: &mut Context<Self>) -> AnyElement {
        // Label a handful of bars so dates never collide.
        let every = report.buckets.len().div_ceil(8).max(1);
        let last = report.buckets.len().saturating_sub(1);
        let days = report
            .buckets
            .iter()
            .enumerate()
            .map(|(index, bucket)| Bar {
                label: (last - index)
                    .is_multiple_of(every)
                    .then(|| bucket.label.clone()),
                tooltip: format!(
                    "{} · {} · {}",
                    bucket.name,
                    time_label(bucket.seconds),
                    count_label(bucket.plays, "play")
                ),
                value: bucket.seconds,
            })
            .collect();
        let hours = report
            .hours
            .iter()
            .enumerate()
            .map(|(hour, seconds)| Bar {
                label: hour.is_multiple_of(6).then(|| format!("{hour:02}")),
                tooltip: format!(
                    "{hour:02}:00 to {:02}:00 · {}",
                    (hour + 1) % 24,
                    time_label(*seconds)
                ),
                value: *seconds,
            })
            .collect();
        let favorite = report
            .favorite_hour()
            .map(|hour| format!("Mostly around {hour:02}:00"))
            .unwrap_or_default();
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(
                // As wide as two of the lists below with the gap between them.
                div()
                    .flex_grow(2.)
                    .flex_shrink(1.)
                    .flex_basis(px(12.))
                    .min_w(px(360.))
                    .flex()
                    .child(self.render_chart("activity", "Activity", String::new(), days, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(270.))
                    .flex()
                    .child(self.render_chart("hours", "Time of day", favorite, hours, cx)),
            )
            .into_any_element()
    }

    fn render_chart(
        &self,
        id: &'static str,
        title: &'static str,
        detail: String,
        bars: Vec<Bar>,
        cx: &mut Context<Self>,
    ) -> Div {
        let palette = self.studio_palette();
        let peak = bars.iter().map(|bar| bar.value).fold(0., f64::max);
        let accent = cx.theme().primary;
        let mut plot = div()
            .h(px(CHART_HEIGHT))
            .flex()
            .items_end()
            .border_b_1()
            .border_color(palette.hairline);
        let mut axis = div().h(px(16.)).flex();
        for (index, bar) in bars.into_iter().enumerate() {
            let height = if peak > 0. && bar.value > 0. {
                ((bar.value / peak) as f32 * CHART_HEIGHT).max(3.)
            } else {
                0.
            };
            let tooltip = SharedString::from(bar.tooltip);
            // The whole column responds, so short bars are easy to inspect.
            plot = plot.child(
                div()
                    .id((id, index))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(1.))
                    .flex()
                    .items_end()
                    .justify_center()
                    .rounded_t(px(4.))
                    .aria_label(tooltip.clone())
                    .child(
                        div()
                            .w_full()
                            .max_w(px(26.))
                            .h(px(height))
                            .rounded_t(px(4.))
                            .bg(accent),
                    )
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .map(|day| motion::lights(day, palette.lit())),
            );
            axis = axis.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_center()
                    .children(bar.label.map(|label| div().flex_shrink_0().child(label))),
            );
        }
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
            .gap_2()
            .child(
                div()
                    .mb_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(div().text_base().font_weight(FontWeight::BOLD).child(title))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(if detail.is_empty() {
                                format!("Most: {}", time_label(peak))
                            } else {
                                detail
                            }),
                    ),
            )
            .child(plot)
            .child(
                axis.font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
    }
}
