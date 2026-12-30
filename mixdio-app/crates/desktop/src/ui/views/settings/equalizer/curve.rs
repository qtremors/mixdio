// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What the equalizer does to every frequency, drawn as a curve.

use super::*;
use gpui_kit::{canvas, fill, point, relative, size};

const LOWEST: f64 = 20.;
const HIGHEST: f64 = 20_000.;
/// Frequencies that are worked out. The curve is straight in between, which nobody sees.
const SAMPLES: usize = 200;
const HEIGHT: f32 = 112.;
const LINE: f32 = 2.;
/// Height of the text beside and below it.
const LABEL: f32 = 16.;
/// The bands of the graphic equalizer, so the curve and the faders read alike.
const MARKS: [(f64, &str); 10] = [
    (31.25, "31"),
    (62.5, "62"),
    (125., "125"),
    (250., "250"),
    (500., "500"),
    (1000., "1k"),
    (2000., "2k"),
    (4000., "4k"),
    (8000., "8k"),
    (16_000., "16k"),
];

/// The frequency at a place between the left (0) and right (1) end.
fn frequency_at(place: f64) -> f64 {
    LOWEST * (HIGHEST / LOWEST).powf(place)
}

fn place_of(frequency: f64) -> f64 {
    (frequency / LOWEST).ln() / (HIGHEST / LOWEST).ln()
}

/// The highest level the curve has room for. Strong filters get twice the usual range.
fn range_of(levels: &[f64]) -> f64 {
    let highest = levels.iter().fold(0., |most: f64, db| most.max(db.abs()));
    if highest > 12.5 { 24. } else { 12. }
}

/// The level at a place between the ends, straight between the nearest two samples.
fn level_at(levels: &[f64], place: f64) -> f64 {
    let Some(last) = levels.len().checked_sub(1) else {
        return 0.;
    };
    let exact = place.clamp(0., 1.) * last as f64;
    let before = exact as usize;
    let after = (before + 1).min(last);
    levels[before] + (levels[after] - levels[before]) * exact.fract()
}

/// Draw the curve as upright strips, as wide as the dots of the screen.
///
/// Strips of the same height become one, so a flat curve costs a single one.
fn paint_curve(
    levels: &[f64],
    range: f64,
    color: Hsla,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let dot = 1. / window.scale_factor();
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let y_at = |x: f32| {
        let level = level_at(levels, f64::from(x / width)) / range;
        let y = height * 0.5 * (1. - level.clamp(-1., 1.) as f32);
        // Whole dots keep the strips together and the line sharp.
        (y / dot).round() * dot
    };
    let mut strip = |from: f32, to: f32, top: f32, bottom: f32, color: Hsla| {
        window.paint_quad(fill(
            Bounds::new(
                bounds.origin + point(px(from), px(top)),
                size(px(to - from), px(bottom - top)),
            ),
            color,
        ));
    };
    let (middle, half) = (height * 0.5, LINE * 0.5);
    let columns = (width / dot) as usize;
    let (mut start, mut before, mut y) = (0., y_at(0.), y_at(0.));
    for column in 1..=columns {
        let x = column as f32 * dot;
        let next = y_at(x);
        if next == y && column < columns {
            continue;
        }
        strip(start, x, y.min(middle), y.max(middle), color.opacity(0.16));
        // Reaching back to the last height keeps a steep line whole.
        strip(
            start,
            (start + dot).min(x),
            y.min(before) - half,
            y.max(before) + half,
            color,
        );
        strip(start, x, y - half, y + half, color);
        (start, before, y) = (x, y, next);
    }
}

impl MusicApp {
    pub(super) fn equalizer_curve(&self, cx: &App) -> Div {
        let palette = self.studio_palette();
        let effects = &self.preferences.audio_effects;
        let last = (SAMPLES - 1) as f64;
        let frequencies: Vec<f64> = (0..SAMPLES)
            .map(|index| frequency_at(index as f64 / last))
            .collect();
        let levels = effects.response(&frequencies);
        let range = range_of(&levels);
        let color = if effects.enabled {
            cx.theme().primary
        } else {
            cx.theme().muted_foreground
        };
        let small = || {
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_xs()
                .line_height(px(LABEL))
                .text_color(cx.theme().muted_foreground)
        };
        let line = || div().absolute().bg(palette.hairline);
        let mut plot = div().relative().h(px(HEIGHT)).w_full();
        let mut names = div().relative().h_4().w_full();
        for (frequency, name) in MARKS {
            let place = relative(place_of(frequency) as f32);
            plot = plot.child(line().left(place).top_0().bottom_0().w(px(1.)));
            names = names.child(
                small()
                    .absolute()
                    .left(place)
                    .w_10()
                    .ml_neg_5()
                    .text_center()
                    .child(name),
            );
        }
        for height in [0., 0.5, 1.] {
            plot = plot.child(line().top(relative(height)).left_0().right_0().h(px(1.)));
        }
        let plot = plot.child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| paint_curve(&levels, range, color, bounds, window),
            )
            .absolute()
            .size_full(),
        );
        div()
            .w_full()
            .p_4()
            .rounded_xl()
            .bg(cx.theme().background)
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .gap_3()
            .child(
                // Each level stands in the middle of its line.
                div()
                    .h(px(HEIGHT + LABEL))
                    .my(px(-LABEL / 2.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .items_end()
                    .child(small().child(format!("+{range} dB")))
                    .child(small().child("0 dB"))
                    .child(small().child(format!("−{range} dB"))),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(plot)
                    .child(names),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn frequencies_stand_where_their_marks_are() {
        for (frequency, _) in MARKS {
            assert!((frequency_at(place_of(frequency)) / frequency - 1.).abs() < 1e-9);
        }
        assert_eq!((place_of(LOWEST), place_of(HIGHEST)), (0., 1.));
    }

    #[test]
    fn levels_are_straight_between_samples_and_strong_ones_get_more_room() {
        let levels = [0., 10., -14.];
        assert_eq!(level_at(&levels, 0.25), 5.);
        assert_eq!(level_at(&levels, 1.), -14.);
        assert_eq!(level_at(&[], 0.5), 0.);
        assert_eq!((range_of(&levels), range_of(&levels[..2])), (24., 12.));
    }
}
