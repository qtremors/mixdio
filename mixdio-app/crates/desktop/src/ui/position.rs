// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Where the entries of the current list are, and bringing one of them into view.

use super::*;

impl MusicApp {
    /// Choose a track of the current list and bring it into view.
    pub(in crate::ui) fn choose_song(&mut self, id: i64, cx: &mut Context<Self>) {
        let place = self
            .listed()
            .iter()
            .position(|row| matches!(row, Row::Song { song, .. } if song.id == id));
        if let Some(index) = place {
            self.choose(|selection, rows| selection.only(rows, index));
            self.table_scroll
                .scroll_to_item(index, ScrollStrategy::Center);
            self.gallery_scroll
                .scroll_to_item(index / self.gallery_columns.max(1), ScrollStrategy::Center);
            cx.notify();
        }
    }

    /// Choose an entry and bring it into view.
    pub(in crate::ui) fn go_to_entry(&mut self, index: usize, window: &Window) {
        self.choose(|selection, rows| selection.only(rows, index));
        // Among its neighbours, when it is not in view already.
        self.scroll_to(index, 0.5, window);
    }

    /// Height of one line of the current list.
    fn line_height(&self, window: &Window) -> f32 {
        let layout = self.view().layout;
        if layout.is_grid() {
            self.grid(window, layout).cell + columns::CARD_TEXT
        } else {
            self.row_height()
        }
    }

    fn list_handle(&self) -> ScrollHandle {
        let list = if self.view().layout.is_grid() {
            &self.gallery_scroll
        } else {
            &self.table_scroll
        };
        list.0.borrow().base_handle.clone()
    }

    /// First entry that is completely visible.
    pub(super) fn first_shown(&self, window: &Window) -> usize {
        let scrolled = -f32::from(self.list_handle().offset().y);
        let line = (scrolled / self.line_height(window)).ceil().max(0.) as usize;
        let columns = if self.view().layout.is_grid() {
            self.gallery_columns
        } else {
            1
        };
        (line * columns).min(self.listed().len().saturating_sub(1))
    }

    /// Scroll just far enough to show an entry above the dock.
    pub(in crate::ui) fn reveal(&mut self, index: usize, window: &Window) {
        self.scroll_to(index, 0., window);
    }

    /// Bring an entry into view, with a part of the free space beyond it.
    fn scroll_to(&mut self, index: usize, beyond: f32, window: &Window) {
        let height = self.line_height(window);
        let line = if self.view().layout.is_grid() {
            index / self.gallery_columns.max(1)
        } else {
            index
        };
        let handle = self.list_handle();
        let view = f32::from(handle.bounds().size.height) - columns::DOCK_SPACE;
        let mut offset = handle.offset();
        let (top, bottom) = (line as f32 * height, (line + 1) as f32 * height);
        let scrolled = -f32::from(offset.y);
        let beyond = (view - height).max(0.) * beyond;
        let wanted = if top < scrolled {
            top - beyond
        } else if bottom > scrolled + view {
            bottom - view + beyond
        } else {
            return;
        };
        offset.y = px(-wanted.max(0.));
        handle.set_offset(offset);
    }

    /// Where the name of an entry in view is on the screen.
    pub(in crate::ui) fn place_on_screen(&self, index: usize, window: &Window) -> Point<Pixels> {
        const NAME: f32 = 120.;
        let columns = if self.view().layout.is_grid() {
            self.gallery_columns.max(1)
        } else {
            1
        };
        let handle = self.list_handle();
        let view = handle.bounds();
        let height = self.line_height(window);
        let width = f32::from(view.size.width) / columns as f32;
        let across = (index % columns) as f32 * width + (width / 2.).min(NAME);
        let down = ((index / columns) as f32 + 0.5) * height;
        view.origin + gpui_kit::point(px(across), handle.offset().y + px(down))
    }
}
