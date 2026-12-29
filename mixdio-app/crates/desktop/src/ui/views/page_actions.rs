// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The buttons below the title of a page.

use super::{controls::segments, *};
use mixdio_core::checkup::{Issue, redundant_copies};

impl MusicApp {
    pub(in crate::ui) fn play_songs(
        &mut self,
        songs: Vec<Arc<Song>>,
        shuffle: bool,
        cx: &mut Context<Self>,
    ) {
        if songs.is_empty() {
            return;
        }
        self.queue.set_shuffle(false);
        self.queue.replace(songs, 0);
        self.queue.set_shuffle(shuffle);
        self.persist_modes();
        self.load_current();
        self.queue_changed();
        cx.notify();
    }

    pub(super) fn render_page_actions(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let count = self.row_summary.count;
        let mut actions = div()
            .min_h(px(24.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2();
        if !self.rows.is_empty() {
            actions = actions
                .child(
                    Button::new("play-all")
                        .primary()
                        .rounded_full()
                        .small()
                        .px_4()
                        .label("Play")
                        .icon(crate::ui::assets::Solid::Play.icon().size_3())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.play_songs(this.page_songs(), false, cx)
                        })),
                )
                .child(
                    Button::new("shuffle-all")
                        .small()
                        .rounded_full()
                        .icon(Icon::new(IconName::Shuffle).size_3())
                        .map(|button| {
                            // Beside the artwork of a narrow page there is only room for the icon.
                            if self.has_cover_heading() && self.page_width(window) < 800. {
                                button.accessibility_label("Shuffle").tooltip("Shuffle")
                            } else {
                                button.px_4().label("Shuffle")
                            }
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.play_songs(this.page_songs(), true, cx)
                        })),
                );
        }

        if self.page == Page::Search && count > 0 {
            actions = actions.child(
                Button::new("save-search")
                    .ghost()
                    .small()
                    .rounded_full()
                    .label("Save as smart mix")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let query = this.query.trim().to_owned();
                        this.edit_smart_mix(None, query, window, cx);
                    })),
            );
        }

        if self.page == Page::Issue(Issue::Duplicates) && count > 0 {
            actions = actions.child(
                Button::new("select-copies")
                    .small()
                    .rounded_full()
                    .label("Select extra copies")
                    .tooltip("Select every copy but the best one of each track")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let copies = redundant_copies(&this.snapshot.songs);
                        this.choose(|selection, rows| selection.only_songs(rows, &copies));
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })),
            );
        }

        if self.page == Page::Playlists {
            actions = actions
                .child(
                    Button::new("page-new-playlist")
                        .small()
                        .rounded_full()
                        .label("New playlist")
                        .icon(Icon::new(IconName::Plus).size_3())
                        .on_click(cx.listener(|this, _, window, cx| this.new_playlist(window, cx))),
                )
                .child(
                    Button::new("import-playlist")
                        .small()
                        .rounded_full()
                        .label("Import M3U")
                        .disabled(self.picking_file)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_file(file_tasks::FileTask::ImportPlaylist);
                            cx.notify();
                        })),
                );
        }

        if self.page == Page::Lyrics && self.queue.current().is_some() {
            actions = actions
                .child(self.lyric_tools_button(cx))
                .when(self.lyric_tools, |row| {
                    row.child(self.render_lyric_tools(cx))
                });
        }

        if self.page == Page::Queue {
            actions = actions.child(self.queue_menu("page-queue-menu", cx));
        }

        if matches!(self.page, Page::Artist(_)) {
            actions = actions.child(segments(
                "artist-tab",
                &["Albums", "Songs"],
                Some(usize::from(!self.show_artist_albums)),
                |this, index, _, _| {
                    this.show_artist_albums = index == 0;
                    this.selection.clear();
                    this.page_revision += 1;
                },
                palette,
                cx,
            ));
        }

        if self.page == Page::Folders && !self.snapshot.roots.is_empty() {
            actions = actions.child(
                Button::new("browse-folders")
                    .small()
                    .rounded_full()
                    .label("Browse folders")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.navigate(Page::FolderBrowser, window, cx)
                    })),
            );
        }

        if self.view_kind().is_some() && !self.listed().is_empty() {
            let choosing = self.selection.choosing;
            actions = actions.child(
                Button::new("select-entries")
                    .small()
                    .rounded_full()
                    .label(if choosing { "Done" } else { "Select" })
                    .selected(choosing)
                    .when(choosing, |b| b.primary())
                    .when(!choosing, |b| b.ghost())
                    .tooltip("Ctrl or Shift and a click also select")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selection.clear();
                        this.selection.choosing = !choosing;
                        cx.notify();
                    })),
            );
        }

        // Everything else about what this page shows.
        if (count > 0 && !matches!(self.page, Page::Queue | Page::Search))
            || matches!(self.page, Page::Playlist(_) | Page::SmartPlaylist(_))
        {
            actions = actions.child(controls::dots_button(
                "page-menu",
                "More actions",
                MenuOf::collection(&self.page, false),
                Anchor::TopLeft,
                self,
                cx,
            ));
        }
        actions
    }

    pub(super) fn has_page_actions(&self) -> bool {
        !self.rows.is_empty()
            // The field being typed in stays where it is when nothing matches.
            || self.filter_open
            || matches!(
                self.page,
                Page::Playlists
                    | Page::Playlist(_)
                    | Page::SmartPlaylist(_)
                    | Page::Artist(_)
                    | Page::Queue
                    | Page::Folder(_)
                    | Page::Lyrics
            )
            || (self.page == Page::Folders && !self.snapshot.roots.is_empty())
    }
}
