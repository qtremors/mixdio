// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The tracks, artists, and albums played most in a period.

use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Ranking {
    Tracks,
    Artists,
    Albums,
}

impl MusicApp {
    pub(super) fn render_rankings(
        &self,
        report: &Report,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let mut lists = div().flex().flex_wrap().items_start().gap_3();
        for (kind, title, ranked) in [
            (Ranking::Tracks, "Top tracks", &report.top_tracks),
            (Ranking::Artists, "Top artists", &report.top_artists),
            (Ranking::Albums, "Top albums", &report.top_albums),
        ] {
            if ranked.is_empty() {
                continue;
            }
            let mut card = div()
                .flex_1()
                .min_w(px(270.))
                .p_3()
                .rounded_2xl()
                .bg(palette.card)
                .border_1()
                .border_color(palette.hairline)
                .flex()
                .flex_col()
                .child(
                    div()
                        .px_2()
                        .h(px(36.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_base().font_weight(FontWeight::BOLD).child(title))
                        .when(kind == Ranking::Tracks, |d| {
                            d.child(
                                Button::new("play-top-tracks")
                                    .height(crate::ui::button::ENTRY)
                                    .icon(crate::ui::assets::Solid::Play.icon())
                                    .label("Play all")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.play_top_tracks(0);
                                        cx.notify();
                                    })),
                            )
                        }),
                );
            for (index, item) in ranked.iter().enumerate() {
                card = card.child(self.render_ranked(kind, index, item, window, cx));
            }
            lists = lists.child(card);
        }
        lists.into_any_element()
    }

    fn render_ranked(
        &self,
        kind: Ranking,
        index: usize,
        item: &Ranked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let id = match kind {
            Ranking::Tracks => "top-track",
            Ranking::Artists => "top-artist",
            Ranking::Albums => "top-album",
        };
        // The favorite of the period gets large artwork; the rest stay compact.
        let first = index == 0;
        let row = div()
            .id((id, index))
            .h(px(if first { 84. } else { 48. }))
            .px_2()
            .rounded_xl()
            .flex()
            .items_center()
            .gap_3()
            .when(!first, |row| {
                row.child(
                    div()
                        // The names start where that of the favorite does.
                        .w(px(20.))
                        .flex_shrink_0()
                        .text_right()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child((index + 1).to_string()),
                )
            })
            .child(
                div()
                    .size(px(if first { 68. } else { 36. }))
                    .flex_shrink_0()
                    .child(if first || kind == Ranking::Artists {
                        collection_artwork(
                            item.cover.clone(),
                            if first { 68. } else { 36. },
                            kind == Ranking::Artists,
                            cx,
                        )
                    } else {
                        cover_element(item.cover.clone(), 36., cx)
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .when(first, |d| {
                                d.line_clamp(2).text_base().font_weight(FontWeight::BOLD)
                            })
                            .when(!first, |d| {
                                d.truncate().text_sm().font_weight(FontWeight::MEDIUM)
                            })
                            .child(item.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(item.subtitle.clone()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(count_label(item.plays, "play")),
            );
        // Music that left the library stays in the history but has nowhere to lead.
        if item.song_id.is_none() {
            return row.opacity(0.6).into_any_element();
        }
        let focus = self.collection_focus(
            &format!("{id}-{index}"),
            scrolling::FocusTarget::Body(2),
            window,
            cx,
        );
        let target = match kind {
            Ranking::Tracks => None,
            Ranking::Artists => Some(Page::Artist(item.title.clone())),
            Ranking::Albums => Some(Page::Album(item.title.clone(), item.subtitle.clone())),
        };
        let keyboard_target = target.clone();
        let open = move |this: &mut Self,
                         target: &Option<Page>,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            match target {
                Some(page) => this.navigate(page.clone(), window, cx),
                None => this.play_top_tracks(index),
            }
            cx.notify();
        };
        row.track_focus(&focus)
            .tab_index(0)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(match kind {
                Ranking::Tracks => format!("Play {}", item.title),
                _ => format!("Open {}", item.title),
            })
            .cursor_pointer()
            .focus_visible(|d| d.bg(palette.card_high))
            .on_action(
                cx.listener(move |this, _: &ActivateCollection, window, cx| {
                    open(this, &keyboard_target, window, cx)
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| open(this, &target, window, cx)))
            .map(|row| motion::lights(row, palette.lit()))
            .into_any_element()
    }

    /// Queue the most played tracks of the period, starting at a rank.
    fn play_top_tracks(&mut self, rank: usize) {
        let Some(report) = &self.listening_report else {
            return;
        };
        let find = |id: i64| self.snapshot.songs.iter().find(|song| song.id == id);
        let mut selected = 0;
        let mut songs = Vec::new();
        for (index, item) in report.top_tracks.iter().enumerate() {
            if index == rank {
                selected = songs.len();
            }
            songs.extend(item.song_id.and_then(find).cloned());
        }
        if songs.is_empty() {
            return;
        }
        self.queue.replace(songs, selected);
        self.selection.clear_queued();
        self.clear_undo_queue();
        self.load_current();
        self.queue_changed();
    }
}
