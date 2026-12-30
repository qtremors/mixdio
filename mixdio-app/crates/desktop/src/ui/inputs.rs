// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Shared input geometry. Keep the content line taller than its font metrics and
//! prevent flex layouts from squeezing the editor below its intended height.
use super::{button::CONTROL, *};
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Textarea, TextareaState};

/// A field for one line, as high as the buttons beside it. The toolkit only starts typing where the
/// text itself is clicked; here the whole field answers, up to its border.
#[derive(IntoElement)]
pub(super) struct Field {
    state: Entity<InputState>,
    input: Input,
    disabled: bool,
}

pub(super) fn field(state: &Entity<InputState>) -> Field {
    Field {
        state: state.clone(),
        input: Input::new(state)
            .small()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .text_size(px(14.))
            .line_height(px(22.))
            .min_h(px(CONTROL))
            .max_h(px(CONTROL))
            .px(px(16.))
            .py(px((CONTROL - 24.) / 2.))
            .rounded_full(),
        disabled: false,
    }
}

impl Field {
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.input = self.input.aria_label(label);
        self
    }

    pub fn cleanable(mut self) -> Self {
        self.input = self.input.cleanable(true);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.input = self.input.disabled(disabled);
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Field {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (state, disabled) = (self.state, self.disabled);
        // The caret shows where typing goes, so a thin edge is enough beside it.
        let input = self.input.focus_bordered(false);
        let input = if state.focus_handle(cx).is_focused(window) {
            input.border_color(cx.theme().ring)
        } else {
            input
        };
        div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .child(input)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !disabled && !state.focus_handle(cx).is_focused(window) {
                    state.update(cx, |state, cx| state.focus(window, cx));
                }
            })
    }
}

pub(super) fn paragraph(state: &Entity<TextareaState>, height: f32) -> Textarea {
    Textarea::new(state)
        .large()
        .h(px(height))
        .min_h(px(height))
        .max_h(px(height))
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .p_0()
        .text_size(px(14.))
        .line_height(px(22.))
        .rounded_xl()
}
