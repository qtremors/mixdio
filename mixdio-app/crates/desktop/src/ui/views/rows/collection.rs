// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Albums, artists, folders, and other collections in a list.

use super::*;

/// Small artwork at the start of a row, round for artists.
fn row_artwork(cover: Option<PathBuf>, size: f32, round: bool, cx: &App) -> AnyElement {
    match cover {
        Some(path) if round => covers::cover_image(path, size)
            .size(px(size))
            .rounded_full()
            .into_any_element(),
        cover => cover_element(cover, size, cx),
    }
}

impl MusicApp {
    /// A collection in a list: with columns on pages of collections, plain among tracks.
    pub(super) fn render_group_row(
        &mut self,
        row: Row,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.selection.contains(&row);
        let Row::Group {
            title,
            subtitle,
            cover,
            page,
            stats,
        } = row
        else {
            return div().into_any_element();
        };
        let menu = MenuOf::collection(&page, selected);
        let drag = self.drag_of(Target::Collection(page.clone()), &title, selected);
        let focus = self.collection_focus(
            &format!("table-{}-{index}", self.page_revision),
            super::super::scrolling::FocusTarget::Table(index),
            window,
            cx,
        );
        let keyboard = focus.is_focused(window);
        let palette = self.studio_palette();
        let compact = self.view().layout == Layout::Compact;
        let collections = self
            .view_kind()
            .is_some_and(|kind| kind.lists_collections());
        let table = collections.then(|| self.collection_columns(window));
        let artist = match &page {
            Page::Album(_, artist) => artist.clone(),
            _ => String::new(),
        };
        // Columns already say what the second line would.
        let subtitle = (!compact && (!collections || matches!(page, Page::Folder(_))))
            .then_some(subtitle)
            .or_else(|| {
                (!compact && table.is_some_and(|t| t.artist == 0.) && !artist.is_empty())
                    .then(|| artist.clone())
            });
        let activated = page.clone();
        let play_page = page.clone();
        let muted = cx.theme().muted_foreground;
        let mono = cx.theme().mono_font_family.clone();
        let number = |width: f32, text: String| {
            div()
                .w(px(width))
                .flex_shrink_0()
                .text_right()
                .font_family(mono.clone())
                .text_xs()
                .text_color(muted)
                .child(text)
        };
        let round = matches!(page, Page::Artist(_));
        let size = if compact { 24. } else { 38. };
        let id = ("group", index);
        let (row, _) = highlight(div().id(id), id, (false, selected), palette, window, cx);
        let mut element = row
            .track_focus(&focus)
            .tab_stop(true)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(format!("Open {title}"))
            .border_1()
            .border_color(rgba(0x00000000))
            .focus_visible(|d| d.border_color(cx.theme().primary))
            .on_action(
                cx.listener(move |this, _: &ActivateCollection, window, cx| {
                    this.navigate(activated.clone(), window, cx)
                }),
            )
            .w_full()
            .h(px(self.row_height()))
            // With its border as much as the headings and tracks have.
            .px(px(11.))
            .map(|row| self.join_selected(row, index, selected))
            .flex()
            .items_center()
            .gap_3()
            .cursor_pointer()
            .when(self.selection.choosing, |d| {
                d.child(self.selection_box(index, &title, selected, cx))
            })
            // Among tracks, covers and names line up with theirs, which come after a number.
            .when(!collections, |d| {
                d.child(div().w(px(columns::NUMBER)).flex_shrink_0())
            })
            .child(
                div()
                    .w(px(columns::ARTWORK))
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .child(row_artwork(cover, size, round, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(title.clone()),
                    )
                    .when_some(subtitle, |d, subtitle| {
                        d.child(div().truncate().text_xs().text_color(muted).child(subtitle))
                    }),
            );
        if let Some(table) = table {
            if table.artist > 0. {
                element = element.child(
                    div()
                        .w(px(table.artist))
                        .flex_shrink_0()
                        .truncate()
                        .text_xs()
                        .text_color(muted)
                        .child(artist),
                );
            }
            if table.year > 0. {
                let year = stats.year.map(|year| year.to_string());
                element = element.child(number(table.year, year.unwrap_or_default()));
            }
            for (width, value) in [
                (table.albums, stats.albums.to_string()),
                (table.tracks, stats.tracks.to_string()),
                (table.time, duration_label(stats.duration)),
                (
                    table.plays,
                    // A column of zeros says less than an empty one.
                    if stats.plays == 0 {
                        String::new()
                    } else {
                        stats.plays.to_string()
                    },
                ),
            ] {
                if width > 0. {
                    element = element.child(number(width, value));
                }
            }
        }
        let play = slim_button(("group-play", index), format!("Play {title}"), "Play", cx)
            .child(crate::ui::assets::Solid::Play.icon().size_3())
            .text_color(muted)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.play_songs(this.songs_of(&play_page), false, cx);
            }));
        let arrow = Icon::new(IconName::ChevronRight)
            .size(px(14.))
            .text_color(muted.opacity(0.6));
        // As wide as the two buttons at the end of a track.
        let ending = div()
            .flex_shrink_0()
            .flex()
            .child(apart(div()).child(play))
            .child(
                div()
                    .size(px(button::ENTRY))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(arrow),
            );
        element
            .child(ending)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| this.point_at_entry(index, cx)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if !this.click_entry(index, event, cx) {
                    this.navigate(page.clone(), window, cx);
                }
            }))
            .map(|entry| dragging::draggable(entry, drag))
            .map(|row| popup::with_menu(row, menu, keyboard, cx))
            .into_any_element()
    }
}
