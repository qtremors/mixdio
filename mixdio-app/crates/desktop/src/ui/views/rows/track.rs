// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! A track in a list.

use super::*;
use mixdio_core::checkup::Issue;

struct TrackRow<'a> {
    song: &'a Arc<Song>,
    place: Place,
    index: usize,
    table: &'a columns::TableColumns,
}

impl MusicApp {
    pub(super) fn render_track_row(
        &mut self,
        song: &Arc<Song>,
        place: Place,
        index: usize,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (queue_index, playlist) = (place.queue_index, place.playlist);
        let playing = if let Some(qindex) = queue_index {
            self.queue.current_index() == Some(qindex)
        } else {
            self.queue.current().is_some_and(|s| s.id == song.id)
        };
        let palette = self.studio_palette();
        let table = self.table_columns(window);
        let subtitle = self.track_subtitle(song, &table);
        let shows_place = self.tells_tracks_apart_by_place();
        let compact = self.view().layout == Layout::Compact;
        let group = SharedString::from(format!("track-row-{index}"));
        let mut row = div()
            .id(("track", index))
            .group(group.clone())
            .w_full()
            .h(px(self.row_height()))
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .map(|row| self.join_selected(row, index, selected));
        let marked = (playing, selected);
        (row, _) = highlight(row, ("track", index), marked, palette, window, cx);
        row = row
            .when(self.selection.choosing, |row| {
                row.child(self.selection_box(index, &song.title, selected, cx))
            })
            .child(self.play_cell(song, index, queue_index, playing, group.clone(), cx))
            .when(self.row_artwork(), |row| {
                row.child(cover_element(Some(song.shown_cover()), 38., cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(compact, |d| d.flex().items_baseline().gap_2())
                    .child(
                        div()
                            .truncate()
                            .font_weight(if playing {
                                FontWeight::BOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .when(playing, |d| d.text_color(cx.theme().primary))
                            .child(song.title.clone()),
                    )
                    .when_some(subtitle, |d, subtitle| {
                        d.child(
                            div()
                                .truncate()
                                // The end of a path says the most.
                                .when(shows_place, |d| d.text_ellipsis_start())
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(subtitle),
                        )
                    }),
            )
            .children(
                table
                    .columns
                    .iter()
                    .map(|(column, width)| {
                        self.render_song_cell(song, *column, *width, index, window, cx)
                    })
                    .collect::<Vec<_>>(),
            )
            .child(
                div()
                    .w(px(columns::TIME))
                    .flex_shrink_0()
                    .flex()
                    // Hours do not fit, and reach into the space before this column.
                    .justify_end()
                    .whitespace_nowrap()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(div().flex_shrink_0().child(duration_label(song.duration))),
            );
        let drag = self.drag_of(
            Target::Track(Arc::clone(song), place),
            &song.title,
            selected,
        );
        row = row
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
            .when(self.can_reorder(), |row| {
                let mark = cx.theme().primary;
                row.drag_over::<Drag>(move |row, _, _, _| row.bg(mark.opacity(0.3)))
                    .on_drop(cx.listener(move |this, drag: &Drag, _, cx| {
                        if let Some((playlist, entry)) = playlist {
                            this.drop_on_playlist(drag, playlist, Some(entry));
                        } else {
                            this.drop_on_queue(drag, queue_index);
                        }
                        cx.notify();
                    }))
            });
        let track = TrackRow {
            song,
            place,
            index,
            table: &table,
        };
        let menu = MenuOf::track(song, place, selected);
        let row = row.child(self.track_actions(&track, group, menu.clone(), cx));
        popup::with_menu(row, menu, false, cx).into_any_element()
    }

    /// Copies and split albums only differ in where they are.
    fn tells_tracks_apart_by_place(&self) -> bool {
        matches!(
            self.page,
            Page::Issue(Issue::Duplicates | Issue::SplitAlbums)
        )
    }

    /// The path of a file from its music folder on.
    fn place_in_library(&self, file: &std::path::Path) -> String {
        let above = self
            .snapshot
            .roots
            .iter()
            .filter(|root| file.starts_with(root))
            .filter_map(|root| root.parent())
            .min_by_key(|above| above.as_os_str().len());
        let place = above.and_then(|above| file.strip_prefix(above).ok());
        place.unwrap_or(file).display().to_string()
    }

    /// What the columns of the table do not say.
    fn track_subtitle(&self, song: &Song, table: &columns::TableColumns) -> Option<String> {
        match &self.page {
            Page::Album(_, album_artist) => (!song.artist.is_empty()
                && song.artist != *album_artist)
                .then(|| song.artist.clone()),
            _ if self.tells_tracks_apart_by_place() => Some(self.place_in_library(&song.path)),
            _ if table.shows(Column::Artist) => None,
            _ if table.shows(Column::Album) => Some(song.artist.clone()),
            _ => Some(format!("{} · {}", song.artist, song.album)),
        }
    }

    /// The buttons at the end of a track. Those for arranging appear under the pointer.
    fn track_actions(
        &self,
        track: &TrackRow,
        group: SharedString,
        menu: MenuOf,
        cx: &mut Context<Self>,
    ) -> Div {
        let &TrackRow {
            song,
            place,
            index,
            table,
        } = track;
        let (id, playlist) = (song.id, place.playlist);
        let foreground = cx.theme().foreground;
        let mut actions = apart(div())
            .w(px(table.actions))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_end()
            // Quiet beside the titles until the pointer is on the row.
            .text_color(cx.theme().muted_foreground)
            .group_hover(group.clone(), |d| d.text_color(foreground));
        if place.queue_index.is_some() || playlist.is_some() {
            // The track menu has these too, so the keyboard skips them.
            let mut arrange = div()
                .flex_1()
                .flex()
                .items_center()
                .justify_around()
                .invisible()
                .group_hover(group, |d| d.visible());
            if table.reorder {
                let last = self.rows.len().saturating_sub(1);
                for (label, up, icon) in [
                    ("Move up", true, IconName::ChevronUp),
                    ("Move down", false, IconName::ChevronDown),
                ] {
                    let nowhere = index == if up { 0 } else { last };
                    arrange = arrange.child(
                        slim_button((label, index), label, label, cx)
                            .tab_stop(false)
                            .child(Icon::new(icon).size_3p5())
                            .when(nowhere, |button| button.opacity(0.4))
                            .when(!nowhere, |button| {
                                button.on_click(cx.listener(move |this, _, _, cx| {
                                    this.move_row(place, if up { -1 } else { 1 }, cx);
                                }))
                            }),
                    );
                }
            }
            let label = if playlist.is_some() {
                "Remove from playlist"
            } else {
                "Remove from queue"
            };
            arrange = arrange.child(
                slim_button(("remove", index), label, label, cx)
                    .tab_stop(false)
                    .child(Icon::new(IconName::X).size_3p5())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remove_place(place);
                        cx.notify();
                    })),
            );
            actions = actions.child(arrange);
        }
        let outside = song.is_outside();
        actions
            .child(
                slim_button(
                    ("favorite", index),
                    if outside {
                        "Add this track to your library to favorite it".into()
                    } else if song.favorite {
                        format!("Remove {} from favorites", song.title)
                    } else {
                        format!("Add {} to favorites", song.title)
                    },
                    if outside {
                        "Add to library to favorite"
                    } else if song.favorite {
                        "Remove favorite"
                    } else {
                        "Favorite"
                    },
                    cx,
                )
                .aria_toggled(song.favorite.into())
                .child(player::favorite_icon(song.favorite, cx).size_3p5())
                .when(outside, |button| {
                    button.tab_stop(false).cursor_default().opacity(0.35)
                })
                .when(!outside, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| {
                        this.send_library(LibraryCommand::Favorite(id));
                        cx.notify();
                    }))
                }),
            )
            .child(dots_button(
                ("track-menu", index),
                format!("Track actions for {}", song.title),
                menu,
                Anchor::TopRight,
                self,
                cx,
            ))
    }
}
