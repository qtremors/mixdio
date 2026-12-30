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
        let page = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.render_period_tabs(cx));
        let Some(report) = self.listening_report.clone() else {
            return page.into_any_element();
        };
        if report.is_empty() {
            let (title, detail) = if !self.preferences.remember_listening {
                (
                    "Listening history is off",
                    "Turn it on in Settings, under Playback, to see what you listen to.",
                )
            } else if report.since.is_some() {
                ("Nothing in this period", "Try a longer one.")
            } else {
                (
                    "Nothing played yet",
                    "Plays are counted from now on, and stored only on this computer.",
                )
            };
            return page
                .child(self.render_empty(title, detail, IconName::Headphones, None, cx))
                .into_any_element();
        }
        let area = page_area("listening-content")
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_listening_totals(&report, cx))
            .child(self.render_activity(&report, cx))
            .child(self.render_rankings(&report, window, cx));
        page.child(scrolled(area, &self.page_scroll))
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
                this.page_scroll.set_offset(point(px(0.), px(0.)));
                this.refresh_page_facts();
            },
            cx,
        );
        div()
            .flex_shrink_0()
            .px_8()
            .pb_4()
            .flex()
            .child(tabs)
            .into_any_element()
    }
}
