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

        let artwork_key = actions::artwork_key(&self.page);

        let first_song_cover = self.row_summary.cover.clone();

        let cover = artwork_key
            .as_ref()
            .and_then(|key| self.snapshot.artwork.get(key).cloned())
            .or(first_song_cover);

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
                .line_clamp(2)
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
                div().flex().child(
                    Button::new("album-artist-link")
                        .ghost()
                        .px_0()
                        .small()
                        .accessibility_label(format!("Open artist {artist}"))
                        .child(
                            div()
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
        heading = heading
            .child(
                div()
                    .when(
                        matches!(
                            self.page,
                            Page::Album(..) | Page::Home | Page::SmartPlaylist(_)
                        ),
                        |d| d.font_family(cx.theme().mono_font_family.clone()),
                    )
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(description),
            )
            .when(self.has_page_actions(), |d| {
                d.child(div().mt_3().child(self.render_page_actions(window, cx)))
            });
        // Order and layout sit at the end of the heading, level with its last line.
        let options = self.render_view_options(cx);

        let hero = if detail {
            let mut hero_row = div().px_8().pt_4().pb_5().flex().items_end().gap_7();
            if !matches!(self.page, Page::SmartPlaylist(_)) || cover.is_some() {
                hero_row = hero_row.child(
                    div()
                        .w(px(if self.page_width(window) < 800. {
                            132.
                        } else {
                            172.
                        }))
                        .flex_shrink_0()
                        .child(collection_artwork(
                            cover,
                            172.,
                            matches!(self.page, Page::Artist(_)),
                            cx,
                        )),
                );
            }
            hero_row.child(heading).children(options)
        } else {
            div()
                .px_8()
                .pt_2()
                .pb_4()
                .flex()
                .items_end()
                .gap_6()
                .child(heading)
                .children(options)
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
                    "Your music, on this computer".to_owned()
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
                "Filter by title, artist, album, or query syntax like format:flac rate>=96000."
                    .into()
            }
            Page::Search => format!(
                "{} matching \"{}\"",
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
            Page::Genres => count_label(self.rows.len(), "genre"),
            Page::Playlists => format!(
                "{} curated locally",
                count_label(self.snapshot.playlists.len(), "playlist")
            ),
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
            Page::FolderBrowser => "Your music as it is stored on disk".into(),
            Page::Folder(path) => path.display().to_string(),
            Page::Folders => "Where your music is, and what to leave out".into(),
            Page::Settings => "Sound, playback, library, and appearance".into(),
            Page::Listening => "What you play, kept only on this computer".into(),
            Page::CheckUp => {
                "Tags and files worth a look. Checking never changes your music.".into()
            }
            Page::Issue(issue) => format!("{track_count} · {}", issue.advice()),
            Page::Lyrics => "Synchronized and static lyrics from local files".into(),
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
                    if !fmt.is_empty() {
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
