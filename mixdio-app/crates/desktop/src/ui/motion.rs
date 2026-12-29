// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Transitions. All of them are short, end by themselves, can turn around halfway, and are skipped
//! when less motion is preferred. Nothing asks for frames while everything is in its place.

use super::*;

/// How long something takes to appear.
const APPEAR: Duration = Duration::from_millis(180);
/// How long a menu takes to appear. It was asked for, so it hardly lets anyone wait.
const UNFOLD: Duration = Duration::from_millis(110);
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
        let cover = self.queue.current().and_then(|song| song.cover.clone());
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
    use super::{Artwork, BLEND, Blend, Presence};
    use gpui_kit::hsla;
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
