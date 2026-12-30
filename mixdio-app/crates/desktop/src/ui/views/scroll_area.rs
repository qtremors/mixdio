// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Areas that scroll. Their scrollbars lie beside the content instead of in it, where they would
//! count as part of it, and stay clear of the dock floating over the end of the page.

use super::*;

/// An area of a page as long as its content, with room at its end for the dock.
pub(in crate::ui) fn page_area(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_8()
        .pb(px(columns::DOCK_SPACE + 16.))
        .overflow_y_scroll()
}

/// Fill what is left of the page with an area that scrolls.
pub(in crate::ui) fn scrolled(area: Stateful<Div>, handle: &ScrollHandle) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(area.size_full().track_scroll(handle))
        .child(glide::wheel(handle))
        .child(above_dock(
            Scrollbar::vertical(handle),
            handle.max_offset().y,
            handle.bounds(),
        ))
}

/// The scrollbar of a list. Lists inside the page margin move it out to the window's edge, away
/// from their buttons.
pub(in crate::ui) fn list_scrollbar(handle: &UniformListScrollHandle) -> Div {
    let base = handle.0.borrow().base_handle.clone();
    above_dock(
        Scrollbar::vertical(handle),
        base.max_offset().y,
        base.bounds(),
    )
    .child(glide::wheel(&base))
}

fn above_dock(bar: Scrollbar, furthest: Pixels, view: Bounds<Pixels>) -> Div {
    // The track is this much shorter than the view, and so is the length it stands for.
    let length = furthest + view.size.height - px(columns::DOCK_SPACE);
    div()
        .absolute()
        .top_0()
        .right_0()
        .bottom(px(columns::DOCK_SPACE))
        .w(px(16.))
        .child(
            bar.viewport_from_layout()
                .scroll_size(size(px(16.), length)),
        )
}
