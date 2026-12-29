// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Building blocks that several pages share, so that they look and behave alike.

use super::*;
use gpui_kit::component::tooltip::Tooltip;
use std::rc::Rc;

/// What a control does with the entry or value that was chosen.
type Chosen<T> = Rc<dyn Fn(&mut MusicApp, T, &mut Window, &mut Context<MusicApp>)>;

/// One choice out of a few, side by side.
pub(in crate::ui) fn segments(
    id: &'static str,
    labels: &[&'static str],
    current: Option<usize>,
    choose: impl Fn(&mut MusicApp, usize, &mut Window, &mut Context<MusicApp>) + 'static,
    palette: theme::StudioPalette,
    cx: &mut Context<MusicApp>,
) -> Div {
    div()
        .p(px(3.))
        .rounded_full()
        .bg(palette.pill)
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .children(choices(id, labels, current, Rc::new(choose), cx))
}

fn choices(
    id: &'static str,
    labels: &[&'static str],
    current: Option<usize>,
    choose: Chosen<usize>,
    cx: &mut Context<MusicApp>,
) -> Vec<Button> {
    let mut buttons = Vec::with_capacity(labels.len());
    for (index, label) in labels.iter().enumerate() {
        let active = current == Some(index);
        let choose = Rc::clone(&choose);
        let button = Button::new((id, index))
            .small()
            .rounded_full()
            .label(*label)
            .selected(active)
            .on_click(cx.listener(move |this, _, window, cx| {
                choose(this, index, window, cx);
                cx.notify();
            }));
        buttons.push(if active {
            button.primary()
        } else {
            button.ghost()
        });
    }
    buttons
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
        .small()
        .rounded_full()
        .icon(icon.size_4())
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
    let label = label.into();
    let button = slim_base(id, label, cx)
        .child(Icon::new(IconName::Ellipsis).size_3p5())
        // It would cover the menu.
        .when(app.popup.is_none(), |button| {
            button.tooltip(|window, cx| Tooltip::new("More actions").build(window, cx))
        });
    popup::menu_button(button, menu, anchor, cx)
}

fn slim_base(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let ring = theme.ring;
    let over = theme.accent_foreground;
    let pointed = theme
        .accent
        .opacity(if theme.mode.is_dark() { 0.5 } else { 1. });
    let pressed = theme.accent;
    div()
        .id(id)
        .size_6()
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
        .hover(move |d| d.bg(pointed).text_color(over))
        .active(move |d| d.bg(pressed))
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

/// Small print.
pub(in crate::ui) fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A setting with its control at the end of the line.
pub(in crate::ui) fn setting(
    title: &'static str,
    description: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    div()
        .w_full()
        .py_2()
        .flex()
        .items_center()
        .justify_between()
        .gap_6()
        .child(
            div()
                .flex_1()
                .min_w_0()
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
        .child(div().flex_shrink_0().child(control.into_any_element()))
}

/// Turns something on or off.
pub(in crate::ui) fn switch(
    id: &'static str,
    on: bool,
    change: fn(&mut MusicApp, bool, &mut Context<MusicApp>),
    cx: &mut Context<MusicApp>,
) -> Switch {
    Switch::new(id)
        .checked(on)
        .on_click(cx.listener(move |this, on: &bool, _, cx| {
            change(this, *on, cx);
            cx.notify();
        }))
}

/// A setting that is kept as it is chosen and needs nothing else.
pub(in crate::ui) fn preference(
    id: &'static str,
    on: bool,
    field: fn(&mut Preferences) -> &mut bool,
    cx: &mut Context<MusicApp>,
) -> Switch {
    Switch::new(id)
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
        .rounded_full()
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
