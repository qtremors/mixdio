// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Page-specific empty states and virtualized collection galleries and tables.

use super::{scroll_area::list_scrollbar, *};
use crate::ui::panels::Spot;

/// Height of what a page without content says, with its padding.
const EMPTY: f32 = 210.;

/// Puts what a page without content says in the middle of the window. It is placed from the bottom,
/// where every page ends, so that it stays there from page to page however high their headings are.
#[derive(IntoElement)]
struct Empty(Div);

impl RenderOnce for Empty {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let height = f32::from(window.viewport_size().height);
        let above = ((height - columns::DOCK_SPACE - EMPTY) / 2.)
            .max(0.)
            .floor();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .justify_end()
            // A high heading takes its room from this.
            .child(div().h(px(height - above)).min_h_0().child(self.0))
    }
}

impl MusicApp {
    /// Whether the page only says that there is no music.
    fn shows_empty_library(&self) -> bool {
        self.initialized
            && self.snapshot.songs.is_empty()
            && !matches!(
                self.page,
                Page::LyricsEditor(_)
                    | Page::Metadata(_)
                    | Page::BatchMetadata(_)
                    | Page::Settings
                    | Page::Lyrics
                    | Page::Folders
                    | Page::Listening
                    | Page::Playlists
                    | Page::Playlist(_)
                    | Page::SmartPlaylist(_)
            )
    }

    fn filters_hide_all(&self) -> bool {
        !self.snapshot.roots.is_empty()
            && (self.preferences.minimum_duration > 0
                || !self.preferences.excluded_folders.is_empty())
    }

    /// Whether the page itself has a button to add a folder, so the bar above does not need one.
    pub(super) fn page_adds_folders(&self) -> bool {
        self.page == Page::Folders || (self.shows_empty_library() && !self.filters_hide_all())
    }

    pub(in crate::ui) fn render_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if matches!(self.page, Page::LyricsEditor(_)) {
            return self.render_lyric_editor(window, cx);
        }
        if matches!(self.page, Page::Metadata(_)) {
            return self.render_metadata(cx);
        }
        if matches!(self.page, Page::BatchMetadata(_)) {
            return self.render_batch_editor(cx);
        }
        if self.page == Page::Settings {
            return self.render_settings(window, cx);
        }
        if self.page == Page::Lyrics {
            return self.render_lyrics(window, cx);
        }
        if self.page == Page::Folders {
            return self.render_folders(window, cx);
        }
        // Nothing is known yet, so do not call the library empty.
        if !self.initialized {
            return match &self.library_failed {
                Some(failure) => self.render_unavailable(failure, cx),
                None => div().flex_1().into_any_element(),
            };
        }
        if self.page == Page::Listening {
            return self.render_listening(window, cx);
        }
        if self.shows_empty_library() {
            if self.filters_hide_all() {
                return self.render_empty(
                    "No tracks match your filters",
                    "Change the duration or the folders left out in Music folders.",
                    IconName::Folder,
                    Some(
                        Button::new("change-filters")
                            .label("Open Music folders")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.navigate(Page::Folders, window, cx);
                            }))
                            .into_any_element(),
                    ),
                    cx,
                );
            }
            return self.render_empty(
                "No music yet",
                "Add your music folder to scan it. MP3, FLAC, M4A, Opus, WAV, DSD, and most other formats are supported.",
                IconName::Music,
                Some(self.add_folder_button(cx).into_any_element()),
                cx,
            );
        }
        if self.page == Page::Home {
            return self.render_home(window, cx);
        }
        if self.page == Page::CheckUp {
            return self.render_checkup(window, cx);
        }
        if self.page == Page::Search && self.query.trim().is_empty() {
            return self.render_search_start(window, cx);
        }
        if self.listed().is_empty() && !self.filter.trim().is_empty() {
            return self.render_no_matches(cx);
        }
        if self.listed().is_empty() {
            let (title, description, icon) = match self.page {
                Page::Favorites => (
                    "No favorites yet",
                    "Click the heart on a song to add it.",
                    IconName::Heart,
                ),
                Page::Queue => (
                    "The queue is empty",
                    "Play an album, or add tracks from their menu.",
                    IconName::ListMusic,
                ),
                Page::Playlists => (
                    "No playlists yet",
                    "Create one with Ctrl+N, or import an M3U file.",
                    IconName::ListMusic,
                ),
                Page::Playlist(_) => (
                    "This playlist is empty",
                    "Drag songs onto it in the sidebar, or add them from their menu.",
                    IconName::ListMusic,
                ),
                Page::SmartPlaylist(ref id) if id.starts_with("builtin:") => (
                    "Nothing here right now",
                    match id.as_str() {
                        "builtin:daily" => {
                            "This mix picks from tracks between 1 and 15 minutes long."
                        }
                        "builtin:forgotten" => {
                            "Favorites and often played tracks return here after two months."
                        }
                        "builtin:hires" => "None of your music is above CD quality.",
                        "builtin:lossless" => "All of your music is in formats such as MP3 or AAC.",
                        "builtin:unplayed" => "You have played every track at least once.",
                        _ => "Every track has been measured.",
                    },
                    IconName::AudioLines,
                ),
                Page::SmartPlaylist(_) => (
                    "No tracks match this smart mix",
                    "Edit the mix to change its rules.",
                    IconName::AudioLines,
                ),
                Page::Issue(_) => (
                    "Nothing left to fix",
                    "No track has this problem any more.",
                    IconName::Check,
                ),
                Page::RecentlyPlayed => (
                    "Nothing played yet",
                    "Tracks appear here after half of them was played.",
                    IconName::Clock,
                ),
                Page::MostPlayed => (
                    "Nothing played yet",
                    "Tracks are listed here by play count.",
                    IconName::TrendingUp,
                ),
                Page::Search => (
                    "No results",
                    "Check the spelling, or search by a rule such as genre:jazz.",
                    IconName::Search,
                ),
                _ => (
                    "Nothing here yet",
                    "This page fills up as you add music.",
                    IconName::Music,
                ),
            };
            let action = match self.page {
                Page::Playlist(_) | Page::Favorites => Some(("Browse songs", Page::Library)),
                Page::Queue => Some(("Browse albums", Page::Albums)),
                _ => None,
            }
            .map(|(label, page)| {
                Button::new("fill-page")
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate(page.clone(), window, cx);
                    }))
                    .into_any_element()
            });
            return self.render_empty(title, description, icon, action, cx);
        }
        if self.view().layout.is_grid() {
            self.render_grid(window, cx)
        } else {
            self.render_table(window, cx)
        }
    }

    fn render_no_matches(&self, cx: &mut Context<Self>) -> AnyElement {
        let clear = Button::new("clear-filter")
            .label("Clear filter")
            .on_click(cx.listener(|this, _, window, cx| this.close_filter(window, cx)));
        self.render_empty(
            &format!("Nothing here matches “{}”", self.filter.trim()),
            "The filter only looks at what is on this page.",
            IconName::ListFilter,
            Some(clear.into_any_element()),
            cx,
        )
    }

    fn render_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let grid = self.grid(window, self.view().layout);
        self.gallery_columns = grid.columns;
        let count = self.listed().len();
        let rows = count.div_ceil(grid.columns);
        let height = grid.cell + columns::CARD_TEXT;
        let view = cx.entity().downgrade();
        let gallery = uniform_list("gallery", rows + 1, move |range, window, cx| {
            view.update(cx, |this, cx| {
                this.keep_cells(range.start * grid.columns..range.end * grid.columns, cx);
                range
                    .map(|row| {
                        let strip = div().w_full().h(px(height));
                        if row == rows {
                            return strip.child(this.render_list_end(cx)).into_any_element();
                        }
                        let first = row * grid.columns;
                        strip
                            .px_6()
                            .flex()
                            .children(
                                (first..(first + grid.columns).min(count))
                                    .map(|index| {
                                        let spot = Spot::Entry(index);
                                        let width = Some(grid.card());
                                        div()
                                            .w(px(grid.step(index - first)))
                                            .flex_shrink_0()
                                            .child(this.cell(spot, width, height, window, cx))
                                    })
                                    .collect::<Vec<_>>(),
                            )
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
        })
        .track_scroll(&self.gallery_scroll)
        .pt_2()
        .size_full();
        div()
            .relative()
            // The shadows of the first covers would be cut off without this room above them.
            .mt(px(-8.))
            .flex_1()
            .min_h_0()
            .child(gallery)
            .child(list_scrollbar(&self.gallery_scroll))
            .into_any_element()
    }

    fn render_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let height = self.row_height();
        let count = self.listed().len();
        // The dock covers the last rows' worth of space, so the list runs on below them.
        let ending = (columns::DOCK_SPACE / height).ceil() as usize + 1;
        let view = cx.entity().downgrade();
        let list = uniform_list("music-list", count + ending, move |range, window, cx| {
            view.update(cx, |this, cx| {
                this.keep_cells(range.clone(), cx);
                range
                    .map(|index| {
                        if index < count {
                            this.cell(Spot::Entry(index), None, height, window, cx)
                        } else {
                            div()
                                .w_full()
                                .h(px(height))
                                .when(index == count, |d| d.child(this.render_list_end(cx)))
                                .into_any_element()
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
        })
        .track_scroll(&self.table_scroll)
        .size_full();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px_8()
            .when(self.page != Page::Search, |d| {
                d.child(self.render_headings(window, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .child(list_scrollbar(&self.table_scroll).right(rems(-2.))),
            )
            .into_any_element()
    }

    /// Closes a list with its totals, in the space kept free for the dock.
    fn render_list_end(&self, cx: &mut Context<Self>) -> AnyElement {
        let songs = self.row_summary.count;
        let text = if self.showing_artist_albums() || songs == 0 {
            let noun = match self.view_kind() {
                Some(ViewKind::Albums | ViewKind::ArtistAlbums) => "album",
                Some(ViewKind::Artists) => "artist",
                Some(ViewKind::Genres) => "genre",
                Some(ViewKind::Playlists) => "playlist",
                Some(ViewKind::Folders | ViewKind::Folder) => "folder",
                _ => "item",
            };
            count_label(self.listed().len(), noun)
        } else {
            format!(
                "{} · {}",
                count_label(songs, "track"),
                total_label(self.row_summary.duration)
            )
        };
        div()
            .w_full()
            .pt_3()
            .text_center()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    fn render_headings(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.studio_palette();
        let collections = self
            .view_kind()
            .is_some_and(|kind| kind.lists_collections());
        let mut headings = div()
            .h(px(32.))
            .flex_shrink_0()
            .px_3()
            .mb_1()
            .flex()
            .items_center()
            .gap_3()
            .border_b_1()
            .border_color(palette.hairline)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground);
        let space = |width: f32| div().w(px(width)).flex_shrink_0();
        let mut heading = |label, key, right, width: f32| {
            self.column_heading(label, key, right, cx)
                .w(px(width))
                .flex_shrink_0()
        };
        headings = headings.when(self.selection.choosing, |d| d.child(space(16.)));
        if collections {
            let table = self.collection_columns(window);
            headings = headings.child(space(columns::ARTWORK)).child(
                heading("Name", Some(SortKey::Title), false, 0.)
                    .w_auto()
                    .flex_1()
                    .flex_shrink(1.),
            );
            for (label, key, right, width) in [
                ("Artist", SortKey::Artist, false, table.artist),
                ("Year", SortKey::Year, true, table.year),
                ("Albums", SortKey::Albums, true, table.albums),
                ("Tracks", SortKey::Tracks, true, table.tracks),
                ("Time", SortKey::Duration, true, table.time),
                ("Plays", SortKey::Plays, true, table.plays),
            ] {
                if width > 0. {
                    headings = headings.child(heading(label, Some(key), right, width));
                }
            }
            // Play button and arrow.
            return headings.child(space(2. * button::ENTRY)).into_any_element();
        }
        let table = self.table_columns(window);
        // A folder with nothing but folders has none of what the other columns tell.
        let tracks = self.row_summary.count > 0;
        headings = headings
            .child(
                space(columns::NUMBER)
                    .text_center()
                    .when(tracks, |d| d.child("#")),
            )
            .when(self.row_artwork(), |d| d.child(space(columns::ARTWORK)))
            .child(
                heading("Title", Some(SortKey::Title), false, 0.)
                    .w_auto()
                    .flex_1()
                    .flex_shrink(1.),
            );
        if !tracks {
            return headings.into_any_element();
        }
        for (column, width) in table.columns {
            headings = headings.child(heading(
                column.label(),
                Some(column.sort_key()),
                columns::aligns_right(column),
                width,
            ));
        }
        headings
            .child(heading(
                "Time",
                Some(SortKey::Duration),
                true,
                columns::TIME,
            ))
            .child(space(table.actions))
            .into_any_element()
    }

    pub(in crate::ui) fn render_empty(
        &self,
        title: &str,
        description: &str,
        icon: IconName,
        action: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let content = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .p_6()
            .child(
                div()
                    .size(px(80.))
                    .rounded_2xl()
                    .bg(palette.card)
                    .border_1()
                    .border_color(palette.hairline)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size_10().text_color(cx.theme().primary)),
            )
            .child(
                div()
                    .max_w(px(560.))
                    .text_xl()
                    .text_center()
                    .line_clamp(3)
                    .text_ellipsis()
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(title.to_owned()),
            )
            .child(
                div()
                    .max_w(px(440.))
                    .text_sm()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(description.to_owned()),
            )
            .children(action);
        Empty(content).into_any_element()
    }

    fn add_folder_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("empty-add-folder")
            .primary()
            .label("Add music folder")
            .icon(Icon::new(IconName::Plus))
            .disabled(self.picking_file || self.scanning)
            .on_click(cx.listener(|this, _, _, cx| {
                this.pick_folder();
                cx.notify();
            }))
    }
}
