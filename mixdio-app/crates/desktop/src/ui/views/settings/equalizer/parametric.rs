// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The bands of the parametric equalizer.

use super::*;
use crate::ui::button::ENTRY;
use mixdio_core::playback::effects::{FilterType, ParametricBand};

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

impl MusicApp {
    fn adjust_band(&mut self, index: usize, adjust: Adjust, cx: &mut Context<Self>) {
        self.change_effects(cx, |effects| {
            if let Some(band) = effects.parametric.get_mut(index) {
                adjust(band);
            }
        });
    }

    pub(super) fn parametric_equalizer(&self, cx: &mut Context<Self>) -> Div {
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
                        "AutoEq preset loaded: {} ({} filters)",
                        fx.parametric_profile,
                        fx.parametric.len()
                    )),
            );
        }
        for (index, band) in fx.parametric.iter().enumerate() {
            list = list.child(self.parametric_band(index, band, cx));
        }
        // Without the equalizer, the bands do nothing.
        let list = list.when(!fx.enabled, |bands| bands.opacity(0.5));
        div().flex().flex_col().gap_3().child(list).child(
            div().flex().child(
                Button::new("peq-add-band")
                    .icon(Icon::new(IconName::Plus))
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
                value: format!("{} dB", signed(band.gain_db)),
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
            .pl_3()
            .pr_2()
            .py_2()
            .rounded_xl()
            .bg(cx.theme().background)
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                Checkbox::new(("peq-on", index))
                    .accessibility_label(format!("Enable filter band {}", index + 1))
                    .checked(band.enabled)
                    .on_click(cx.listener(move |this, _: &bool, _, cx| {
                        this.adjust_band(index, |band| band.enabled = !band.enabled, cx);
                    })),
            )
            .child(
                Button::new(("peq-type", index))
                    .height(ENTRY)
                    .w(px(104.))
                    .label(band.filter_type.label())
                    .tooltip("Change the type of this filter")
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
        row.child(
            Button::new(("peq-del", index))
                .ghost()
                .height(ENTRY)
                .ml_auto()
                .icon(Icon::new(IconName::X))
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
                .height(ENTRY)
                .icon(Icon::new(if up { IconName::Plus } else { IconName::Minus }))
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
}
