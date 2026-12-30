// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Building blocks that several pages share, so that they look and behave alike.

use super::*;
use crate::ui::{
    button::{CONTROL, ENTRY},
    motion::{Follow, SHIFT},
};
use gpui_kit::component::tooltip::Tooltip;
use std::rc::Rc;

/// What a control does with the entry or value that was chosen.
type Chosen<T> = Rc<dyn Fn(&mut MusicApp, T, &mut Window, &mut Context<MusicApp>)>;

/// Room between the edge of a row of choices and what marks the chosen one.
const CHOICE_MARGIN: f32 = 3.;

/// One choice out of a few, side by side. What marks the chosen one moves over to the next.
#[derive(IntoElement)]
pub(in crate::ui) struct Segments {
    id: &'static str,
    current: Option<usize>,
    buttons: Vec<Button>,
}

pub(in crate::ui) fn segments(
    id: &'static str,
    labels: &[&'static str],
    current: Option<usize>,
    choose: impl Fn(&mut MusicApp, usize, &mut Window, &mut Context<MusicApp>) + 'static,
    cx: &mut Context<MusicApp>,
) -> Segments {
    let choose: Chosen<usize> = Rc::new(choose);
    let buttons = labels.iter().enumerate().map(|(index, label)| {
        let choose = Rc::clone(&choose);
        Button::new((id, index))
            .choice()
            .height(CONTROL - 2. * CHOICE_MARGIN)
            .px(px(14.))
            .label(*label)
            .selected(current == Some(index))
            .toggled(current == Some(index))
            .on_click(cx.listener(move |this, _, window, cx| {
                choose(this, index, window, cx);
                cx.notify();
            }))
    });
    Segments {
        id,
        current,
        buttons: buttons.collect(),
    }
}

/// Where the choices were drawn last, and what marks the chosen one on its way there.
#[derive(Default)]
struct Track {
    places: Vec<Bounds<Pixels>>,
    mark: Option<[Follow<f32>; 3]>,
}

impl Track {
    /// Left, top, and width of the mark, and whether it is still moving.
    fn mark(&mut self, current: Option<usize>, reduced: bool) -> Option<([f32; 3], bool)> {
        let place = current.and_then(|index| self.places.get(index));
        let Some(place) = place else {
            self.mark = None;
            return None;
        };
        let to = [place.origin.x, place.origin.y, place.size.width].map(f32::from);
        let mark = self.mark.get_or_insert_with(|| to.map(Follow::new));
        let now = Instant::now();
        let mut at = to;
        for (at, follow) in at.iter_mut().zip(mark.iter_mut()) {
            *at = follow.toward(*at, SHIFT, reduced, now);
        }
        Some((at, mark.iter().any(Follow::moving)))
    }
}

impl RenderOnce for Segments {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let track = window.use_keyed_state(self.id, cx, |_, _| Track::default());
        let reduced = cx.reduce_motion();
        let current = self.current;
        let mark = track.update(cx, |track, _| track.mark(current, reduced));
        if mark.is_some_and(|(_, moving)| moving) {
            window.request_animation_frame();
        }
        let theme = cx.theme();
        let primary = theme.primary;
        div()
            .relative()
            .p(px(CHOICE_MARGIN))
            .rounded(px(CONTROL / 2.))
            .bg(theme.foreground.opacity(0.07))
            .flex()
            .flex_wrap()
            .items_center()
            // The first child tells where the others are, however the page moves.
            .on_children_prepainted(move |bounds, window, cx| {
                let Some((corner, places)) = bounds.split_first() else {
                    return;
                };
                let places: Vec<_> = places
                    .iter()
                    .skip(1)
                    .map(|place| Bounds::new(place.origin - corner.origin, place.size))
                    .collect();
                if track.read(cx).places != places {
                    let track = track.clone();
                    // Nothing can ask to be drawn again while it is drawn.
                    window.defer(cx, move |_, cx| {
                        track.update(cx, |track, cx| {
                            track.places = places;
                            cx.notify();
                        });
                    });
                }
            })
            .child(div().absolute().top_0().left_0().size_0())
            .child(div().absolute().top_0().left_0().when_some(
                mark,
                |d, ([left, top, width], _)| {
                    let height = CONTROL - 2. * CHOICE_MARGIN;
                    d.left(px(left))
                        .top(px(top))
                        .w(px(width))
                        .h(px(height))
                        .rounded(px(height / 2.))
                        .bg(primary)
                },
            ))
            .children(self.buttons.into_iter().enumerate().map(|(index, button)| {
                // Until it is known where the choices are.
                let bare = mark.is_none() && current == Some(index);
                button.when(bare, |button| button.bg(primary))
            }))
    }
}

/// A plain round button with an icon. Its label is read out, and shown as a tooltip.
pub(in crate::ui) fn round_button(
    id: impl Into<ElementId>,
    icon: Icon,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .icon(icon)
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// A plain button like [`round_button`], for the entries of lists. They are drawn anew with every
/// step of scrolling, and this takes a fraction of the elements.
pub(in crate::ui) fn slim_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tip: &'static str,
    cx: &App,
) -> Stateful<Div> {
    slim_base(id, label, cx).tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
}

/// A [`slim_button`] with three dots that opens a menu.
pub(in crate::ui) fn dots_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    menu: MenuOf,
    anchor: Anchor,
    app: &MusicApp,
    cx: &mut Context<MusicApp>,
) -> Stateful<Div> {
    let button = slim_base(id, label, cx);
    with_dots(button, menu, anchor, app, cx)
}

fn with_dots(
    button: Stateful<Div>,
    menu: MenuOf,
    anchor: Anchor,
    app: &MusicApp,
    cx: &mut Context<MusicApp>,
) -> Stateful<Div> {
    let button = button
        .child(Icon::new(IconName::Ellipsis).size_3p5())
        // It would cover the menu.
        .when(app.popup.is_none(), |button| {
            button.tooltip(|window, cx| Tooltip::new("More actions").build(window, cx))
        });
    popup::menu_button(button, menu, anchor, cx)
}

/// A [`dots_button`] that stands between other controls and is as big as they are.
pub(in crate::ui) fn dots_control(
    id: impl Into<ElementId>,
    menu: MenuOf,
    anchor: Anchor,
    app: &MusicApp,
    cx: &mut Context<MusicApp>,
) -> motion::Lights {
    let button = unlit_base(id, "More actions", cx).size(px(CONTROL));
    let button = with_dots(button, menu, anchor, app, cx);
    motion::lights(button, app.studio_palette().lit())
}

fn slim_base(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let over = theme.accent_foreground;
    let pointed = theme
        .accent
        .opacity(if theme.mode.is_dark() { 0.5 } else { 1. });
    let pressed = theme.accent;
    unlit_base(id, label, cx)
        .hover(move |d| d.bg(pointed).text_color(over))
        .active(move |d| d.bg(pressed))
}

/// What both have in common, before anything shows that the pointer is there.
fn unlit_base(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let ring = cx.theme().ring;
    div()
        .id(id)
        .size(px(ENTRY))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(rgba(0x00000000))
        .line_height(relative(1.25))
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label(label)
        .focusable()
        .tab_index(0)
        .focus_visible(move |d| d.border_color(ring))
        // Pressing a button leaves the focus where it was.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

pub(in crate::ui) fn divider(palette: theme::StudioPalette) -> Div {
    div().h(px(1.)).bg(palette.hairline)
}

/// A surface for related controls.
pub(in crate::ui) fn plain_card(palette: theme::StudioPalette) -> Div {
    div()
        .w_full()
        .p_6()
        .rounded_2xl()
        .bg(palette.card)
        .border_1()
        .border_color(palette.hairline)
        .flex()
        .flex_col()
        .gap_4()
}

pub(in crate::ui) fn card(
    title: &'static str,
    subtitle: &'static str,
    palette: theme::StudioPalette,
    cx: &App,
) -> Div {
    plain_card(palette).child(
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().text_base().font_weight(FontWeight::BOLD).child(title))
            .child(hint(subtitle, cx)),
    )
}

/// Between the content of a page and its edges.
const MARGIN: f32 = 32.;
/// Room that two columns of cards need side by side.
pub(in crate::ui) const TWO_COLUMNS: f32 = 1040.;
/// Lines get hard to follow from one end to the other beyond this.
pub(in crate::ui) const WIDEST: f32 = 1680.;

/// Cards of a page. On a wide one they share the room in two columns, and on a narrow one they
/// follow each other.
pub(in crate::ui) struct Columns {
    /// Above both columns.
    pub across: Option<Div>,
    pub first: Vec<Div>,
    pub second: Vec<Div>,
    /// Width of the first column, measured in widths of the second.
    pub share: f32,
    /// Room it takes to have two columns.
    pub room: f32,
}

impl Columns {
    pub fn new(first: Vec<Div>, second: Vec<Div>) -> Self {
        Self {
            across: None,
            first,
            second,
            share: 1.,
            room: TWO_COLUMNS,
        }
    }

    pub fn arrange(self, room: f32) -> Div {
        let stack = |cards: Vec<Div>| div().flex().flex_col().gap_5().children(cards);
        let body = if room >= self.room && !self.second.is_empty() {
            let column = |cards, share: f32| {
                stack(cards)
                    .flex_grow(share)
                    .flex_shrink(1.)
                    .flex_basis(px(0.))
                    .min_w_0()
            };
            div()
                .flex()
                .items_start()
                .gap_5()
                .child(column(self.first, self.share))
                .child(column(self.second, 1.))
        } else {
            stack(self.first.into_iter().chain(self.second).collect())
        };
        stack(self.across.into_iter().chain([body]).collect())
    }
}

impl MusicApp {
    /// Width that the cards of the page have together.
    pub(in crate::ui) fn card_room(&self, window: &Window) -> f32 {
        (self.page_width(window) - 2. * MARGIN).min(WIDEST)
    }
}

/// Small print.
pub(in crate::ui) fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Narrower than this, a description is hard to read, and the control goes below it.
const DESCRIPTION: f32 = 230.;

/// A setting with its control at the end of the line.
pub(in crate::ui) fn setting(
    title: &'static str,
    description: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x_6()
        .gap_y_3()
        .child(
            div()
                .flex_1()
                .min_w(px(DESCRIPTION))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(hint(description, cx)),
        )
        .child(
            div()
                .flex_shrink_0()
                // Pressing a switch leaves the focus where it was, like that of a button.
                .capture_any_mouse_down(|event, window, _| {
                    if event.button == MouseButton::Left {
                        window.prevent_default();
                    }
                })
                .child(control.into_any_element()),
        )
}

/// Turns something on or off.
pub(in crate::ui) fn switch(
    id: &'static str,
    label: &'static str,
    on: bool,
    change: fn(&mut MusicApp, bool, &mut Context<MusicApp>),
    cx: &mut Context<MusicApp>,
) -> Switch {
    Switch::new(id)
        .accessibility_label(label)
        .checked(on)
        .on_click(cx.listener(move |this, on: &bool, _, cx| {
            change(this, *on, cx);
            cx.notify();
        }))
}

/// A setting that is kept as it is chosen and needs nothing else.
pub(in crate::ui) fn preference(
    id: &'static str,
    label: &'static str,
    on: bool,
    field: fn(&mut Preferences) -> &mut bool,
    cx: &mut Context<MusicApp>,
) -> Switch {
    Switch::new(id)
        .accessibility_label(label)
        .checked(on)
        .on_click(cx.listener(move |this, on: &bool, _, cx| {
            *field(&mut this.preferences) = *on;
            this.persist_modes();
            cx.notify();
        }))
}

/// What a dialog is about.
pub(in crate::ui) fn dialog_title(title: impl Into<SharedString>) -> Div {
    div()
        .text_xl()
        // Tight, so that the room above it looks like that below the buttons.
        .line_height(relative(1.3))
        .font_weight(FontWeight::EXTRA_BOLD)
        .child(title.into())
}

/// The consequence of a dialog, in plain words.
pub(in crate::ui) fn dialog_text(text: &'static str, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// The button that carries out a dialog.
pub(in crate::ui) fn confirm(
    label: &'static str,
    danger: bool,
    action: impl Fn(&mut MusicApp, &mut Window, &mut Context<MusicApp>) + 'static,
    cx: &mut Context<MusicApp>,
) -> Button {
    let button = Button::new("confirm-dialog")
        .label(label)
        .on_click(cx.listener(move |this, _, window, cx| {
            action(this, window, cx);
            cx.notify();
        }));
    if danger {
        button.danger()
    } else {
        button.primary()
    }
}

/// Said in place of content that is not there.
pub(in crate::ui) fn nothing_here(
    icon: IconName,
    title: &'static str,
    advice: &'static str,
    cx: &App,
) -> Div {
    div()
        .py_12()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(
            Icon::new(icon)
                .size_8()
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(hint(advice, cx).text_center())
}
