// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Overview of tags and files that deserve attention, linking to the affected tracks.

use super::{
    scroll_area::{page_area, scrolled},
    *,
};
use mixdio_core::checkup::{Finding, Issue};

fn issue_icon(issue: Issue) -> IconName {
    match issue {
        Issue::Duplicates => IconName::Copy,
        Issue::SplitAlbums => IconName::DiscAlbum,
        Issue::Untagged => IconName::Tag,
        Issue::NoTrackNumber => IconName::Hash,
        Issue::NoArtwork => IconName::Image,
        Issue::NoGenre => IconName::AudioWaveform,
        Issue::NoYear => IconName::Calendar,
    }
}

impl MusicApp {
    pub(in crate::ui) fn render_checkup(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let findings = self.checkup.clone().unwrap_or_default();
        let mut area = page_area("checkup-content")
            .flex()
            .flex_wrap()
            .content_start()
            .gap_3();
        let mut offset = 0usize;
        if self.checkup.is_some() && findings.iter().all(|finding| finding.tracks == 0) {
            area = area.child(
                div()
                    .w_full()
                    .pb_1()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("No problems found."),
            );
            offset = 1;
        }
        for (index, finding) in findings.iter().enumerate() {
            area = area.child(self.render_finding(finding, index + offset, window, cx));
        }
        scrolled(area, &self.page_scroll).into_any_element()
    }

    fn render_finding(
        &self,
        finding: &Finding,
        body_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let issue = finding.issue;
        let clean = finding.tracks == 0;
        let (icon, foreground, background) = if clean {
            (IconName::Check, palette.emerald, palette.emerald_bg)
        } else {
            (issue_icon(issue), palette.gold, palette.gold_bg)
        };
        let count = if clean {
            "None".to_owned()
        } else {
            count_label(finding.tracks, "track")
        };
        let label = format!("{}: {count}", issue.title());
        let row = div()
            .id(SharedString::from(format!("issue-{issue:?}")))
            // Side by side where there is room for two.
            .flex_1()
            .min_w(px(480.))
            .p_4()
            .rounded_2xl()
            .bg(palette.card)
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .size(px(42.))
                    .rounded_full()
                    .bg(background)
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size_5().text_color(foreground)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(issue.title()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(issue.advice()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .when(clean, |d| d.text_color(cx.theme().muted_foreground))
                    .when(!clean, |d| d.font_weight(FontWeight::BOLD))
                    .child(count),
            );
        if clean {
            // Room for the arrow of the others, so that the numbers stay in one column.
            return row.child(div().size_4()).into_any_element();
        }
        let focus = self.collection_focus(
            &format!("issue-{issue:?}"),
            scrolling::FocusTarget::Body(body_index),
            window,
            cx,
        );
        row.track_focus(&focus)
            .tab_index(0)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .focus_visible(|d| d.border_color(cx.theme().primary))
            .child(
                Icon::new(IconName::ChevronRight)
                    .size_4()
                    .text_color(cx.theme().muted_foreground),
            )
            .on_action(
                cx.listener(move |this, _: &ActivateCollection, window, cx| {
                    this.navigate(Page::Issue(issue), window, cx)
                }),
            )
            .on_click(
                cx.listener(move |this, _, window, cx| {
                    this.navigate(Page::Issue(issue), window, cx)
                }),
            )
            .map(|row| motion::lights(row, palette.lit_from(palette.card)))
            .into_any_element()
    }
}
