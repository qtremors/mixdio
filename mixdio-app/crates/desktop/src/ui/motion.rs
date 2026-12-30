// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Transitions. All of them are short, end by themselves, can turn around halfway, and are skipped
//! when less motion is preferred. Nothing asks for frames while everything is in its place.

use super::*;

/// How long something takes to appear.
const APPEAR: Duration = Duration::from_millis(180);
/// How long a menu takes to appear. It was asked for, so it hardly lets anyone wait.
const UNFOLD: Duration = Duration::from_millis(110);
/// How long a page takes to come through, and how much of it is held back at first. More than a hint
/// would look as if the window flickered with every click.
const UNVEIL: Duration = Duration::from_millis(160);
const VEIL: f32 = 0.35;
/// How long a side panel takes to slide.
pub(super) const SLIDE: Duration = Duration::from_millis(220);
/// How long the shade behind a dialog and a notice take to come and go.
pub(super) const FADE: Duration = Duration::from_millis(140);
/// How long one picture or color takes to replace another.
pub(super) const BLEND: Duration = Duration::from_millis(260);

/// Fast at first, then settling.
fn ease_out(time: f32) -> f32 {
    1. - (1. - time.clamp(0., 1.)).powi(3)
}

/// Let something new rise into its place.
pub(super) fn enter(element: Div, key: impl Into<ElementId>, reduced: bool) -> AnyElement {
    if reduced {
        return element.into_any_element();
    }
    element
        .with_animation(
            key,
            Animation::new(APPEAR).with_easing(ease_out),
            |element, shown| {
                element
                    .relative()
                    .top(px(6. * (1. - shown)))
                    .opacity(0.4 + 0.6 * shown)
            },
        )
        .into_any_element()
}

/// Let new content come through a veil in the color of the page. Unlike a change of its opacity,
/// this leaves the content itself alone, so that everything in it can be reused from the first frame.
pub(super) fn unveil(
    content: Div,
    key: impl Into<ElementId>,
    page: Hsla,
    reduced: bool,
) -> AnyElement {
    if reduced {
        return content.into_any_element();
    }
    let veil = div().absolute().inset_0().with_animation(
        key,
        Animation::new(UNVEIL).with_easing(ease_out),
        move |veil, shown| veil.bg(page.opacity(VEIL * (1. - shown))),
    );
    content.relative().child(veil).into_any_element()
}

/// Let a menu appear from where it was opened.
pub(super) fn unfold(element: Div, below: bool, reduced: bool) -> AnyElement {
    if reduced {
        return element.into_any_element();
    }
    let from = if below { -4. } else { 4. };
    element
        .with_animation(
            "unfold",
            Animation::new(UNFOLD).with_easing(ease_out),
            move |element, shown| {
                element
                    .relative()
                    .top(px(from * (1. - shown)))
                    .opacity(shown)
            },
        )
        .into_any_element()
}

/// Let a picture appear on top of the one it replaces.
fn reveal(element: Div, key: impl Into<ElementId>) -> AnyElement {
    element
        .with_animation(
            key,
            Animation::new(BLEND).with_easing(ease_out),
            |element, shown| element.opacity(shown),
        )
        .into_any_element()
}

/// How long something takes to light up under the pointer, and to fade once it has left. Coming is
/// faster: the pointer is there already.
pub(super) const LIGHT: Duration = Duration::from_millis(80);
pub(super) const DIM: Duration = Duration::from_millis(200);
/// How long a choice takes to move over to another one.
pub(super) const SHIFT: Duration = Duration::from_millis(240);
/// What answers to the pointer starts this far along, so that already its first frame shows it.
const HEAD_START: Duration = Duration::from_millis(16);

/// A value with others between it and the next.
pub(super) trait Between: Copy + PartialEq {
    fn between(self, to: Self, time: f32) -> Self;
}

impl Between for f32 {
    fn between(self, to: Self, time: f32) -> Self {
        self + (to - self) * time
    }
}

impl Between for Hsla {
    /// Through the colors as they are seen, so that a color can also fade in from nothing.
    fn between(self, to: Self, time: f32) -> Self {
        let (from, to) = (Rgba::from(self), Rgba::from(to));
        let alpha = from.a.between(to.a, time);
        if alpha <= 0. {
            return Rgba { a: 0., ..to }.into();
        }
        let part = |a: f32, b: f32| (a * from.a).between(b * to.a, time) / alpha;
        Rgba {
            r: part(from.r, to.r),
            g: part(from.g, to.g),
            b: part(from.b, to.b),
            a: alpha,
        }
        .into()
    }
}

/// A value that follows another one, from wherever it is at the moment.
#[derive(Clone, Copy)]
pub(super) struct Follow<T> {
    from: T,
    to: T,
    since: Option<Instant>,
    length: Duration,
}

impl<T: Between> Follow<T> {
    pub fn new(at: T) -> Self {
        Self {
            from: at,
            to: at,
            since: None,
            length: SHIFT,
        }
    }

    fn at(&self, now: Instant) -> T {
        let Some(since) = self.since else {
            return self.to;
        };
        let time = now.saturating_duration_since(since) + HEAD_START;
        let time = time.as_secs_f32() / self.length.as_secs_f32();
        self.from.between(self.to, ease_out(time))
    }

    /// Where it is now on its way to `to`, for which it takes `length`.
    pub fn toward(&mut self, to: T, length: Duration, reduced: bool, now: Instant) -> T {
        if to != self.to {
            self.from = self.at(now);
            self.to = to;
            self.length = length;
            self.since = Some(now);
        }
        if reduced
            || self
                .since
                .is_some_and(|since| now.saturating_duration_since(since) >= self.length)
        {
            self.since = None;
        }
        self.at(now)
    }

    pub fn moving(&self) -> bool {
        self.since.is_some()
    }

    /// Where it is on its way to, or already is.
    pub fn aim(&self) -> T {
        self.to
    }
}

/// How something looks while it is left alone, pointed at, and held down.
#[derive(Clone, Copy)]
pub(super) struct Surface {
    pub rest: Hsla,
    pub over: Hsla,
    pub held: Hsla,
}

impl Surface {
    /// Nothing but a light under the pointer.
    pub fn bare(over: Hsla, held: Hsla) -> Self {
        Self {
            rest: over.opacity(0.),
            over,
            held,
        }
    }
}

struct Lit {
    over: bool,
    held: bool,
    surface: Follow<Hsla>,
    light: Follow<f32>,
}

/// Light an element up under the pointer, and let it fade once the pointer has left. Returns it with
/// how far it is lit, from 0 to 1, for what shows only then. `id` has to be that of the element.
pub(super) fn lit(
    element: Stateful<Div>,
    id: impl Into<ElementId>,
    surface: Surface,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, f32) {
    let key = ElementId::NamedChild(id.into().into(), "lit".into());
    let state = window.use_keyed_state(key, cx, |_, _| Lit {
        over: false,
        held: false,
        surface: Follow::new(surface.rest),
        light: Follow::new(0.),
    });
    let (reduced, now) = (cx.reduce_motion(), Instant::now());
    let (color, light, moving) = state.update(cx, |lit, _| {
        let color = match (lit.over, lit.held) {
            (true, true) => surface.held,
            (true, false) => surface.over,
            _ => surface.rest,
        };
        let pace = if lit.over { LIGHT } else { DIM };
        let color = lit.surface.toward(color, pace, reduced, now);
        let light = if lit.over { 1. } else { 0. };
        let light = lit.light.toward(light, pace, reduced, now);
        (color, light, lit.surface.moving() || lit.light.moving())
    });
    if moving {
        window.request_animation_frame();
    }
    let hold = |held: bool| {
        let state = state.clone();
        move |cx: &mut App| {
            if state.read(cx).held != held {
                state.update(cx, |lit, cx| {
                    lit.held = held;
                    cx.notify();
                });
            }
        }
    };
    let (down, up, away) = (hold(true), hold(false), hold(false));
    let element = element
        .bg(color)
        .on_hover(move |inside, _, cx| {
            state.update(cx, |lit, cx| {
                lit.over = *inside;
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| down(cx))
        // On its way down, because what lies inside may keep the release for itself.
        .capture_any_mouse_up(move |_, _, cx| up(cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| away(cx));
    (element, light)
}

/// How much is to be seen of a picture that was loaded at `since`.
pub(super) fn appearing(since: Instant) -> f32 {
    let time = since.elapsed() + HEAD_START;
    ease_out(time.as_secs_f32() / BLEND.as_secs_f32())
}

/// An element that lights up under the pointer, for where nothing else depends on it. This goes last,
/// because nothing can be added to it.
#[derive(IntoElement)]
pub(super) struct Lights {
    element: Stateful<Div>,
    surface: Surface,
}

pub(super) fn lights(element: Stateful<Div>, surface: Surface) -> Lights {
    Lights { element, surface }
}

impl RenderOnce for Lights {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.element.interactivity().element_id.clone();
        debug_assert!(id.is_some(), "what lights up needs an id to remember it by");
        let id = id.unwrap_or_else(|| "lights".into());
        lit(self.element, id, self.surface, window, cx).0
    }
}

/// Something that comes and goes, between 0 (away) and 1 (in place). It may turn around at any time.
#[derive(Clone, Copy)]
pub(super) struct Presence {
    present: bool,
    from: f32,
    since: Option<Instant>,
    length: Duration,
}

impl Presence {
    pub fn new(length: Duration) -> Self {
        Self {
            present: false,
            from: 0.,
            since: None,
            length,
        }
    }

    fn at(&self, now: Instant) -> f32 {
        let target = if self.present { 1. } else { 0. };
        let Some(since) = self.since else {
            return target;
        };
        let time = now.saturating_duration_since(since).as_secs_f32() / self.length.as_secs_f32();
        self.from + (target - self.from) * ease_out(time)
    }

    fn step(&mut self, present: bool, reduced: bool, now: Instant) -> f32 {
        if present != self.present {
            self.from = self.at(now);
            self.present = present;
            self.since = Some(now);
        }
        if reduced
            || self
                .since
                .is_some_and(|since| now.saturating_duration_since(since) >= self.length)
        {
            self.since = None;
        }
        self.at(now)
    }

    /// Where it is now, asking for another frame while it moves.
    pub fn follow(&mut self, present: bool, reduced: bool, window: &Window) -> f32 {
        let shown = self.step(present, reduced, Instant::now());
        if self.since.is_some() {
            window.request_animation_frame();
        }
        shown
    }
}

/// The cover of the playing track and the one it replaced, for as long as both are visible.
#[derive(Default)]
pub(super) struct Artwork {
    cover: Option<PathBuf>,
    before: Option<PathBuf>,
    changed: Option<Instant>,
    revision: usize,
}

impl Artwork {
    fn show(&mut self, cover: Option<PathBuf>, now: Instant) {
        if cover != self.cover {
            self.before = std::mem::replace(&mut self.cover, cover);
            self.changed = Some(now);
            self.revision += 1;
        } else if self
            .changed
            .is_some_and(|since| now.saturating_duration_since(since) > BLEND * 2)
        {
            // The earlier picture is covered up by now, and its memory is free to go.
            self.changed = None;
            self.before = None;
        }
    }
}

/// A color that follows another one smoothly.
#[derive(Default)]
pub(super) struct Blend {
    from: Hsla,
    to: Option<Hsla>,
    since: Option<Instant>,
}

impl Blend {
    fn step(&mut self, color: Hsla, reduced: bool, now: Instant) -> Hsla {
        let time = self.since.map_or(1., |since| {
            now.saturating_duration_since(since).as_secs_f32() / (BLEND * 2).as_secs_f32()
        });
        let shown = match self.to {
            Some(to) if time < 1. => self.from.blend(to.opacity(ease_out(time))),
            Some(to) => to,
            None => color,
        };
        if time >= 1. || reduced {
            self.since = None;
        }
        if self.to != Some(color) {
            self.since = (self.to.is_some() && !reduced).then_some(now);
            self.from = shown;
            self.to = Some(color);
        }
        if self.since.is_some() { shown } else { color }
    }

    /// The color to paint now, asking for another frame while it changes.
    pub fn follow(&mut self, color: Hsla, reduced: bool, window: &Window) -> Hsla {
        let shown = self.step(color, reduced, Instant::now());
        if self.since.is_some() {
            window.request_animation_frame();
        }
        shown
    }
}

impl MusicApp {
    /// Artwork of the playing track. Tracks of one album share it, so it only changes when the
    /// picture does.
    pub(in crate::ui) fn playing_artwork(
        &mut self,
        place: &'static str,
        size: f32,
        cx: &mut App,
    ) -> AnyElement {
        let cover = self.queue.current().map(|song| song.shown_cover());
        self.artwork.show(cover.clone(), Instant::now());
        let now = div().child(cover_element(cover, size, cx));
        if self.preferences.reduce_motion || self.artwork.changed.is_none() {
            return now.into_any_element();
        }
        let before = cover_element(self.artwork.before.clone(), size, cx);
        div()
            .relative()
            .size(px(size))
            .child(div().absolute().inset_0().child(before))
            .child(reveal(
                now.absolute().inset_0(),
                (place, self.artwork.revision),
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Artwork, BLEND, Between, Blend, Follow, Presence};
    use gpui_kit::{Hsla, hsla};
    use std::time::{Duration, Instant};

    #[test]
    fn turns_around_where_it_is() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut panel = Presence::new(Duration::from_millis(200));
        assert_eq!(panel.step(false, false, start), 0.);
        assert_eq!(panel.step(true, false, start), 0.);
        let halfway = panel.step(true, false, at(100));
        assert!(halfway > 0.5 && halfway < 1.);
        assert_eq!(panel.step(false, false, at(100)), halfway);
        assert!(panel.step(false, false, at(150)) < halfway);
        assert_eq!(panel.step(false, false, at(300)), 0.);
        assert!(panel.since.is_none(), "no more frames are needed");
    }

    #[test]
    fn the_first_frame_already_answers() {
        let start = Instant::now();
        let length = Duration::from_millis(100);
        let mut light = Follow::new(0_f32);
        let first = light.toward(1., length, false, start);
        assert!(first > 0.2 && first < 1., "{first}");
        let turned = light.toward(0., length, false, start);
        assert!(turned < first, "it turns around where it is");
        assert_eq!(light.toward(0., length, false, start + length), 0.);
        assert!(!light.moving(), "no more frames are needed");
        assert_eq!(light.toward(1., length, true, start), 1.);
        assert!(!light.moving());
    }

    #[test]
    fn colors_fade_in_from_nothing_without_a_tint() {
        let red = hsla(0., 1., 0.5, 1.);
        let half = hsla(0.6, 0., 0., 0.).between(red, 0.5);
        assert!((half.a - 0.5).abs() < 0.001 && (half.l - 0.5).abs() < 0.01);
        let gone: Hsla = red.between(hsla(0., 0., 0., 0.), 1.);
        assert_eq!(gone.a, 0.);
    }

    #[test]
    fn less_motion_means_none() {
        let mut panel = Presence::new(Duration::from_millis(200));
        assert_eq!(panel.step(true, true, Instant::now()), 1.);
        assert!(panel.since.is_none());
    }

    #[test]
    fn colors_meet() {
        let start = Instant::now();
        let (red, blue) = (hsla(0., 1., 0.5, 1.), hsla(0.66, 1., 0.5, 1.));
        let mut glow = Blend::default();
        assert_eq!(glow.step(red, false, start), red);
        assert_eq!(glow.step(blue, false, start), red);
        let between = glow.step(blue, false, start + BLEND / 2);
        assert!(between != red && between != blue);
        assert_eq!(glow.step(blue, false, start + BLEND * 3), blue);
        assert!(glow.since.is_none());
    }

    #[test]
    fn tracks_of_one_album_keep_their_picture() {
        let now = Instant::now();
        let mut artwork = Artwork::default();
        artwork.show(Some("a.jpg".into()), now);
        artwork.show(Some("a.jpg".into()), now);
        assert_eq!(artwork.revision, 1);
        artwork.show(Some("b.jpg".into()), now);
        assert_eq!(artwork.before, Some("a.jpg".into()));
        artwork.show(Some("b.jpg".into()), now + BLEND * 3);
        assert_eq!(artwork.before, None);
    }
}
