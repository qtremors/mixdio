// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Everything that shapes the sound besides the equalizer.

use super::*;
use mixdio_core::playback::effects::{CrossfeedMode, Effects};

impl MusicApp {
    pub(super) fn render_settings_sound(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.render_equalizer(cx))
            .child(self.crossfeed_and_dynamics(cx))
    }

    fn crossfeed_and_dynamics(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let fx = &self.preferences.audio_effects;
        let crossfeed = segments(
            "crossfeed-mode",
            &CrossfeedMode::ALL.map(CrossfeedMode::label),
            CrossfeedMode::ALL
                .iter()
                .position(|mode| *mode == fx.crossfeed),
            |this, index, _, cx| {
                this.change_effects(cx, |effects| effects.crossfeed = CrossfeedMode::ALL[index]);
            },
            palette,
            cx,
        );

        let balance_label = if fx.balance.abs() < 0.02 {
            "Center".into()
        } else if fx.balance < 0. {
            format!("{:.0}% L", -fx.balance * 100.)
        } else {
            format!("{:.0}% R", fx.balance * 100.)
        };

        let mut sliders = div().flex().flex_col().gap_3();
        for (label, input, value) in [
            (
                "Preamp",
                &self.sound.preamp,
                format!("{:+.1} dB", fx.preamp_db),
            ),
            ("Balance", &self.sound.balance, balance_label),
            (
                "Playback speed",
                &self.sound.speed,
                format!("{:.2}×", self.preferences.playback_speed),
            ),
        ] {
            sliders = sliders.child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .w(px(110.))
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(label),
                    )
                    .child(div().flex_1().child(Slider::new(input).horizontal()))
                    .child(
                        div()
                            .w(px(68.))
                            .text_right()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(value),
                    ),
            );
        }

        card(
            "Headphone Crossfeed & Dynamics",
            "BS2B acoustic crossfeed blends low frequencies naturally across stereo channels to reduce headphone listening fatigue.",
            palette,
            cx,
        )
        .child(div().flex().child(crossfeed))
        .child(
            switch(
                "soft-limiter-toggle",
                fx.soft_limiter,
                |this, on, cx| this.change_effects(cx, |effects| effects.soft_limiter = on),
                cx,
            )
            .label("Soft-knee peak limiter (prevents digital clipping when boosting EQ)"),
        )
        .child(divider(palette))
        .child(sliders)
        .child(
            div().flex().justify_end().child(
                Button::new("reset-sound")
                    .ghost()
                    .small()
                    .rounded_full()
                    .label("Reset all DSP to bit-perfect bypass")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.preferences.audio_effects = Effects::default();
                        this.preferences.playback_speed = 1.;
                        this.initialize_sound(window, cx);
                        this.persist_modes();
                        cx.notify();
                    })),
            ),
        )
    }
}
