// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Everything that shapes the sound besides the equalizer.

use super::*;
use mixdio_core::playback::effects::{CrossfeedMode, Effects};

/// A double click anywhere on a control puts its neutral value back.
pub(super) fn resettable(
    control: Div,
    reset: impl Fn(&mut Preferences) + 'static,
    cx: &mut Context<MusicApp>,
) -> Div {
    control.capture_any_mouse_down(
        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
            if event.button == MouseButton::Left && event.click_count == 2 {
                this.set_sound(&reset, window, cx);
                cx.stop_propagation();
            }
        }),
    )
}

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
        let rows: [(_, _, _, fn(&mut Preferences)); 3] = [
            (
                "Preamp",
                &self.sound.preamp,
                format!("{:+.1} dB", fx.preamp_db),
                |preferences| preferences.audio_effects.preamp_db = 0.,
            ),
            (
                "Balance",
                &self.sound.balance,
                balance_label,
                |preferences| preferences.audio_effects.balance = 0.,
            ),
            (
                "Playback speed",
                &self.sound.speed,
                format!("{:.2}×", self.preferences.playback_speed),
                |preferences| preferences.playback_speed = 1.,
            ),
        ];
        for (label, input, value, reset) in rows {
            sliders = sliders.child(
                resettable(div(), reset, cx)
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
            "Headphones and peaks",
            "Crossfeed lets each ear hear a little of the other side, as with speakers, which makes headphones less tiring.",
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
            .label("Limit peaks, so a boosted equalizer does not distort"),
        )
        .child(divider(palette))
        .child(sliders)
        .child(
            div().flex().items_center().justify_between().child(hint("Double-click a fader or slider to reset it.", cx)).child(
                Button::new("reset-sound")
                    .ghost()
                    .small()
                    .rounded_full()
                    .label("Reset all sound settings")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let reset = |preferences: &mut Preferences| {
                            preferences.audio_effects = Effects::default();
                            preferences.playback_speed = 1.;
                        };
                        this.set_sound(reset, window, cx);
                    })),
            ),
        )
    }
}
