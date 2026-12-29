// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Scrolling that travels instead of jumping. A notch of the wheel, a page key, and the arrows of
//! a shelf all set a destination, and the area moves there over a few frames. More of them on the
//! way only move the destination. Touchpads report every small movement themselves, so their
//! movement is followed as it is.

use super::*;

/// Time to cover about two thirds of what is left of the way.
const PACE: f32 = 0.055;
/// Close enough to be there.
const THERE: f32 = 0.5;
/// Longer ways than this many views are jumped, instead of rushing past everything on them.
const FARTHEST: f32 = 4.;
/// Movement of the wheel, in lines, from which it counts as a notch.
const NOTCH: f32 = 1.;

/// The one area that is on its way.
struct Journey {
    handle: ScrollHandle,
    view: EntityId,
    destination: Point<Pixels>,
    /// Where this left the area. If it is elsewhere, something else moved it, and has the say.
    left: Point<Pixels>,
    since: Instant,
}

#[derive(Default)]
struct Glide {
    allowed: bool,
    journey: Option<Journey>,
    /// Whether a frame is on order already.
    waiting: bool,
}

impl Global for Glide {}

fn close(a: Point<Pixels>, b: Point<Pixels>) -> bool {
    (a.x - b.x).abs() < px(THERE) && (a.y - b.y).abs() < px(THERE)
}

/// Offsets run from zero down to the end of the content.
fn within(point: Point<Pixels>, handle: &ScrollHandle) -> Point<Pixels> {
    let end = handle.max_offset();
    gpui_kit::point(
        point.x.clamp(-end.x.max(px(0.)), px(0.)),
        point.y.clamp(-end.y.max(px(0.)), px(0.)),
    )
}

/// How much of the way is left after some time.
fn left_after(seconds: f32) -> f32 {
    (-seconds / PACE).exp()
}

impl Journey {
    /// Handles have no identity of their own, but no two areas share a place on the screen.
    fn is_of(&self, handle: &ScrollHandle) -> bool {
        self.handle.bounds() == handle.bounds() && close(self.left, handle.offset())
    }

    /// Move on, and tell whether there is more to go.
    fn step(&mut self, now: Instant) -> bool {
        if !close(self.handle.offset(), self.left) {
            return false;
        }
        let left = left_after(now.saturating_duration_since(self.since).as_secs_f32());
        self.since = now;
        let to = self.destination;
        let mut next = to + (self.left - to) * left;
        let arrived = close(next, to);
        if arrived {
            next = to;
        }
        self.handle.set_offset(next);
        self.left = next;
        !arrived
    }
}

/// Follow the setting for less motion, which makes every area jump.
pub(super) fn allow(allowed: bool, cx: &mut App) {
    if cx.default_global::<Glide>().allowed != allowed {
        cx.global_mut::<Glide>().allowed = allowed;
    }
}

/// Where an area is going, or where it is while it rests.
pub(super) fn destination(handle: &ScrollHandle, cx: &App) -> Point<Pixels> {
    cx.try_global::<Glide>()
        .and_then(|glide| glide.journey.as_ref())
        .filter(|journey| journey.is_of(handle))
        .map_or_else(|| handle.offset(), |journey| journey.destination)
}

/// Scroll an area drawn by `view` to an offset.
pub(super) fn to(
    handle: &ScrollHandle,
    destination: Point<Pixels>,
    view: EntityId,
    window: &Window,
    cx: &mut App,
) {
    let destination = within(destination, handle);
    let now = Instant::now();
    let glide = cx.default_global::<Glide>();
    let way = destination - handle.offset();
    let view_size = handle.bounds().size;
    let far = way.y.abs() > view_size.height * FARTHEST || way.x.abs() > view_size.width * FARTHEST;
    if far || !glide.allowed {
        handle.set_offset(destination);
        return cx.notify(view);
    }
    match &mut glide.journey {
        Some(journey) if journey.is_of(handle) => journey.destination = destination,
        journey => {
            // Another area that was still moving arrives at once.
            if let Some(other) = journey.take() {
                other.handle.set_offset(other.destination);
                cx.notify(other.view);
            }
            cx.global_mut::<Glide>().journey = Some(Journey {
                handle: handle.clone(),
                view,
                destination,
                left: handle.offset(),
                since: now,
            });
        }
    }
    order_frame(window, cx);
}

fn order_frame(window: &Window, cx: &mut App) {
    let glide = cx.global_mut::<Glide>();
    if !std::mem::replace(&mut glide.waiting, true) {
        window.on_next_frame(travel);
    }
}

fn travel(window: &mut Window, cx: &mut App) {
    let glide = cx.global_mut::<Glide>();
    glide.waiting = false;
    let Some(journey) = &mut glide.journey else {
        return;
    };
    let view = journey.view;
    if journey.step(Instant::now()) {
        order_frame(window, cx);
    } else {
        glide.journey = None;
    }
    cx.notify(view);
}

/// Let the wheel move an area this way. This belongs anywhere inside the view that draws it.
///
/// The area itself decides what a movement of the wheel means for it. Only the result is taken
/// back, to become the destination.
pub(super) fn wheel(handle: &ScrollHandle) -> impl IntoElement + use<> {
    let handle = handle.clone();
    canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            let view = window.current_view();
            window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                let ScrollDelta::Lines(lines) = event.delta else {
                    return;
                };
                if phase != DispatchPhase::Capture {
                    return;
                }
                let before = handle.offset();
                let going = destination(&handle, cx);
                if going == before && lines.x.abs().max(lines.y.abs()) < NOTCH {
                    return;
                }
                let handle = handle.clone();
                window.defer(cx, move |window, cx| {
                    let after = handle.offset();
                    if after != before {
                        handle.set_offset(before);
                        to(&handle, going + (after - before), view, window, cx);
                    }
                });
            });
        },
    )
    .absolute()
    .size_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn journey(from: f32, to: f32) -> Journey {
        let handle = ScrollHandle::new();
        let at = |y| gpui_kit::point(px(0.), px(y));
        handle.set_offset(at(from));
        Journey {
            handle,
            view: EntityId::from(1),
            destination: at(to),
            left: at(from),
            since: Instant::now(),
        }
    }

    #[test]
    fn an_area_arrives_soon_and_exactly() {
        let mut journey = journey(0., -180.);
        let mut now = journey.since;
        let mut last = 0.;
        let mut frames = 1;
        loop {
            now += Duration::from_millis(16);
            let more = journey.step(now);
            let y = f32::from(journey.handle.offset().y);
            assert!(y < last && y >= -180.);
            last = y;
            if !more {
                break;
            }
            frames += 1;
        }
        assert_eq!(last, -180.);
        assert!((10..30).contains(&frames), "{frames}");
    }

    #[test]
    fn the_way_does_not_depend_on_the_frame_rate() {
        let (mut slow, mut fast) = (journey(0., -500.), journey(0., -500.));
        slow.step(slow.since + Duration::from_millis(48));
        let start = fast.since;
        for frame in 1..=6 {
            fast.step(start + Duration::from_millis(8 * frame));
        }
        assert!(close(slow.left, fast.left));
    }

    #[test]
    fn anything_else_that_moves_the_area_has_the_say() {
        let mut journey = journey(0., -500.);
        journey.step(journey.since + Duration::from_millis(16));
        let elsewhere = gpui_kit::point(px(0.), px(-300.));
        journey.handle.set_offset(elsewhere);
        assert!(!journey.step(journey.since + Duration::from_millis(16)));
        assert_eq!(journey.handle.offset(), elsewhere);
    }
}
