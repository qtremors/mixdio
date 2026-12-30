// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Entries of a list shown as artwork: tracks, albums, artists, genres, and playlists.

use super::{
    rows::{apart, highlight},
    *,
};

impl MusicApp {
    /// One cell of a grid: a collection, or a track with its artwork.
    pub(in crate::ui) fn render_card(
        &self,
        index: usize,
        cell: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.listed().get(index).cloned() {
            Some(Row::Song {
                song,
                entry,
                queue_index,
            }) => {
                let place = self.place_of(entry, queue_index);
                self.render_song_card(index, song, place, cell, window, cx)
            }
            Some(row) => self.render_collection_card(
                row,
                format!("card-{}-{index}", self.page_revision),
                scrolling::FocusTarget::Gallery(index),
                cell,
                window,
                cx,
            ),
            None => div().into_any_element(),
        }
    }

    /// A play button that appears over artwork while the pointer is on its card.
    fn hover_play(id: SharedString, light: f32, label: String) -> (Div, Button) {
        let holder = apart(div())
            .absolute()
            .bottom_2()
            .right_2()
            .opacity(light)
            .when(light == 0., |d| d.invisible());
        let button = Button::new(id)
            .primary()
            .icon(crate::ui::assets::Solid::Play.icon())
            .icon_size(16.)
            .accessibility_label(label);
        (holder, button)
    }

    /// Box in the corner of a card while choosing several.
    fn card_box(
        &self,
        index: Option<usize>,
        title: &str,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let index = index.filter(|_| self.selection.choosing)?;
        Some(
            div()
                .absolute()
                .top_2()
                .left_2()
                .p_1()
                .rounded_md()
                .bg(cx.theme().background.opacity(0.85))
                .child(self.selection_box(index, title, selected, cx)),
        )
    }

    fn render_song_card(
        &self,
        index: usize,
        song: Arc<Song>,
        place: Place,
        cell: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let queue_index = place.queue_index;
        let palette = self.studio_palette();
        let playing = match queue_index {
            Some(position) => self.queue.current_index() == Some(position),
            None => self.queue.current().is_some_and(|s| s.id == song.id),
        };
        let selected = self
            .listed()
            .get(index)
            .is_some_and(|row| self.selection.contains(row));
        let sounding = playing && self.is_playing;
        let drag = self.drag_of(
            Target::Track(Arc::clone(&song), place),
            &song.title,
            selected,
        );
        let id = ("song-card", index);
        let marked = (false, selected);
        let (card, light) = highlight(div().id(id), id, marked, palette, window, cx);
        let (holder, play) = Self::hover_play(
            format!("song-card-play-{index}").into(),
            light,
            format!("{} {}", if sounding { "Pause" } else { "Play" }, song.title),
        );
        let play = play.when(sounding, |button| {
            button.icon(crate::ui::assets::Solid::Pause.icon().size_4())
        });
        let menu = MenuOf::track(&song, place, selected);
        card.w(px(cell))
            .flex_shrink_0()
            .p_2()
            .rounded_xl()
            .child(
                div()
                    .relative()
                    .child(collection_artwork(
                        Some(song.shown_cover()),
                        cell - 16.,
                        false,
                        cx,
                    ))
                    .child(
                        holder.child(play.on_click(cx.listener(move |this, _, window, cx| {
                            if playing {
                                this.toggle();
                                this.queue_changed();
                                cx.notify();
                            } else {
                                this.play_row(index, queue_index, window, cx);
                            }
                        }))),
                    )
                    .children(self.card_box(Some(index), &song.title, selected, cx)),
            )
            .child(
                div()
                    .mt_2()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .when(playing, |d| d.text_color(cx.theme().primary))
                    .child(song.title.clone()),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(song.artist.clone()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| this.point_at_entry(index, cx)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if !this.click_entry(index, event, cx) && event.click_count() == 2 {
                    this.play_row(index, queue_index, window, cx);
                }
            }))
            .map(|entry| dragging::draggable(entry, drag))
            .map(|card| popup::with_menu(card, menu, false, cx))
            .into_any_element()
    }

    pub(in crate::ui) fn render_collection_card(
        &self,
        row: Row,
        key: String,
        target: scrolling::FocusTarget,
        cell: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Shelves on Home have nothing to select from.
        let index = match &target {
            scrolling::FocusTarget::Gallery(index) => Some(*index),
            _ => None,
        };
        let selected = index.is_some() && self.selection.contains(&row);
        let Row::Group {
            title,
            subtitle,
            cover,
            page,
            ..
        } = row
        else {
            return div().into_any_element();
        };
        let menu = MenuOf::collection(&page, selected);
        let drag = self.drag_of(Target::Collection(page.clone()), &title, selected);
        let tile = cell - 16.;
        let artist = matches!(page, Page::Artist(_));
        let artwork = collection_artwork(cover, tile, matches!(page, Page::Artist(_)), cx);
        let focus = self.collection_focus(&key, target, window, cx);
        let keyboard = focus.is_focused(window);
        let keyboard_page = page.clone();
        let play_page = page.clone();
        let label = format!("{title}, {subtitle}");
        let palette = self.studio_palette();
        let key = SharedString::from(key);
        let marked = (false, selected);
        let (card, light) = highlight(
            div().id(key.clone()),
            key.clone(),
            marked,
            palette,
            window,
            cx,
        );
        let (holder, play) =
            Self::hover_play(format!("play-{key}").into(), light, format!("Play {title}"));
        card.track_focus(&focus)
            .tab_index(0)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(label)
            .border_1()
            .border_color(rgba(0x00000000))
            .focus_visible(|d| d.border_color(cx.theme().ring))
            .on_action(
                cx.listener(move |this, _: &ActivateCollection, window, cx| {
                    this.navigate(keyboard_page.clone(), window, cx)
                }),
            )
            .w(px(cell))
            .flex_shrink_0()
            // With its border as much room as around the card of a track.
            .p(px(7.))
            .rounded_xl()
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .child(artwork)
                    .child(
                        holder.child(play.on_click(cx.listener(move |this, _, _, cx| {
                            this.play_songs(this.songs_of(&play_page), false, cx);
                        }))),
                    )
                    .children(self.card_box(index, &title, selected, cx)),
            )
            .child(
                div()
                    .mt_2()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .when(artist, |d| d.text_center())
                    .child(title),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .when(artist, |d| d.text_center())
                    .child(subtitle),
            )
            .when_some(index, |d, index| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| this.point_at_entry(index, cx)),
                )
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if !index.is_some_and(|index| this.click_entry(index, event, cx)) {
                    this.navigate(page.clone(), window, cx);
                }
            }))
            .map(|entry| dragging::draggable(entry, drag))
            .map(|card| popup::with_menu(card, menu, keyboard, cx))
            .into_any_element()
    }
}
