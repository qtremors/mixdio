// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Every button of the app, and the sizes that whatever can be clicked or typed in shares. Fields,
//! buttons, and choices beside each other have the same height, so that they line up.
//!
//! A button answers to the pointer with the next frame and then eases on from there: it lights up,
//! gives way while it is held, and fades back.

use super::{
    motion::{DIM, Follow, LIGHT, SHIFT},
    *,
};
use gpui_kit::base::{Button as Base, StyledExt};
use gpui_kit::component::tooltip::Tooltip;

/// Height of buttons, fields, and choices.
pub(super) const CONTROL: f32 = 36.;
/// Height of what sits inside of another control, or in the dock, where room is short.
pub(super) const TOOL: f32 = 32.;
/// Height of what sits in the entries of a list.
pub(super) const ENTRY: f32 = 28.;

/// How far the surface of a button gives way on each side while it is held.
const GIVE: f32 = 1.5;
/// Strength of the light under the pointer, and while a button is held.
const OVER: f32 = 0.09;
const HELD: f32 = 0.16;

#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    #[default]
    Tonal,
    Plain,
    Primary,
    Danger,
    /// One of several choices. Whoever draws them marks the chosen one.
    Choice,
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub(super) struct Button {
    id: ElementId,
    base: Base,
    style: StyleRefinement,
    kind: Kind,
    height: f32,
    icon: Option<Icon>,
    icon_size: Option<f32>,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
    name: Option<SharedString>,
    tip: Option<SharedString>,
    corner: Option<f32>,
    toggled: Option<bool>,
    selected: bool,
    open: bool,
    disabled: bool,
    on_click: Option<OnClick>,
}

/// What a button remembers from frame to frame.
struct Feel {
    over: bool,
    held: bool,
    /// Pressed since the pointer came. The hint is not shown again until it has left.
    used: bool,
    light: Follow<f32>,
    give: Follow<f32>,
    fill: Follow<Hsla>,
    text: Follow<Hsla>,
    corner: Follow<f32>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            base: Base::new(id.clone()),
            id,
            style: StyleRefinement::default(),
            kind: Kind::default(),
            height: CONTROL,
            icon: None,
            icon_size: None,
            label: None,
            children: Vec::new(),
            name: None,
            tip: None,
            corner: None,
            toggled: None,
            selected: false,
            open: false,
            disabled: false,
            on_click: None,
        }
    }

    /// Without a surface until it is pointed at.
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Plain;
        self
    }

    /// The one thing a page or dialog is for.
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }

    pub fn choice(mut self) -> Self {
        self.kind = Kind::Choice;
        self
    }

    /// One of the heights above.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = Some(size);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// What is read out, if it is not the label.
    pub fn accessibility_label(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn tooltip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// The radius of its corners. It moves over to another one.
    pub fn corner(mut self, radius: f32) -> Self {
        self.corner = Some(radius);
        self
    }

    pub fn toggled(mut self, on: bool) -> Self {
        self.toggled = Some(on);
        self
    }

    pub fn on_click(mut self, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(act));
        self
    }

    /// Its surface, and what is drawn on it.
    fn colors(&self, cx: &App) -> (Hsla, Hsla) {
        let theme = cx.theme();
        let text = theme.foreground;
        match self.kind {
            // Dark words on a faded color could hardly be read.
            Kind::Primary | Kind::Danger if self.disabled => (text.opacity(0.09), text),
            Kind::Primary => (theme.primary, theme.primary_foreground),
            Kind::Danger => (theme.danger, theme.danger_foreground),
            Kind::Choice if self.selected => (text.opacity(0.), theme.primary_foreground),
            Kind::Choice => (text.opacity(0.), text.opacity(0.8)),
            _ if self.selected => (theme.primary.opacity(0.16), theme.primary),
            Kind::Tonal => (text.opacity(0.09), text),
            Kind::Plain => (text.opacity(0.), text),
        }
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl InteractiveElement for Button {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl Selectable for Button {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }

    fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    fn is_open(&self) -> bool {
        self.open
    }
}

impl Disableable for Button {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl DropdownMenu for Button {}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (fill, text) = self.colors(cx);
        let corner = self.corner.unwrap_or(self.height / 2.);
        let reduced = cx.reduce_motion();
        let feel = window.use_keyed_state(
            ElementId::NamedChild(self.id.clone().into(), "feel".into()),
            cx,
            |_, _| Feel {
                over: false,
                held: false,
                used: false,
                light: Follow::new(0.),
                give: Follow::new(0.),
                fill: Follow::new(fill),
                text: Follow::new(text),
                corner: Follow::new(corner),
            },
        );
        let now = Instant::now();
        let live = !self.disabled;
        let open = self.open;
        // Who presses a button knows what it does, and the button may be elsewhere afterwards.
        let tip = self.tip.filter(|_| !open && !feel.read(cx).used);
        let (light, give, fill, text, corner, moving) = feel.update(cx, |feel, _| {
            let held = live && feel.held && feel.over;
            let light = match (held, live && (feel.over || open)) {
                (true, _) => HELD,
                (false, true) => OVER,
                _ => 0.,
            };
            let pace = if light > 0. { LIGHT } else { DIM };
            let light = feel.light.toward(light, pace, reduced, now);
            let give = if held { GIVE } else { 0. };
            let give = feel.give.toward(give, pace, reduced, now);
            let fill = feel.fill.toward(fill, SHIFT, reduced, now);
            let text = feel.text.toward(text, SHIFT, reduced, now);
            let corner = feel.corner.toward(corner, SHIFT, reduced, now);
            let moving = feel.light.moving()
                || feel.give.moving()
                || feel.fill.moving()
                || feel.text.moving()
                || feel.corner.moving();
            (light, give, fill, text, corner, moving)
        });
        if moving {
            window.request_animation_frame();
        }

        let plain_icon = self.label.is_none() && self.children.is_empty();
        let icon_size = self
            .icon_size
            .unwrap_or(if plain_icon && self.height > ENTRY {
                18.
            } else {
                16.
            });
        let surface = div()
            .absolute()
            // The border of the button keeps room for the mark of the focus.
            .inset(px(give - 1.))
            .rounded(px(corner))
            .bg(fill)
            .child(
                div()
                    .size_full()
                    .rounded(px(corner))
                    .bg(text.opacity(light)),
            );
        let content = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .min_w_0()
            .children(
                self.icon
                    .map(|icon| icon.size(px(icon_size)).flex_shrink_0()),
            )
            .children(
                self.label
                    .clone()
                    .map(|label| div().min_w_0().truncate().child(label)),
            )
            .children(self.children);

        // One in the color of the button itself could not be seen.
        let ring = match self.kind {
            Kind::Primary | Kind::Danger => cx.theme().foreground,
            Kind::Choice if self.selected => cx.theme().foreground,
            _ => cx.theme().ring,
        };
        let (over, down, up, away) = (feel.clone(), feel.clone(), feel.clone(), feel);
        let hold = |feel: Entity<Feel>, held: bool| {
            move |cx: &mut App| {
                if feel.read(cx).held != held {
                    feel.update(cx, |feel, cx| {
                        feel.held = held;
                        feel.used |= held;
                        cx.notify();
                    });
                }
            }
        };
        let (down, up, away) = (hold(down, true), hold(up, false), hold(away, false));
        self.base
            .disabled(self.disabled)
            .when_some(self.name.or(self.label), |button, name| {
                button.accessibility_label(name)
            })
            .when_some(self.toggled, |button, on| button.aria_toggled(on.into()))
            .when_some(self.on_click, |button, act| button.on_click(act))
            .relative()
            .flex_shrink_0()
            .h(px(self.height))
            .map(|button| match plain_icon {
                true => button.w(px(self.height)),
                false if self.height < CONTROL => button.px_3(),
                false => button.px_4(),
            })
            .border_1()
            .border_color(rgba(0x00000000))
            .rounded(px(corner))
            .focus_visible(move |button| button.border_color(ring))
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .line_height(relative(1.25))
            .whitespace_nowrap()
            .text_color(text)
            .cursor_default()
            .when(self.disabled, |button| button.opacity(0.5))
            .on_hover(move |inside, _, cx| {
                over.update(cx, |feel, cx| {
                    feel.over = *inside;
                    feel.used &= *inside;
                    cx.notify();
                });
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // Pressing a button leaves the focus where it was.
                window.prevent_default();
                down(cx);
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| away(cx))
            .when_some(tip, |button, tip| {
                button.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .child(surface)
            .child(content)
            .refine_style(&self.style)
    }
}
