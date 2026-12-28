// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The equalizer: its curve, the graphic faders, and the parametric bands.

use super::*;
use mixdio_core::playback::effects::{Effects, EqMode, FREQUENCIES, FilterType, ParametricBand};

const CURVE_FREQS: [f64; 24] = [
    25., 31.5, 40., 50., 63., 80., 100., 125., 160., 200., 250., 315., 400., 500., 630., 800.,
    1000., 1600., 2500., 4000., 6300., 8000., 12500., 16000.,
];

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

/// Changes one band of the parametric equalizer.
type Adjust = fn(&mut ParametricBand);

/// A value of a parametric band with buttons that lower and raise it.
struct Step {
    id: &'static str,
    name: &'static str,
    value: String,
    width: f32,
    down: Adjust,
    up: Adjust,
}

fn cycle_filter_type(kind: FilterType) -> FilterType {
    match kind {
        FilterType::Peak => FilterType::LowShelf,
        FilterType::LowShelf => FilterType::HighShelf,
        FilterType::HighShelf => FilterType::LowPass,
        FilterType::LowPass => FilterType::HighPass,
        FilterType::HighPass => FilterType::Peak,
    }
}

fn preset_active(effects: &Effects, (_, bands, preamp): &(&str, [f32; 10], f32)) -> bool {
    let near = |(a, b): (&f32, &f32)| (a - b).abs() < 0.05;
    effects.enabled
        && effects.bands.iter().zip(bands).all(near)
        && near((&effects.preamp_db, preamp))
}

impl MusicApp {
    fn adjust_band(&mut self, index: usize, adjust: Adjust, cx: &mut Context<Self>) {
        self.change_effects(cx, |effects| {
            if let Some(band) = effects.parametric.get_mut(index) {
                adjust(band);
            }
        });
    }

    pub(super) fn render_equalizer(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let mode = self.preferences.audio_effects.mode;
        plain_card(palette)
            .child(self.equalizer_header(cx))
            .child(self.render_eq_curve(cx))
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
                switch(
                    "equalizer-enabled",
                    effects.enabled,
                    |this, on, cx| this.change_effects(cx, |effects| effects.enabled = on),
                    cx,
                )
                .label("Enable 64-bit Equalizer"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(segments(
                        "equalizer-mode",
                        &["10-Band Graphic", "Parametric (PEQ)"],
                        MODES.iter().position(|mode| *mode == effects.mode),
                        |this, index, _, cx| {
                            this.change_effects(cx, |effects| effects.mode = MODES[index]);
                        },
                        self.studio_palette(),
                        cx,
                    ))
                    .child(
                        Button::new("import-autoeq")
                            .small()
                            .rounded_full()
                            .icon(Icon::new(IconName::Download).size_3())
                            .label("Import AutoEQ .txt")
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
                    .small()
                    .rounded_full()
                    .px_3()
                    .label(preset.0)
                    .selected(active)
                    .when(active, |button| button.primary())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let effects = &mut this.preferences.audio_effects;
                        effects.enabled = true;
                        effects.mode = EqMode::Graphic;
                        effects.bands = preset.1;
                        effects.preamp_db = preset.2;
                        this.initialize_sound(window, cx);
                        this.persist_modes();
                        cx.notify();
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
            console = console.child(
                div()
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
                            .child(format!("{db:+.1}")),
                    )
                    .child(
                        div()
                            .h(px(140.))
                            .w(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Slider::new(&self.sound.bands[i])
                                    .vertical()
                                    .h(px(136.))
                                    .disabled(!fx.enabled),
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

    fn parametric_equalizer(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let fx = &self.preferences.audio_effects;
        let mut list = div().flex().flex_col().gap_2();
        if !fx.parametric_profile.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_xl()
                    .bg(palette.pill)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(format!(
                        "Loaded AutoEQ Profile: {} ({} filters)",
                        fx.parametric_profile,
                        fx.parametric.len()
                    )),
            );
        }
        for (index, band) in fx.parametric.iter().enumerate() {
            list = list.child(self.parametric_band(index, band, cx));
        }
        list.child(
            div().pt_1().child(
                Button::new("peq-add-band")
                    .small()
                    .rounded_full()
                    .icon(Icon::new(IconName::Plus).size_3())
                    .label("Add filter band")
                    .disabled(fx.parametric.len() >= 24)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_effects(cx, |effects| {
                            effects.parametric.push(ParametricBand::default());
                        });
                    })),
            ),
        )
    }

    fn parametric_band(&self, index: usize, band: &ParametricBand, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let only = self.preferences.audio_effects.parametric.len() < 2;
        let steps = [
            Step {
                id: "peq-frequency",
                name: "frequency",
                value: if band.freq_hz >= 1000. {
                    format!("{:.2} kHz", band.freq_hz / 1000.)
                } else {
                    format!("{:.0} Hz", band.freq_hz)
                },
                width: 72.,
                down: |band| band.freq_hz = (band.freq_hz * 0.88).clamp(20., 20_000.),
                up: |band| band.freq_hz = (band.freq_hz / 0.88).clamp(20., 20_000.),
            },
            Step {
                id: "peq-gain",
                name: "gain",
                value: format!("{:+.1} dB", band.gain_db),
                width: 64.,
                down: |band| band.gain_db = (band.gain_db - 0.5).clamp(-24., 24.),
                up: |band| band.gain_db = (band.gain_db + 0.5).clamp(-24., 24.),
            },
            Step {
                id: "peq-width",
                name: "Q (a higher one is narrower)",
                value: format!("Q {:.2}", band.q),
                width: 56.,
                down: |band| band.q = (band.q / 1.15).clamp(0.1, 20.),
                up: |band| band.q = (band.q * 1.15).clamp(0.1, 20.),
            },
        ];
        let mut row = div()
            .px_3()
            .py_2()
            .rounded_xl()
            .bg(cx.theme().background)
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .items_center()
            .gap_3()
            .child(
                Checkbox::new(("peq-on", index))
                    .checked(band.enabled)
                    .on_click(cx.listener(move |this, _: &bool, _, cx| {
                        this.adjust_band(index, |band| band.enabled = !band.enabled, cx);
                    })),
            )
            .child(
                Button::new(("peq-type", index))
                    .small()
                    .rounded_full()
                    .label(band.filter_type.short_label())
                    .tooltip("Filter type: peak, low shelf, high shelf, low pass, high pass")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.adjust_band(
                            index,
                            |band| band.filter_type = cycle_filter_type(band.filter_type),
                            cx,
                        );
                    })),
            );
        for step in steps {
            row = row.child(self.band_step(index, step, cx));
        }
        row.child(div().flex_1()).child(
            Button::new(("peq-del", index))
                .ghost()
                .small()
                .rounded_full()
                .icon(Icon::new(IconName::X).size_3())
                .accessibility_label("Remove band")
                .tooltip("Remove band")
                .disabled(only)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_effects(cx, |effects| {
                        if index < effects.parametric.len() {
                            effects.parametric.remove(index);
                        }
                    });
                })),
        )
    }

    fn band_step(&self, index: usize, step: Step, cx: &mut Context<Self>) -> Div {
        let button = |up: bool, adjust: Adjust, cx: &mut Context<Self>| {
            let label = format!("{} {}", if up { "Raise" } else { "Lower" }, step.name);
            Button::new((step.id, index * 2 + usize::from(up)))
                .ghost()
                .small()
                .rounded_full()
                .icon(Icon::new(if up { IconName::Plus } else { IconName::Minus }).size_3())
                .accessibility_label(label.clone())
                .tooltip(label)
                .on_click(cx.listener(move |this, _, _, cx| this.adjust_band(index, adjust, cx)))
        };
        div()
            .flex()
            .items_center()
            .child(button(false, step.down, cx))
            .child(
                div()
                    .w(px(step.width))
                    .text_center()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .child(step.value),
            )
            .child(button(true, step.up, cx))
    }

    fn render_eq_curve(&self, cx: &App) -> Div {
        let palette = self.studio_palette();
        let fx = &self.preferences.audio_effects;
        let max_h = 84.0f32;
        let mid_y = max_h * 0.5;
        let mut bars = div()
            .h(px(max_h))
            .w_full()
            .flex()
            .items_center()
            .gap(px(4.));
        for &freq in &CURVE_FREQS {
            let db = fx.magnitude_db(freq).clamp(-12.0, 12.0) as f32;
            let bar_h = ((db.abs() / 12.0) * (mid_y - 4.0)).max(2.0);
            let active = fx.enabled && db.abs() >= 0.1;
            let color = if !active {
                cx.theme().border
            } else if db > 0.0 {
                cx.theme().primary
            } else {
                palette.gold
            };
            bars = bars.child(
                div()
                    .flex_1()
                    .h_full()
                    .relative()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .h(px(bar_h))
                            .rounded_sm()
                            .bg(color)
                            .when(db > 0.1, |d| d.mb(px(bar_h)))
                            .when(db < -0.1, |d| d.mt(px(bar_h))),
                    ),
            );
        }
        div()
            .w_full()
            .p_4()
            .rounded_xl()
            .bg(cx.theme().background)
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("FREQUENCY RESPONSE · 64-BIT BIQUAD")
                    .child(if fx.is_bit_perfect_bypass() {
                        "Bit-Perfect Bypass"
                    } else if fx.enabled {
                        match fx.mode {
                            EqMode::Graphic => "Graphic EQ Active",
                            EqMode::Parametric => "Parametric EQ Active",
                        }
                    } else {
                        "EQ Off"
                    }),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(mid_y))
                            .h(px(1.))
                            .bg(palette.hairline),
                    )
                    .child(bars),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("25 Hz")
                    .child("100 Hz")
                    .child("400 Hz")
                    .child("1 kHz")
                    .child("4 kHz")
                    .child("16 kHz"),
            )
    }
}
