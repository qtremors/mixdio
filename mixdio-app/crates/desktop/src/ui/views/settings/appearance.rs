// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Theme, accent color, and motion.

use super::*;

impl MusicApp {
    pub(super) fn render_settings_appearance(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let preferences = &self.preferences;
        let current = match preferences {
            _ if preferences.follow_system => 0,
            _ if preferences.light_theme => 3,
            _ if preferences.oled_theme => 2,
            _ => 1,
        };
        let themes = segments(
            "theme",
            &["Match system", "Dark", "Black", "Light"],
            Some(current),
            |this, index, window, cx| {
                this.preferences.follow_system = index == 0;
                match index {
                    0 => {}
                    3 => this.preferences.light_theme = true,
                    _ => {
                        this.preferences.light_theme = false;
                        this.preferences.oled_theme = index == 2;
                    }
                }
                this.apply_theme(window, cx);
                this.persist_modes();
            },
            palette,
            cx,
        );

        let mut accents = div().flex().flex_wrap().gap_2();
        for (name, swatch) in [
            ("Red", 0xfa2d48u32),
            ("Blue", 0x4f8eff),
            ("Purple", 0xb36bff),
            ("Orange", 0xff9f2e),
            ("Teal", 0x2dd4bf),
            ("Green", 0x34d399),
            ("Neutral", 0xd4d4dc),
        ] {
            let active = self.preferences.accent == name;
            accents = accents.child(
                div()
                    .id(SharedString::from(format!("accent-chip-{name}")))
                    .cursor_pointer()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(if active {
                        cx.theme().primary
                    } else {
                        palette.hairline
                    })
                    .bg(if active {
                        cx.theme().primary.opacity(0.18)
                    } else {
                        palette.pill
                    })
                    .hover(|h| h.bg(palette.card_high))
                    .active(|h| h.bg(palette.pressed))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(10.)).rounded_full().bg(rgb(swatch)))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                cx.theme().primary
                            } else {
                                cx.theme().foreground
                            })
                            .child(name),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.preferences.accent = name.into();
                        this.apply_theme(window, cx);
                        this.persist_modes();
                    })),
            );
        }

        card("Appearance", "Colors, artwork, and movement.", palette, cx)
            .child(setting(
                "Theme",
                "Follow your system, or always use one",
                themes,
                cx,
            ))
            .child(divider(palette))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Accent color"),
                    )
                    .child(accents),
            )
            .child(divider(palette))
            .child(setting(
                "Show artwork in song lists",
                "Small covers beside each track",
                preference(
                    "artwork-toggle",
                    self.preferences.show_artwork,
                    |preferences| &mut preferences.show_artwork,
                    cx,
                ),
                cx,
            ))
            .child(divider(palette))
            .child(setting(
                "Reduce motion",
                "Show pages and panels at once, without animation",
                preference(
                    "reduce-motion",
                    self.preferences.reduce_motion,
                    |preferences| &mut preferences.reduce_motion,
                    cx,
                ),
                cx,
            ))
    }
}
