// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The side panel: what plays next, or the lyrics.

use super::{
    controls::*,
    scroll_area::{list_scrollbar, page_area, scrolled},
    *,
};

/// Height of a track in the side panel's queue.
const DRAWER_ROW: f32 = 54.;

impl MusicApp {
    pub(in crate::ui) fn open_drawer(&mut self, content: RightDrawer, cx: &mut Context<Self>) {
        self.right_drawer = Some(content);
        self.drawer_content = content;
        cx.notify();
    }

    /// Show or hide the lyrics or what plays next, wherever the window has them right now.
    pub(in crate::ui) fn toggle_beside(
        &mut self,
        content: RightDrawer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (page, beside) = match content {
            RightDrawer::Queue => (Page::Queue, Beside::Queue),
            RightDrawer::Lyrics => (Page::Lyrics, Beside::Lyrics),
        };
        if self.immersive {
            self.preferences.beside_artwork = if self.preferences.beside_artwork == beside {
                Beside::Nothing
            } else {
                beside
            };
            // The current line has moved on since it was last shown.
            self.lyric_index = None;
            self.lyric_follow = true;
            self.drawer_position = None;
            self.save_preferences_soon();
            cx.notify();
        } else if self.page == page && self.right_drawer.is_none() && !self.history.is_empty() {
            // The whole page shows it already.
            self.go_back(window, cx);
        } else if self.right_drawer == Some(content) {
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
            // As high as the bar of the page, and the line below.
            .h(px(61.))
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
                            .icon(Icon::new(IconName::Maximize))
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
                        round_button("drawer-close", Icon::new(IconName::X), "Close side panel")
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

    pub(in crate::ui) fn drawer_queue(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
            let place = Place {
                queue_index: current_idx,
                playlist: None,
            };
            let menu = MenuOf::track(&song, place, false);
            let mut now_card = div()
                .id("drawer-now-playing")
                .p_3()
                .rounded_2xl()
                .border_1()
                .border_color(palette.hairline)
                .flex()
                .items_center()
                .gap_3()
                .child(cover_element(Some(song.shown_cover()), 48., cx))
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
            list_col = list_col.child(popup::with_menu(now_card, menu, false, cx));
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
                    .child(list_scrollbar(&self.drawer_queue_scroll)),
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
        let mut col = page_area("drawer-lyrics-scroll")
            .px_4()
            .pt_4()
            .flex()
            .flex_col();

        if !self.has_lyrics() {
            col = col.child(nothing_here(
                IconName::Mic,
                "No lyrics for this track",
                "Place a matching .lrc, .ttml, or .txt file beside your audio track.",
                cx,
            ));
        } else if synced {
            let position = self.lyric_position();
            let active = active_line(&self.lyric_lines, position);
            let offset = self.lyric_offset();
            let lines = self.lyric_lines.clone();
            for (idx, line) in lines.iter().enumerate() {
                let is_active = active == Some(idx);
                let secs = line.seconds;
                let highlights: Vec<_> = if is_active {
                    line.words
                        .iter()
                        .filter(|word| word.seconds <= position)
                        .map(|word| {
                            (
                                word.start..word.end,
                                HighlightStyle {
                                    color: Some(cx.theme().foreground),
                                    ..Default::default()
                                },
                            )
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let text = if line.text.is_empty() {
                    "♪".to_owned()
                } else {
                    line.text.clone()
                };
                let aria = format!("Seek to {}: {text}", duration_label(secs + offset));
                let line = div()
                    .id(("drawer-lyric-line", idx))
                    .focusable()
                    .tab_index(0)
                    .key_context("CollectionCard")
                    .role(gpui_kit::accesskit::Role::Button)
                    .aria_label(aria)
                    .focus_visible(|d| d.bg(cx.theme().muted))
                    .cursor_pointer()
                    .rounded_xl()
                    .px(px(13.))
                    .py_1()
                    .text_base()
                    // One weight for every line, so none of them wraps differently when sung.
                    .font_weight(FontWeight::BOLD)
                    .when(is_active, |d| {
                        d.text_color(cx.theme().foreground.opacity(if highlights.is_empty() {
                            1.0
                        } else {
                            0.6
                        }))
                        .bg(cx.theme().primary.opacity(0.14))
                    })
                    .when(!is_active, |d| {
                        d.text_color(cx.theme().muted_foreground)
                            .hover(|h| h.text_color(cx.theme().foreground))
                    })
                    .child(StyledText::new(text).with_highlights(highlights))
                    .on_action(cx.listener(move |this, _: &ActivateCollection, _, cx| {
                        this.seek_to(secs + offset);
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.seek_to(secs + offset);
                        cx.notify();
                    }));
                // The gap belongs to the line, so that one scrolled to the top keeps its distance.
                col = col.child(div().pb_3().child(line));
            }
        } else {
            for line in self.lyric_plain_lines.iter() {
                col = col.child(
                    div()
                        .px(px(13.))
                        .pb_3()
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
        scrolled(col, &self.drawer_scroll).into_any_element()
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
        let menu = MenuOf::track(song, place, false);
        let drag = Drag {
            target: Target::Track(Arc::clone(song), place),
            title: song.title.clone().into(),
            count: 1,
        };
        let group = SharedString::from(format!("drawer-q-{index}"));
        let mark = cx.theme().primary;
        let aria = if song.artist.is_empty() {
            format!("Play {}", song.title)
        } else {
            format!("Play {} by {}", song.title, song.artist)
        };
        div()
            .id(("drawer-q-item", index))
            .focusable()
            .tab_index(0)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(aria)
            .focus_visible(|d| d.bg(palette.card_high))
            .group(group.clone())
            .w_full()
            .h(px(DRAWER_ROW))
            // Covers line up with that of the playing track above, which has a border.
            .px(px(13.))
            .rounded_xl()
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_3()
            .child(cover_element(Some(song.shown_cover()), 38., cx))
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
                            // The icon ends where the time did.
                            .right(px(-6.))
                            .invisible()
                            .group_hover(group, |d| d.visible())
                            .child(
                                Button::new(("drawer-remove", index))
                                    .ghost()
                                    .height(crate::ui::button::ENTRY)
                                    .icon(Icon::new(IconName::X))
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
            .map(|entry| dragging::draggable(entry, drag))
            .drag_over::<Drag>(move |row, _, _, _| row.bg(mark.opacity(0.3)))
            .on_drop(cx.listener(move |this, drag: &Drag, _, cx| {
                this.drop_on_queue(drag, Some(index));
                cx.notify();
            }))
            .on_action(cx.listener(move |this, _: &ActivateCollection, _, cx| {
                if this.queue.select(index).is_some() {
                    this.load_current();
                    this.queue_changed();
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.queue.select(index).is_some() {
                    this.load_current();
                    this.queue_changed();
                    cx.notify();
                }
            }))
            .map(|row| popup::with_menu(row, menu, false, cx))
            .map(|row| {
                motion::lights(
                    row,
                    if is_playing {
                        motion::Surface {
                            rest: mark.opacity(0.15),
                            over: mark.opacity(0.20),
                            held: mark.opacity(0.25),
                        }
                    } else {
                        palette.lit()
                    },
                )
            })
            .into_any_element()
    }
}
