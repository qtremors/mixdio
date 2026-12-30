// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Theme, accent color, and motion.

use super::*;

impl MusicApp {
    pub(super) fn render_settings_appearance(&self, cx: &mut Context<Self>) -> Columns {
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
            cx,
        );

        let neutral_swatch = if self.preferences.light_theme {
            0x18181du32
        } else {
            0xd4d4dc
        };
        let mut accents = div().flex().flex_wrap().gap_2();
        for (name, swatch) in [
            ("Red", 0xfa2d48u32),
            ("Blue", 0x4f8eff),
            ("Purple", 0xb36bff),
            ("Orange", 0xff9f2e),
            ("Teal", 0x2dd4bf),
            ("Green", 0x34d399),
            ("Neutral", neutral_swatch),
        ] {
            let active = self.preferences.accent == name;
            accents = accents.child(
                Button::new(SharedString::from(format!("accent-chip-{name}")))
                    .accessibility_label(name)
                    .toggled(active)
                    .selected(active)
                    .border_color(if active {
                        cx.theme().primary
                    } else {
                        palette.hairline
                    })
                    .child(div().size(px(10.)).rounded_full().bg(rgb(swatch)))
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.preferences.accent = name.into();
                        this.apply_theme(window, cx);
                        this.persist_modes();
                    })),
            );
        }

        let looks = card("Appearance", "Colors and movement.", palette, cx)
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
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Accent color"),
                    )
                    .child(accents),
            )
            .child(divider(palette))
            .child(setting(
                "Reduce motion",
                "Show pages and panels at once, without animation",
                preference(
                    "reduce-motion",
                    "Reduce motion",
                    self.preferences.reduce_motion,
                    |preferences| &mut preferences.reduce_motion,
                    cx,
                ),
                cx,
            ));

        const BESIDE: [(&str, Beside); 3] = [
            ("Nothing", Beside::Nothing),
            ("Lyrics", Beside::Lyrics),
            ("Up next", Beside::Queue),
        ];
        let beside = segments(
            "beside-artwork",
            &BESIDE.map(|(label, _)| label),
            BESIDE
                .iter()
                .position(|(_, beside)| *beside == preferences.beside_artwork),
            |this, index, _, _| {
                this.preferences.beside_artwork = BESIDE[index].1;
                this.persist_modes();
            },
            cx,
        );
        let window = card(
            "Lists and player",
            "What there is to see beside the music.",
            palette,
            cx,
        )
        .child(setting(
            "Show artwork in song lists",
            "Small covers beside each track",
            preference(
                "artwork-toggle",
                "Show artwork in song lists",
                preferences.show_artwork,
                |preferences| &mut preferences.show_artwork,
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Compact sidebar",
            "Only icons, which leaves more room for the page",
            preference(
                "compact-sidebar",
                "Compact sidebar",
                preferences.compact_sidebar,
                |preferences| &mut preferences.compact_sidebar,
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Show the time left",
            "Count down beside the seek bar instead of showing the length",
            preference(
                "show-remaining",
                "Show the time left",
                preferences.show_remaining,
                |preferences| &mut preferences.show_remaining,
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Beside the artwork in fullscreen",
            "Without lyrics, the artwork takes the middle",
            beside,
            cx,
        ));
        Columns::new(vec![looks], vec![window])
    }
}
