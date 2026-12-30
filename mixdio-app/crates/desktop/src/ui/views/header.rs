// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What is above the content of a page: the bar, its title, and what can be done with it.

use super::*;

impl MusicApp {
    pub(in crate::ui) fn render_header(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let light = self.preferences.light_theme;

        let first_song_cover = self.row_summary.cover.clone();
        let cover = match (&self.page, actions::artwork_key(&self.page)) {
            (Page::Playlist(_) | Page::SmartPlaylist(_), Some(key)) => {
                Some(self.snapshot.list_cover(&key))
            }
            (Page::Album(album, artist), _) => first_song_cover
                .or_else(|| Some(mixdio_core::drawing::Drawing::for_album(artist, album).path())),
            (_, Some(key)) => self
                .snapshot
                .artwork
                .get(&key)
                .cloned()
                .or(first_song_cover),
            _ => first_song_cover,
        };

        let detail = self.has_cover_heading();

        let ambient_tint = if detail {
            self.artwork_tint(cover.as_ref(), cx)
        } else if self.page == Page::Home {
            self.active_artwork_tint(cx)
        } else {
            None
        };

        let description = self.describe_page();

        let mut heading = div().flex_1().min_w_0().flex().flex_col().gap_1();
        if detail {
            let kind = match self.page {
                Page::Album(..) => "ALBUM",
                Page::Artist(_) => "ARTIST",
                Page::SmartPlaylist(_) => "SMART MIX",
                _ => "PLAYLIST",
            };
            heading = heading.child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(cx.theme().primary)
                    .child(kind),
            );
        }
        heading = heading.child(
            div()
                .when(detail, |d| d.text_3xl())
                .when(!detail, |d| d.text_2xl())
                .line_height(relative(1.3))
                .line_clamp(2)
                .text_ellipsis()
                .font_weight(FontWeight::EXTRA_BOLD)
                .child(self.title()),
        );
        if let Page::Album(_, artist) = &self.page {
            let artist = artist.clone();
            let page = mixdio_core::model::split_multi_value(&artist)
                .into_iter()
                .next()
                .map_or_else(|| Page::Artist(artist.clone()), Page::Artist);
            heading = heading.child(
                div().flex().min_w_0().child(
                    Button::new("album-artist-link")
                        .ghost()
                        .height(crate::ui::button::ENTRY)
                        .flex_shrink(1.)
                        .min_w_0()
                        .max_w_full()
                        // Its text starts below that of the title.
                        .ml(px(-13.))
                        .accessibility_label(format!("Open artist {artist}"))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().primary)
                                .child(artist.clone()),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.navigate(page.clone(), window, cx)
                        })),
                ),
            );
        }
        heading = heading.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(description),
        );
        // Order and layout sit at the end of the line, or below the buttons if there is no room.
        let options = self.render_view_options(cx);
        let actions = self.has_page_actions();
        let heading = heading.when(actions || options.is_some(), |d| {
            d.child(
                div()
                    .mt_3()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(if actions {
                        self.render_page_actions(window, cx)
                    } else {
                        div()
                    })
                    .children(options),
            )
        });

        let hero = if detail {
            let edge = if self.page_width(window) < 800. {
                132.
            } else {
                172.
            };
            div()
                .px_8()
                .pt_4()
                .pb_5()
                .flex()
                .items_end()
                .gap_7()
                .child(div().w(px(edge)).flex_shrink_0().child(collection_artwork(
                    cover,
                    172.,
                    matches!(self.page, Page::Artist(_)),
                    cx,
                )))
                .child(heading)
        } else {
            div().px_8().pt_2().pb_4().flex().child(heading)
        };

        let mut wrapper = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(self.render_toolbar(window, cx))
            .child(hero);

        if let Some(tint) = ambient_tint {
            let strength = if detail {
                if light { 0.18 } else { 0.30 }
            } else if light {
                0.10
            } else {
                0.15
            };
            wrapper = wrapper.bg(linear_gradient(
                180.,
                linear_color_stop(tint.opacity(strength), 0.0),
                linear_color_stop(cx.theme().background.opacity(0.0), 1.0),
            ));
        }

        wrapper.into_any_element()
    }

    /// Pages about one collection show its cover beside the title.
    pub(super) fn has_cover_heading(&self) -> bool {
        matches!(
            self.page,
            Page::Album(..) | Page::Artist(_) | Page::Playlist(_) | Page::SmartPlaylist(_)
        )
    }

    /// The line below the title.
    fn describe_page(&self) -> String {
        let summary = &self.row_summary;
        let track_count = count_label(summary.count, "track");
        let extent = if !self.initialized {
            String::new()
        } else if summary.count == 0 && self.filter.trim().is_empty() {
            "No tracks yet".to_owned()
        } else if summary.count == 0 {
            "No matching tracks".to_owned()
        } else {
            format!("{track_count} · {}", total_label(summary.duration))
        };
        match &self.page {
            Page::Home => {
                let overview = &self.snapshot.overview;
                if !self.initialized {
                    String::new()
                } else if self.snapshot.songs.is_empty() {
                    "No music added yet".to_owned()
                } else {
                    let mut parts = vec![
                        count_label(overview.albums, "album"),
                        count_label(self.snapshot.songs.len(), "track"),
                    ];
                    if overview.lossless > 0 {
                        parts.push(format!(
                            "{} lossless",
                            mixdio_core::model::grouped(overview.lossless)
                        ));
                    }
                    parts.join(" · ")
                }
            }
            Page::Search if self.query.trim().is_empty() => {
                "Songs, albums, artists, genres, and playlists".into()
            }
            Page::Search => format!(
                "{} matching “{}”",
                count_label(
                    self.rows
                        .iter()
                        .filter(|row| !matches!(row, Row::Heading(_)))
                        .count(),
                    "result"
                ),
                self.query.trim()
            ),
            Page::Albums => format!("{} in library", count_label(self.rows.len(), "album")),
            Page::Artists => format!("{} in library", count_label(self.rows.len(), "artist")),
            Page::Genres => format!("{} in library", count_label(self.rows.len(), "genre")),
            Page::Playlists if self.snapshot.playlists.is_empty() => "No playlists yet".into(),
            Page::Playlists => count_label(self.snapshot.playlists.len(), "playlist"),
            Page::Recent => format!("{track_count} · Recently imported"),
            Page::LyricsEditor(id) | Page::Metadata(id) => self
                .snapshot
                .songs
                .iter()
                .find(|song| song.id == *id)
                .map(|song| format!("{} — {}", song.title, song.artist))
                .unwrap_or_default(),
            Page::BatchMetadata(ids) => count_label(ids.len(), "track"),
            Page::RecentlyPlayed => format!("{track_count} · Listening history"),
            Page::MostPlayed => format!("{track_count} · Most played"),
            Page::FolderBrowser => "By folders on disk".into(),
            Page::Folder(path) => path.display().to_string(),
            Page::Folders => "Folders to scan, and folders to leave out".into(),
            Page::Settings => "Sound, playback, library, and appearance".into(),
            Page::Listening => "History and statistics, stored on this computer".into(),
            Page::CheckUp => "Problems in tags and files. Checking does not change them.".into(),
            Page::Issue(issue) => format!("{track_count} · {}", issue.advice()),
            Page::Lyrics => "From the file, or a lyric file beside it".into(),
            Page::SmartPlaylist(id) => {
                let about = match mixdio_core::smart::builtin_description(id) {
                    Some(description) => description.to_owned(),
                    None => self
                        .preferences
                        .smart_playlists
                        .iter()
                        .find(|mix| mix.id == *id)
                        .map(|mix| mix.query.clone())
                        .unwrap_or_default(),
                };
                format!("{extent} · {about}")
            }
            Page::Album(..) => {
                let mut metadata = Vec::new();
                if let Some((genre, year, fmt)) = &summary.first {
                    if !genre.is_empty() {
                        metadata.push(genre.clone());
                    }
                    if let Some(year) = year {
                        metadata.push(year.to_string());
                    }
                    if !fmt.is_empty() && summary.one_format {
                        metadata.push(fmt.clone());
                    }
                }
                metadata.push(extent);
                metadata.join(" · ")
            }
            Page::Artist(_) => format!(
                "{} · {track_count}",
                count_label(self.artist_collections.len(), "album")
            ),
            _ => extent,
        }
    }
}
