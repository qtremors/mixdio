// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Listening history: totals, activity over time, and favorite music for a period.

mod activity;
mod rankings;
mod totals;

use super::{
    controls::segments,
    scroll_area::{page_area, scrolled},
    *,
};
use gpui_kit::component::tooltip::Tooltip;
use mixdio_core::listening::{Period, Ranked, Report, time_label};

impl MusicApp {
    pub(in crate::ui) fn render_listening(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut content = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.render_period_tabs(cx));
        if let Some(report) = self.listening_report.clone() {
            content = if report.is_empty() {
                let (title, detail) = if !self.preferences.remember_listening {
                    (
                        "Listening history is off",
                        "Turn it on in Settings, under Playback, to see what you listen to.",
                    )
                } else if report.since.is_some() {
                    (
                        "A quiet stretch",
                        "Nothing was played in this period. Try a longer one.",
                    )
                } else {
                    (
                        "Your history starts now",
                        "Play some music and your listening will appear here. It never leaves this computer.",
                    )
                };
                content.child(self.render_empty(title, detail, IconName::Headphones, None, cx))
            } else {
                content
                    .child(self.render_listening_totals(&report, cx))
                    .child(self.render_activity(&report, cx))
                    .child(self.render_rankings(&report, window, cx))
            };
        }
        scrolled(
            page_area("listening-content").child(content),
            &self.page_scroll,
        )
        .into_any_element()
    }

    fn render_period_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let tabs = segments(
            "listening-period",
            &Period::ALL.map(Period::label),
            Period::ALL
                .iter()
                .position(|period| *period == self.listening_period),
            |this, index, _, _| {
                this.listening_period = Period::ALL[index];
                this.refresh_page_facts();
            },
            self.studio_palette(),
            cx,
        );
        div().flex().child(tabs).into_any_element()
    }
}
