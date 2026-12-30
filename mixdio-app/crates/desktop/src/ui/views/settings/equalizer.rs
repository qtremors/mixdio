// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The equalizer: its switches, presets, and graphic faders.

mod curve;
mod parametric;

use super::{sound::resettable, *};
use mixdio_core::playback::effects::{Effects, EqMode, FREQUENCIES};

/// Name, bands, and preamp.
const PRESETS: [(&str, [f32; 10], f32); 5] = [
    ("Flat", [0.; 10], 0.),
    ("Bass", [6., 5., 3., 1., 0., 0., 0., 0., 0., 0.], -6.),
    ("Vocal", [-2., -2., -1., 0., 2., 3., 3., 1., 0., -1.], -3.),
    ("Bright", [0., 0., 0., 0., 0., 1., 2., 3., 4., 4.], -4.),
    (
        "Harman",
        [3.5, 2.5, 1.0, -0.5, 0., 0.5, 1.5, 2.5, 1.0, 0.],
        -3.5,
    ),
];

/// A level with its sign, which nothing at all does not have.
pub(super) fn signed(db: f32) -> String {
    if db.abs() < 0.05 {
        "0.0".into()
    } else {
        format!("{db:+.1}")
    }
}

fn preset_active(effects: &Effects, (_, bands, preamp): &(&str, [f32; 10], f32)) -> bool {
    let near = |(a, b): (&f32, &f32)| (a - b).abs() < 0.05;
    effects.enabled
        && effects.bands.iter().zip(bands).all(near)
        && near((&effects.preamp_db, preamp))
}

impl MusicApp {
    pub(super) fn render_equalizer(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let mode = self.preferences.audio_effects.mode;
        plain_card(palette)
            .child(self.equalizer_header(cx))
            .child(self.equalizer_curve(cx))
            .child(match mode {
                EqMode::Graphic => self.graphic_equalizer(cx),
                EqMode::Parametric => self.parametric_equalizer(cx),
            })
    }

    fn equalizer_header(&self, cx: &mut Context<Self>) -> Div {
        const MODES: [EqMode; 2] = [EqMode::Graphic, EqMode::Parametric];
        let effects = &self.preferences.audio_effects;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    // Pressing the switch leaves the focus where it was, like that of a button.
                    .capture_any_mouse_down(|event, window, _| {
                        if event.button == MouseButton::Left {
                            window.prevent_default();
                        }
                    })
                    .child(switch(
                        "equalizer-enabled",
                        "Equalizer",
                        effects.enabled,
                        |this, on, cx| this.change_effects(cx, |effects| effects.enabled = on),
                        cx,
                    ))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .child("Equalizer"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(segments(
                        "equalizer-mode",
                        &["Graphic, 10 bands", "Parametric"],
                        MODES.iter().position(|mode| *mode == effects.mode),
                        |this, index, _, cx| {
                            this.change_effects(cx, |effects| effects.mode = MODES[index]);
                        },
                        cx,
                    ))
                    .child(
                        Button::new("import-autoeq")
                            .icon(Icon::new(IconName::Download))
                            .label("Import AutoEq preset…")
                            .disabled(self.picking_file)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_file(file_tasks::FileTask::ImportAutoEq);
                                cx.notify();
                            })),
                    ),
            )
    }

    fn graphic_equalizer(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let fx = &self.preferences.audio_effects;
        let mut presets = div().flex().flex_wrap().items_center().gap_2();
        for (index, preset) in PRESETS.iter().enumerate() {
            let active = preset_active(fx, preset);
            presets = presets.child(
                Button::new(("eq-preset", index))
                    .label(preset.0)
                    .selected(active)
                    .when(active, |button| button.primary())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let choose = |preferences: &mut Preferences| {
                            let effects = &mut preferences.audio_effects;
                            effects.enabled = true;
                            effects.mode = EqMode::Graphic;
                            effects.bands = preset.1;
                            effects.preamp_db = preset.2;
                        };
                        this.set_sound(choose, window, cx);
                    })),
            );
        }

        // 10-channel vertical studio mixing console faders.
        let mut console = div()
            .w_full()
            .px_3()
            .py_4()
            .rounded_xl()
            .bg(cx.theme().background)
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .items_stretch()
            .justify_between()
            .gap_1();
        for (i, frequency) in FREQUENCIES.iter().enumerate() {
            let db = fx.bands[i];
            let db_color = if !fx.enabled || db.abs() < 0.05 {
                cx.theme().muted_foreground
            } else if db > 0.0 {
                cx.theme().primary
            } else {
                palette.gold
            };
            let freq_label = if *frequency >= 1000. {
                format!("{}k", (*frequency / 1000.) as i32)
            } else {
                format!("{}", *frequency as i32)
            };
            let band_name = if *frequency >= 1000. {
                format!("{} kHz equalizer band", (*frequency / 1000.) as i32)
            } else {
                format!("{} Hz equalizer band", *frequency as i32)
            };
            let column = if fx.enabled {
                resettable(
                    div(),
                    move |preferences| preferences.audio_effects.bands[i] = 0.,
                    cx,
                )
            } else {
                div()
            };
            console = console.child(
                column
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(db_color)
                            .child(signed(db)),
                    )
                    .child(
                        div()
                            .h(px(140.))
                            .w(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div().h(px(128.)).child(
                                    Slider::new(&self.sound.bands[i])
                                        .vertical()
                                        .neutral(0.5)
                                        .accessibility_label(band_name)
                                        .disabled(!fx.enabled),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(freq_label),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(presets)
            // Without the equalizer, the bands do nothing.
            .child(console.when(!fx.enabled, |bands| bands.opacity(0.5)))
    }
}
