// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Every slider of the app. The line grows a little under the pointer, and what it shows glides to a
//! place it was sent to, while it stays right under the pointer when it is dragged.

use super::{
    motion::{DIM, Follow, LIGHT},
    *,
};
use gpui_kit::base::slider::{Slider as Base, SliderIndicator, SliderThumb, SliderTrack};
use gpui_kit::component::slider::SliderState;

/// How thick the line is by itself, and under the pointer.
const LINE: f32 = 4.;
const LINE_OVER: f32 = 6.;
/// Size of the knob, and how much of it is there before it is pointed at.
const KNOB: f32 = 14.;
const KNOB_REST: f32 = 0.86;
/// Where the pointer takes hold of the knob, and of the line.
const REACH: f32 = 24.;
/// How long the knob takes to where the line was pressed.
const GLIDE: Duration = Duration::from_millis(160);
/// Music that plays moves in smaller steps than this, and those are taken at once.
const STEP: f32 = 0.01;

#[derive(IntoElement)]
pub(super) struct Slider {
    state: Entity<SliderState>,
    axis: Axis,
    fill: Option<Hsla>,
    neutral: Option<f32>,
    label: Option<SharedString>,
    quiet: bool,
    disabled: bool,
}

/// What a slider remembers from frame to frame.
struct Grip {
    focus: FocusHandle,
    over: bool,
    held: bool,
    light: Follow<f32>,
    place: Follow<f32>,
}

impl Slider {
    pub fn new(state: &Entity<SliderState>) -> Self {
        Self {
            state: state.clone(),
            axis: Axis::Horizontal,
            fill: None,
            neutral: None,
            label: None,
            quiet: false,
            disabled: false,
        }
    }

    pub fn vertical(mut self) -> Self {
        self.axis = Axis::Vertical;
        self
    }

    pub fn fill(mut self, fill: Hsla) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Filled from here, a fraction of its length, instead of from its start. For what is changed in
    /// both directions.
    pub fn neutral(mut self, neutral: f32) -> Self {
        self.neutral = Some(neutral);
        self
    }

    /// Accessible name read out for this slider.
    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Without a knob until it is pointed at, for what is in view all the time.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            state,
            axis,
            disabled,
            label,
            ..
        } = self;
        let upright = axis == Axis::Vertical;
        let (value, numeric_value, min_value, max_value, step_value) = {
            let s = state.read(cx);
            (
                s.percentage().end,
                f64::from(s.value().end()),
                f64::from(s.min_value()),
                f64::from(s.max_value()),
                f64::from(s.step_value()),
            )
        };
        let id = ElementId::from(("fader", state.entity_id()));
        let grip = window.use_keyed_state(id.clone(), cx, |_, cx| Grip {
            focus: cx.focus_handle().tab_stop(true).tab_index(0),
            over: false,
            held: false,
            light: Follow::new(0.),
            place: Follow::new(value),
        });
        let focus = grip.read(cx).focus.clone();
        let focused = !disabled && focus.is_focused(window);
        let (reduced, now) = (cx.reduce_motion(), Instant::now());
        let dragged = cx.has_active_drag();
        let (light, place, moving) = grip.update(cx, |grip, _| {
            let lit = !disabled && (grip.over || grip.held || focused);
            let (light, pace) = if lit { (1., LIGHT) } else { (0., DIM) };
            let light = grip.light.toward(light, pace, reduced, now);
            let near = (value - grip.place.aim()).abs() < STEP && !grip.place.moving();
            if near || (grip.held && dragged) {
                grip.place = Follow::new(value);
            }
            let place = grip.place.toward(value, GLIDE, reduced, now);
            (light, place, grip.light.moving() || grip.place.moving())
        });
        if moving {
            window.request_animation_frame();
        }

        let theme = cx.theme();
        let ring = theme.ring;
        let fill = self.fill.unwrap_or(theme.primary);
        let ground = theme
            .foreground
            .opacity(if theme.mode.is_dark() { 0.16 } else { 0.13 });
        let edge = hsla(0., 0., 0., 0.12);
        let thick = LINE + (LINE_OVER - LINE) * light;
        let seen = if self.quiet { light } else { 1. };
        let knob = KNOB * (KNOB_REST + (1. - KNOB_REST) * light);
        let along = relative(place);

        let filled = div().absolute().rounded_full().bg(fill);
        let neutral = self.neutral.unwrap_or(0.);
        let (from, much) = (
            relative(place.min(neutral)),
            relative((place - neutral).abs()),
        );
        let filled = if upright {
            filled.bottom(from).w_full().h(much)
        } else {
            filled.left(from).h_full().w(much)
        };
        // Without a knob, one at its neutral place would show nothing at all.
        let knobless = disabled && self.neutral.is_none();
        let knob = SliderThumb::new(&state)
            .axis(axis)
            .disabled(disabled)
            .absolute()
            .size(px(REACH))
            .flex()
            .items_center()
            .justify_center()
            .map(|knob| {
                let across = px((thick - REACH) / 2.);
                match upright {
                    true => knob.bottom(along).mb(px(-REACH / 2.)).left(across),
                    false => knob.left(along).ml(px(-REACH / 2.)).top(across),
                }
            })
            .child(
                div()
                    .size(px(knob))
                    .rounded_full()
                    .bg(white())
                    .border_1()
                    .border_color(edge)
                    .shadow_sm()
                    .opacity(seen),
            );
        let line = SliderIndicator::new(&state)
            .relative()
            .rounded_full()
            .bg(ground)
            .map(|line| match upright {
                true => line.h_full().w(px(thick)),
                false => line.w_full().h(px(thick)),
            })
            .when(
                !disabled || (value - neutral).abs() > f32::EPSILON,
                |line| line.child(filled),
            )
            .when(!knobless, |line| line.child(knob));
        let track = SliderTrack::new(&state)
            .axis(axis)
            .disabled(disabled)
            .flex()
            .items_center()
            .justify_center()
            .map(|track| match upright {
                true => track.h_full().w(px(REACH)),
                false => track.w_full().h(px(REACH)),
            });

        let hold = |held: bool| {
            let grip = grip.clone();
            move |cx: &mut App| {
                if grip.read(cx).held != held {
                    grip.update(cx, |grip, cx| {
                        grip.held = held;
                        cx.notify();
                    });
                }
            }
        };
        let (down, up, away) = (hold(true), hold(false), hold(false));
        let key_state = state.clone();
        div()
            .id(id)
            .role(gpui_kit::accesskit::Role::Slider)
            .when_some(label, |d, label| d.aria_label(label))
            .aria_numeric_value(numeric_value)
            .aria_min_numeric_value(min_value)
            .aria_max_numeric_value(max_value)
            .aria_numeric_value_step(step_value)
            .when(!disabled, |d| {
                d.track_focus(&focus)
                    .tab_index(0)
                    .key_context("Slider")
                    .focus_visible(move |d| d.rounded_full().bg(ring.opacity(0.14)))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let m = &event.keystroke.modifiers;
                        if m.control || m.alt || m.platform || m.function {
                            return;
                        }
                        let key = event.keystroke.key.as_str();
                        let mult = if m.shift { 5. } else { 1. };
                        let handled = key_state.update(cx, |state, cx| {
                            let min = state.min_value();
                            let max = state.max_value();
                            let current = state.value().end();
                            let step = state.step_value().max((max - min) / 100.) * mult;
                            let next = match key {
                                "left" | "down" => (current - step).clamp(min, max),
                                "right" | "up" => (current + step).clamp(min, max),
                                "pageup" => (current + step * 5.).clamp(min, max),
                                "pagedown" => (current - step * 5.).clamp(min, max),
                                "home" => min,
                                "end" => max,
                                _ => return false,
                            };
                            if (next - current).abs() > f32::EPSILON {
                                state.set_value(next, window, cx);
                                cx.emit(SliderEvent::Change(state.value()));
                                cx.emit(SliderEvent::Release(state.value()));
                            }
                            true
                        });
                        if handled {
                            cx.stop_propagation();
                        }
                    })
            })
            .map(|d| if upright { d.h_full() } else { d.w_full() })
            .on_hover(move |inside, _, cx| {
                grip.update(cx, |grip, cx| {
                    grip.over = *inside;
                    cx.notify();
                });
            })
            // Before the knob and the line, which keep the press for themselves.
            .capture_any_mouse_down(move |event, _, cx| {
                if event.button == MouseButton::Left {
                    down(cx);
                }
            })
            .capture_any_mouse_up(move |_, _, cx| up(cx))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| away(cx))
            .child(
                Base::new(&state)
                    .axis(axis)
                    .disabled(disabled)
                    .flex()
                    .map(|base| {
                        if upright {
                            base.h_full()
                        } else {
                            base.w_full()
                        }
                    })
                    .child(track.child(line)),
            )
    }
}
