// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Lists of tracks and collections: their rows, menus, and dragging.

mod cells;
mod collection;
mod track;

use super::{
    controls::{dots_button, slim_button},
    *,
};

/// Around controls inside a row or card, so that using them does not also click what holds them.
pub(super) fn apart(content: Div) -> Div {
    content.on_mouse_up(MouseButton::Left, |_, _, cx| {
        if !cx.has_active_drag() {
            cx.stop_propagation();
        }
    })
}

/// Mark an entry that plays or is selected, and light it up under the pointer. Also tells how far it
/// is lit.
pub(super) fn highlight(
    entry: Stateful<Div>,
    id: impl Into<ElementId>,
    marked: (bool, bool),
    palette: theme::StudioPalette,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, f32) {
    let primary = cx.theme().primary;
    let strength = match marked {
        (_, true) => 0.18,
        (true, false) => 0.09,
        (false, false) => {
            let surface = motion::Surface::bare(palette.card, palette.card_high);
            return motion::lit(entry, id, surface, window, cx);
        }
    };
    let surface = motion::Surface {
        rest: primary.opacity(strength),
        over: primary.opacity(strength + 0.05),
        held: primary.opacity(strength + 0.1),
    };
    motion::lit(entry, id, surface, window, cx)
}

impl MusicApp {
    pub(in crate::ui) fn play_row(
        &mut self,
        index: usize,
        queue_index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        if let Some(qindex) = queue_index {
            if self.queue.select(qindex).is_none() {
                return;
            }
        } else {
            let Some(selected) = song_index(self.listed(), index) else {
                return;
            };
            self.queue.replace(self.visible_songs(), selected);
            self.selection.clear_queued();
            self.clear_undo_queue();
        }
        self.load_current();
        self.queue_changed();
        cx.notify();
    }

    /// What dragging an entry takes along: all of the selection, if the entry is part of it.
    pub(super) fn drag_of(&self, target: Target, title: &str, selected: bool) -> Drag {
        let several = selected && self.selection.len() > 1;
        Drag {
            target: if several { Target::Selection } else { target },
            title: title.to_owned().into(),
            count: if several { self.selection.len() } else { 1 },
        }
    }

    fn render_heading_row(&self, title: &str, cx: &App) -> AnyElement {
        div()
            .w_full()
            .h(px(self.row_height()))
            // Starts where the title of the page does.
            .pr_3()
            .pb(px(6.))
            .flex()
            .items_end()
            .text_sm()
            .font_weight(FontWeight::EXTRA_BOLD)
            .text_color(cx.theme().foreground)
            .child(title.to_owned())
            .into_any_element()
    }

    /// Selected rows that follow each other look like one block.
    fn join_selected(&self, row: Stateful<Div>, index: usize, selected: bool) -> Stateful<Div> {
        let rows = self.listed();
        let joins = |other: Option<&Row>| {
            selected && other.is_some_and(|other| self.selection.contains(other))
        };
        let above = joins(index.checked_sub(1).and_then(|above| rows.get(above)));
        let below = joins(rows.get(index + 1));
        row.when(!above, |row| row.rounded_t_lg())
            .when(!below, |row| row.rounded_b_lg())
    }

    /// Box shown on every entry while choosing several.
    pub(super) fn selection_box(
        &self,
        index: usize,
        title: &str,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        apart(div().flex_shrink_0()).child(
            Checkbox::new(("select-entry", index))
                .accessibility_label(format!("Select {title}"))
                .checked(selected)
                .on_click(cx.listener(move |this, _: &bool, _, cx| {
                    this.toggle_entry(index, cx);
                })),
        )
    }

    pub(in crate::ui) fn render_row(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(row) = self.listed().get(index).cloned() else {
            return div().into_any_element();
        };
        let selected = self.selection.contains(&row);
        match row {
            Row::Heading(title) => self.render_heading_row(&title, cx),
            row @ Row::Group { .. } => self.render_group_row(row, index, window, cx),
            Row::Song {
                song,
                entry,
                queue_index,
            } => {
                let place = self.place_of(entry, queue_index);
                self.render_track_row(&song, place, index, selected, window, cx)
            }
        }
    }

    /// Where an entry of the current page is stored.
    pub(in crate::ui) fn place_of(&self, entry: Option<i64>, queue_index: Option<usize>) -> Place {
        Place {
            queue_index,
            playlist: match (&self.page, entry) {
                (Page::Playlist(playlist), Some(entry)) => Some((*playlist, entry)),
                _ => None,
            },
        }
    }
}
