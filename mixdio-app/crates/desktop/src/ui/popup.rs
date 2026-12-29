// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The menu of tracks and collections. Only one can be open, so the window has one, instead of
//! every row, cover, and link holding its own. Those only say what their menu is about.

use super::*;
use gpui_kit::base::{ElementExt, POPUP_PRIORITY};
use std::{cell::Cell, rc::Rc};

/// Room between a button and its menu.
const GAP: f32 = 4.;
/// Room between a menu and the edge of the window.
const MARGIN: f32 = 8.;

pub(super) struct Popup {
    frame: Entity<Frame>,
    /// What had the focus before, and gets it back.
    before: Option<FocusHandle>,
    _subscription: Subscription,
}

/// The menu where it was opened. It is a view of its own, so that nothing else is drawn again while
/// it appears and while its entries are pointed at.
struct Frame {
    menu: Entity<PopupMenu>,
    position: Point<Pixels>,
    anchor: Anchor,
    reduced: bool,
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A press on the menu leaves the focus with the window.
        let focus = self.menu.focus_handle(cx);
        if !focus.contains_focused(window, cx) {
            focus.focus(window, cx);
        }
        let size = window.viewport_size();
        let below = matches!(self.anchor, Anchor::TopLeft | Anchor::TopRight);
        let menu = motion::unfold(div().child(self.menu.clone()), below, self.reduced);
        anchored().child(
            div()
                .w(size.width)
                .h(size.height)
                // What lies behind stays where it is while the menu is open.
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .child(
                    anchored()
                        .position(self.position)
                        .snap_to_window_with_margin(px(MARGIN))
                        .anchor(self.anchor)
                        .child(menu),
                ),
        )
    }
}

/// Where an element was drawn last.
type Spot = Rc<Cell<Bounds<Pixels>>>;

/// Corner of a button that its menu hangs on.
fn corner(button: Bounds<Pixels>, anchor: Anchor) -> Point<Pixels> {
    let gap = gpui_kit::point(px(0.), px(GAP));
    match anchor {
        Anchor::TopRight => button.bottom_right() + gap,
        Anchor::BottomRight => button.top_right() - gap,
        Anchor::BottomLeft => button.origin - gap,
        _ => button.bottom_left() + gap,
    }
}

/// Open a menu with the other mouse button. An element that has the focus, or cannot tell whether it
/// does, also opens it with the Menu key.
pub(super) fn with_menu(
    element: Stateful<Div>,
    menu: MenuOf,
    keyboard: bool,
    cx: &mut Context<MusicApp>,
) -> Stateful<Div> {
    let pressed = menu.clone();
    let element = element.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
            this.open_menu(&pressed, event.position, Anchor::TopLeft, window, cx);
        }),
    );
    if !keyboard {
        return element;
    }
    let spot = Spot::default();
    let drawn = Rc::clone(&spot);
    element
        .on_prepaint(move |bounds, _, _| drawn.set(bounds))
        .on_action(cx.listener(move |this, _: &OpenMenu, window, cx| {
            this.open_menu(&menu, spot.get().center(), Anchor::TopLeft, window, cx);
        }))
}

/// Let a button open a menu, or close it again.
pub(super) fn menu_button(
    button: Stateful<Div>,
    menu: MenuOf,
    anchor: Anchor,
    cx: &mut Context<MusicApp>,
) -> Stateful<Div> {
    let spot = Spot::default();
    let (drawn, pressed) = (Rc::clone(&spot), Rc::clone(&spot));
    button
        .on_prepaint(move |bounds, _, _| drawn.set(bounds))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                // Pressing anywhere closes an open menu, and only then the button is clicked.
                let position = corner(pressed.get(), anchor);
                this.popup_closing = this
                    .popup
                    .as_ref()
                    .is_some_and(|popup| popup.frame.read(cx).position == position);
            }),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            if !std::mem::take(&mut this.popup_closing) {
                this.open_menu(&menu, corner(spot.get(), anchor), anchor, window, cx);
            }
        }))
}

impl MusicApp {
    pub(super) fn open_menu(
        &mut self,
        menu: &MenuOf,
        position: Point<Pixels>,
        anchor: Anchor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Another menu may still be open and have the focus.
        let before = match self.popup.take() {
            Some(popup)
                if popup
                    .frame
                    .read(cx)
                    .menu
                    .focus_handle(cx)
                    .contains_focused(window, cx) =>
            {
                popup.before
            }
            _ => window.focused(cx),
        };
        let menu = menu.resolved(self);
        let groups = menu.entries(self);
        let target = menu.target();
        let view = cx.entity().downgrade();
        let back = before.clone();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let menu = menu.scrollable(true).max_h(px(520.));
            let menu = match back {
                Some(focus) => menu.action_context(focus),
                None => menu,
            };
            menus::fill(menu, groups, &target, &view)
        });
        menu.focus_handle(cx).focus(window, cx);
        let subscription = cx.subscribe(&menu, |this, closed, _: &DismissEvent, cx| {
            if this
                .popup
                .as_ref()
                .is_some_and(|popup| popup.frame.read(cx).menu == closed)
            {
                this.popup = None;
                cx.notify();
            }
        });
        let reduced = self.preferences.reduce_motion;
        self.popup = Some(Popup {
            frame: cx.new(|_| Frame {
                menu,
                position,
                anchor,
                reduced,
            }),
            before,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// The menu of the entry that the arrow keys are at.
    pub(super) fn open_cursor_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // When everything was selected at once, no entry is special. Take one that is in view.
        let index = self.selection.cursor().or_else(|| {
            let first = self.first_shown(window);
            let rows = self.listed();
            let selected = |index: &usize| self.selection.contains(&rows[*index]);
            (first..rows.len())
                .find(selected)
                .or_else(|| (0..first).rev().find(selected))
        });
        let Some(index) = index else {
            return;
        };
        let Some(menu) = self.menu_of_entry(index) else {
            return;
        };
        self.reveal(index, window);
        let position = self.place_on_screen(index, window);
        self.open_menu(&menu, position, Anchor::TopLeft, window, cx);
    }

    pub(super) fn render_popup(&self) -> Option<AnyElement> {
        let popup = self.popup.as_ref()?;
        let menu = deferred(popup.frame.clone()).with_priority(POPUP_PRIORITY);
        Some(menu.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn menus_hang_beside_their_button() {
        let at = |x, y| gpui_kit::point(px(x), px(y));
        let button = Bounds::new(at(100., 200.), size(px(24.), px(24.)));
        assert_eq!(corner(button, Anchor::TopLeft), at(100., 228.));
        assert_eq!(corner(button, Anchor::TopRight), at(124., 228.));
        assert_eq!(corner(button, Anchor::BottomRight), at(124., 196.));
    }
}
