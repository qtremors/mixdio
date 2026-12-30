// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Lyrics that keep the current line in the middle. Variable-height rows keep complete lines
//! readable at every width.
use super::*;

impl MusicApp {
    pub(in crate::ui) fn render_lyrics(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.has_lyrics() {
            return self.render_empty(
                "No lyrics for this song",
                "Lyrics appear here when your track contains them. You can also place a matching .lrc, .ttml or .txt file beside your song.",
                IconName::Mic,
                None,
                cx,
            );
        }
        let length = self.lyrics_scroll.max_offset_for_scrollbar().y
            + self.lyrics_scroll.viewport_bounds().size.height
            - px(columns::DOCK_SPACE);
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .flex()
            .justify_center()
            .child(self.render_lyric_lines(false, window, cx))
            .child(
                // At the edge of the page and clear of the dock, like every other scrollbar.
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom(px(columns::DOCK_SPACE))
                    .w(px(16.))
                    .child(
                        Scrollbar::vertical(&self.lyrics_scroll)
                            .viewport_from_layout()
                            .scroll_size(size(px(16.), length)),
                    ),
            )
            .into_any_element()
    }

    /// Timing and editing are occasional tasks, so their controls stay hidden until asked for.
    pub(in crate::ui) fn lyric_tools_button(&self, cx: &mut Context<Self>) -> Button {
        let label = if self.lyric_tools {
            "Hide lyric options"
        } else {
            "Lyric options"
        };
        Button::new("lyric-tools")
            .ghost()
            .icon(Icon::new(IconName::Settings2))
            .selected(self.lyric_tools)
            .toggled(self.lyric_tools)
            .accessibility_label(label)
            .tooltip(label)
            .on_click(cx.listener(|this, _, _, cx| {
                this.lyric_tools = !this.lyric_tools;
                cx.notify();
            }))
    }

    /// Bring the current line closer to the middle with each frame.
    fn center_lyrics(&mut self, window: &mut Window) {
        let Some(index) = self.lyric_index.filter(|_| self.lyric_follow) else {
            return;
        };
        let view = self.lyrics_scroll.viewport_bounds();
        if view.size.height <= px(0.) {
            window.request_animation_frame();
            return;
        }
        let Some(line) = self.lyrics_scroll.bounds_for_item(index) else {
            self.lyrics_scroll.scroll_to_reveal_item(index);
            window.request_animation_frame();
            return;
        };
        let distance = line.center().y - view.center().y;
        if distance.abs() < px(1.) {
            self.lyric_step = None;
            return;
        }
        // The same speed on every screen, whatever its refresh rate.
        let now = Instant::now();
        let step = self.lyric_step.replace(now).map_or(1. / 60., |last| {
            now.saturating_duration_since(last).as_secs_f32().min(0.1)
        });
        let far = distance.abs() > view.size.height;
        self.lyrics_scroll
            .scroll_by(if self.preferences.reduce_motion || far {
                distance
            } else {
                distance * (1. - (-10. * step).exp())
            });
        window.request_animation_frame();
    }

    /// Lyric lines for the lyrics page, or in larger type for fullscreen.
    pub(in crate::ui) fn render_lyric_lines(
        &mut self,
        large: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let synced = !self.lyric_lines.is_empty();
        if synced {
            self.center_lyrics(window);
        }
        // Space before the first and after the last line lets both reach the middle.
        let half = if synced {
            f32::from(window.viewport_size().height) * if large { 0.45 } else { 0.3 }
        } else if large {
            72.
        } else {
            16.
        };
        let last = if synced {
            self.lyric_lines.len()
        } else {
            self.lyric_plain_lines.len()
        }
        .saturating_sub(1);
        let below = if large {
            half
        } else {
            half + columns::DOCK_SPACE
        };
        let lines = self.lyric_lines.clone();
        let plain = self.lyric_plain_lines.clone();
        let active = active_line(&lines, self.lyric_position());
        let position = self.lyric_position();
        let offset = self.lyric_offset();
        let this = cx.entity().downgrade();
        let lyrics = list(self.lyrics_scroll.clone(), move |index, window, cx| {
            this.update(cx, |this, cx| {
                let seconds = lines.get(index).map(|line| line.seconds);
                let text = if synced {
                    lines.get(index).map(|line| line.text.clone())
                } else {
                    plain.get(index).cloned()
                }
                .unwrap_or_default();
                let is_active = active == Some(index);
                let highlights: Vec<_> = if is_active {
                    lines
                        .get(index)
                        .into_iter()
                        .flat_map(|line| line.words.iter())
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
                let display_text = if text.is_empty() {
                    if synced {
                        "♪".to_owned()
                    } else {
                        " ".to_owned()
                    }
                } else {
                    text
                };
                let aria = if let Some(secs) = seconds {
                    format!(
                        "Seek to {}: {}",
                        duration_label(secs + offset),
                        display_text
                    )
                } else {
                    display_text.clone()
                };
                let focus = seconds.map(|_| {
                    this.collection_focus(
                        &format!("lyric-{}-{index}", this.page_revision),
                        super::super::scrolling::FocusTarget::Lyric(index),
                        window,
                        cx,
                    )
                });
                let line = div()
                    .id(("lyric", index))
                    .w_full()
                    .px_5()
                    .rounded_xl()
                    .when(synced, |d| {
                        // One weight for every line, so none of them wraps differently when sung.
                        d.py_2()
                            .cursor_pointer()
                            .font_weight(FontWeight::BOLD)
                            .hover(|d| d.text_color(cx.theme().foreground.opacity(0.7)))
                    })
                    .when(!synced, |d| d.py_1().font_weight(FontWeight::MEDIUM))
                    .text_size(px(match (large, synced) {
                        (true, true) => 30.,
                        (true, false) => 20.,
                        (false, true) => 24.,
                        (false, false) => 17.,
                    }))
                    .line_height(relative(1.35))
                    .text_color(if is_active || !synced {
                        cx.theme().foreground.opacity(if highlights.is_empty() {
                            0.95
                        } else {
                            0.6
                        })
                    } else {
                        // Lines fade with distance, unless the listener scrolls to read them.
                        let distance = active.map_or(index, |active| active.abs_diff(index));
                        cx.theme().foreground.opacity(if this.lyric_follow {
                            (0.48 - 0.07 * distance as f32).max(0.16)
                        } else {
                            0.45
                        })
                    })
                    .when_some(focus, |d, focus| {
                        d.track_focus(&focus)
                            .tab_index(0)
                            .key_context("CollectionCard")
                            .role(gpui_kit::accesskit::Role::Button)
                            .aria_label(aria)
                            .focus(|d| d.bg(cx.theme().muted))
                    })
                    .child(StyledText::new(display_text).with_highlights(highlights))
                    .when_some(seconds, |d, seconds| {
                        d.on_action(cx.listener(move |this, _: &ActivateCollection, _, cx| {
                            this.seek_to(seconds + offset);
                            this.lyric_follow = true;
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.seek_to(seconds + offset);
                            this.lyric_follow = true;
                            cx.notify();
                        }))
                    });
                div()
                    .w_full()
                    .when(index == 0, |d| d.pt(px(half)))
                    .when(index == last, |d| d.pb(px(below)))
                    .child(line)
                    .into_any_element()
            })
            .unwrap_or_else(|_| div().into_any_element())
        })
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .max_w(px(760.))
            .child(lyrics)
            .when(synced && !self.lyric_follow, |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(if large {
                            24.
                        } else {
                            columns::DOCK_SPACE + 12.
                        }))
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(
                            Button::new("follow-lyrics")
                                .label("Follow lyrics")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.lyric_follow = true;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .into_any_element()
    }
}
