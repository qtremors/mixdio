// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The side panel: what plays next, or the lyrics.

use super::{controls::*, *};

/// Height of a track in the side panel's queue.
const DRAWER_ROW: f32 = 54.;

impl MusicApp {
    pub(in crate::ui) fn open_drawer(&mut self, content: RightDrawer, cx: &mut Context<Self>) {
        self.right_drawer = Some(content);
        self.drawer_content = content;
        cx.notify();
    }

    pub(in crate::ui) fn toggle_drawer(&mut self, content: RightDrawer, cx: &mut Context<Self>) {
        if self.right_drawer == Some(content) {
            self.right_drawer = None;
            cx.notify();
        } else {
            self.open_drawer(content, cx);
        }
    }

    pub(in crate::ui) fn render_right_drawer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.drawer_content;
        let palette = self.studio_palette();

        let header = div()
            .h(px(60.))
            .px_4()
            .flex_shrink_0()
            .border_b_1()
            .border_color(palette.hairline)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(segments(
                "drawer-tab",
                &["Up Next", "Lyrics"],
                Some(usize::from(mode == RightDrawer::Lyrics)),
                |this, index, _, cx| {
                    this.open_drawer([RightDrawer::Queue, RightDrawer::Lyrics][index], cx);
                },
                palette,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("drawer-expand")
                            .ghost()
                            .small()
                            .rounded_full()
                            .icon(Icon::new(IconName::Maximize).size_3())
                            .accessibility_label("Open full view")
                            .tooltip("Open full page")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let target = match mode {
                                    RightDrawer::Queue => Page::Queue,
                                    RightDrawer::Lyrics => Page::Lyrics,
                                };
                                this.right_drawer = None;
                                this.navigate(target, window, cx);
                            })),
                    )
                    .child(
                        Button::new("drawer-close")
                            .ghost()
                            .small()
                            .rounded_full()
                            .icon(Icon::new(IconName::X).size_4())
                            .accessibility_label("Close side panel")
                            .tooltip("Close · Esc")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.right_drawer = None;
                                cx.notify();
                            })),
                    ),
            );

        let body = match mode {
            RightDrawer::Queue => self.drawer_queue(cx),
            RightDrawer::Lyrics => self.drawer_lyrics(cx),
        };

        div()
            .size_full()
            .bg(palette.card)
            .border_l_1()
            .border_color(palette.hairline)
            .flex()
            .flex_col()
            .child(header)
            .child(motion::enter(
                div().flex_1().min_h_0().flex().flex_col().child(body),
                match mode {
                    RightDrawer::Queue => "drawer-queue-enter",
                    RightDrawer::Lyrics => "drawer-lyrics-enter",
                },
                self.preferences.reduce_motion,
            ))
            .into_any_element()
    }

    fn drawer_queue(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.studio_palette();
        let active_tint = self.active_artwork_tint(cx);
        let light = self.preferences.light_theme;
        let current_idx = self.queue.current_index();
        let mut list_col = div()
            .flex_1()
            .min_h_0()
            .p_4()
            .pb_0()
            .flex()
            .flex_col()
            .gap_3();

        if let Some(song) = self.queue.current().cloned() {
            let mut now_card = div()
                .p_3()
                .rounded_2xl()
                .border_1()
                .border_color(palette.hairline)
                .flex()
                .items_center()
                .gap_3()
                .child(cover_element(song.cover.clone(), 48., cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(cx.theme().primary)
                                .child("NOW PLAYING"),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .child(song.title.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(song.artist.clone()),
                        ),
                );
            if let Some(tint) = active_tint {
                now_card = now_card.bg(linear_gradient(
                    135.,
                    linear_color_stop(tint.opacity(if light { 0.14 } else { 0.22 }), 0.0),
                    linear_color_stop(palette.card_high, 1.0),
                ));
            } else {
                now_card = now_card.bg(palette.card_high);
            }
            list_col = list_col.child(now_card);
        }

        if self.queue.is_empty() {
            list_col = list_col.child(nothing_here(
                IconName::ListMusic,
                "Queue is empty",
                "Play something, or drag tracks and albums here.",
                cx,
            ));
        } else {
            let up_next_header = div()
                .pt_1()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("UP NEXT · {}", self.queue_remaining())),
                )
                .child(self.queue_menu("drawer-queue-menu", cx));
            list_col = list_col.child(up_next_header);

            // The current track is shown above, and played ones stay on the queue page.
            let first = current_idx.map_or(0, |index| index + 1);
            if self.drawer_position != current_idx {
                self.drawer_position = current_idx;
                self.drawer_queue_scroll
                    .scroll_to_item(0, ScrollStrategy::Top);
            }
            let left = self.queue.len().saturating_sub(first);
            // Blank rows let the last track scroll clear of the dock.
            let ending = (columns::DOCK_SPACE / DRAWER_ROW).ceil() as usize;
            let view = cx.entity().downgrade();
            let items = uniform_list("drawer-queue", left + ending, move |range, _, cx| {
                view.update(cx, |this, cx| {
                    range
                        .map(|index| {
                            if index < left {
                                this.render_drawer_track(first + index, cx)
                            } else {
                                div().h(px(DRAWER_ROW)).into_any_element()
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            })
            .track_scroll(&self.drawer_queue_scroll)
            .size_full();
            list_col = list_col.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(items)
                    .child(Scrollbar::vertical(&self.drawer_queue_scroll)),
            );
        }
        // Anything dropped beside a track goes to the end.
        list_col
            .on_drop(cx.listener(|this, drag: &Drag, _, cx| {
                this.drop_on_queue(drag, None);
                cx.notify();
            }))
            .into_any_element()
    }

    fn drawer_lyrics(&self, cx: &mut Context<Self>) -> AnyElement {
        let synced = !self.lyric_lines.is_empty();
        let mut col = div()
            .id("drawer-lyrics-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_5()
            .pb(px(columns::DOCK_SPACE + 16.))
            .flex()
            .flex_col()
            .gap_3();

        if !synced && self.lyric_plain_lines.is_empty() {
            col = col.child(nothing_here(
                IconName::Mic,
                "No lyrics for this track",
                "Place a matching .lrc, .ttml, or .txt file beside your audio track.",
                cx,
            ));
        } else if synced {
            let active = active_line(&self.lyric_lines, self.lyric_position());
            let offset = self.lyric_offset();
            let lines = self.lyric_lines.clone();
            for (idx, line) in lines.iter().enumerate() {
                let is_active = active == Some(idx);
                let secs = line.seconds;
                let text = if line.text.is_empty() {
                    "♪".to_owned()
                } else {
                    line.text.clone()
                };
                col = col.child(
                    div()
                        .id(("drawer-lyric-line", idx))
                        .cursor_pointer()
                        .rounded_xl()
                        .px_2()
                        .py_1()
                        .text_base()
                        .when(is_active, |d| {
                            d.font_weight(FontWeight::EXTRA_BOLD)
                                .text_color(cx.theme().foreground)
                                .bg(cx.theme().primary.opacity(0.14))
                        })
                        .when(!is_active, |d| {
                            d.font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .hover(|h| h.text_color(cx.theme().foreground))
                        })
                        .child(text)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.seek_to(secs + offset);
                            cx.notify();
                        })),
                );
            }
        } else {
            for line in self.lyric_plain_lines.iter() {
                col = col.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().foreground.opacity(0.88))
                        .child(if line.is_empty() {
                            " ".to_owned()
                        } else {
                            line.clone()
                        }),
                );
            }
        }
        col.track_scroll(&self.drawer_scroll)
            .vertical_scrollbar(&self.drawer_scroll)
            .into_any_element()
    }

    fn render_drawer_track(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(song) = self.queue.get(index) else {
            return div().into_any_element();
        };
        let palette = self.studio_palette();
        let is_playing = self.queue.current_index() == Some(index);
        let place = Place {
            queue_index: Some(index),
            playlist: None,
        };
        let menu = self.track_menu(song, place, false, cx);
        let drag = Drag {
            target: Target::Track(Arc::clone(song), place),
            title: song.title.clone().into(),
            count: 1,
        };
        let group = SharedString::from(format!("drawer-q-{index}"));
        let mark = cx.theme().primary;
        div()
            .id(("drawer-q-item", index))
            .group(group.clone())
            .w_full()
            .h(px(DRAWER_ROW))
            .px_2()
            .rounded_xl()
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_3()
            .when(is_playing, |d| d.bg(cx.theme().primary.opacity(0.15)))
            .when(!is_playing, |d| {
                d.hover(|h| h.bg(palette.card_high))
                    .active(|h| h.bg(palette.pressed))
            })
            .child(cover_element(song.cover.clone(), 38., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .font_weight(if is_playing {
                                FontWeight::BOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .when(is_playing, |d| d.text_color(cx.theme().primary))
                            .child(song.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(song.artist.clone()),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .w(px(40.))
                    .flex()
                    .justify_end()
                    .items_center()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        div()
                            .group_hover(group.clone(), |d| d.invisible())
                            .child(duration_label(song.duration)),
                    )
                    .child(
                        rows::apart(div())
                            .absolute()
                            .right_0()
                            .invisible()
                            .group_hover(group, |d| d.visible())
                            .child(
                                Button::new(("drawer-remove", index))
                                    .ghost()
                                    .small()
                                    .rounded_full()
                                    .icon(Icon::new(IconName::X).size_3())
                                    .accessibility_label(format!(
                                        "Remove {} from the queue",
                                        song.title
                                    ))
                                    .tooltip("Remove from queue")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_from_queue(&[index]);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .on_drag(drag, Drag::preview)
            .drag_over::<Drag>(move |row, _, _, _| row.bg(mark.opacity(0.3)))
            .on_drop(cx.listener(move |this, drag: &Drag, _, cx| {
                this.drop_on_queue(drag, Some(index));
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.queue.select(index);
                this.load_current();
                this.queue_changed();
                cx.notify();
            }))
            .context_menu(menu)
            .into_any_element()
    }
}
