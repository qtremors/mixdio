// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The columns of a track.

use super::*;

impl MusicApp {
    /// Number of a track. Under the pointer it becomes a button that plays, or pauses the
    /// playing track.
    pub(super) fn play_cell(
        &self,
        song: &Song,
        index: usize,
        queue_index: Option<usize>,
        playing: bool,
        group: SharedString,
        cx: &mut Context<Self>,
    ) -> Div {
        use crate::ui::assets::Solid;
        let sounding = playing && self.is_playing;
        let label = if sounding { "Pause" } else { "Play" };
        let at_rest = if playing {
            Icon::new(IconName::Volume2)
                .size_4()
                .text_color(cx.theme().primary)
                .into_any_element()
        } else {
            let number = if matches!(self.page, Page::Album(..)) {
                song.track.unwrap_or(index as u32 + 1)
            } else if self.page == Page::Search {
                song_index(self.listed(), index).unwrap_or(index) as u32 + 1
            } else {
                index as u32 + 1
            };
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(number.to_string())
                .into_any_element()
        };
        apart(div().flex_shrink_0()).child(
            Button::new(("play-track", index))
                .ghost()
                .small()
                .rounded_full()
                .w(px(columns::NUMBER))
                .px_0()
                .accessibility_label(format!("{label} {}", song.title))
                .tooltip(label)
                .child(
                    div()
                        .relative()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .group_hover(group.clone(), |d| d.invisible())
                                .child(at_rest),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .invisible()
                                .group_hover(group, |d| d.visible())
                                .child(
                                    if sounding { Solid::Pause } else { Solid::Play }
                                        .icon()
                                        .size_3(),
                                ),
                        ),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    if playing {
                        this.toggle();
                        this.queue_changed();
                        cx.notify();
                    } else {
                        this.play_row(index, queue_index, window, cx);
                    }
                })),
        )
    }

    /// One optional column of a track row.
    pub(super) fn render_song_cell(
        &self,
        song: &Song,
        column: Column,
        width: f32,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let cell = div().w(px(width)).flex_shrink_0().text_xs();
        let link = match column {
            Column::Artist => Some(("artist", song.artist.clone(), {
                mixdio_core::browsing::artist_page(song)
            })),
            Column::Album => Some(("album", song.album.clone(), {
                Page::Album(song.album.clone(), song.album_artist.clone())
            })),
            Column::Genre => {
                let genre = song.split_genres().into_iter().next();
                Some((
                    "genre",
                    song.genre.clone(),
                    Page::Genre(genre.unwrap_or_else(|| "Unknown genre".into())),
                ))
            }
            _ => None,
        };
        if let Some((kind, text, page)) = link {
            let focus = self.collection_focus(
                &format!("track-{kind}-{}-{index}", self.page_revision),
                super::super::scrolling::FocusTarget::Table(index),
                window,
                cx,
            );
            let keyboard_page = page.clone();
            return cell
                .flex()
                .child(
                    div()
                        .id(SharedString::from(format!("track-{kind}-{index}")))
                        .track_focus(&focus)
                        .tab_index(0)
                        .key_context("CollectionCard")
                        .role(gpui_kit::accesskit::Role::Link)
                        .aria_label(format!("Open {text}"))
                        .focus(|d| d.text_color(cx.theme().primary))
                        .truncate()
                        .text_color(muted)
                        .hover(|d| d.text_color(cx.theme().foreground))
                        .cursor_pointer()
                        .child(text)
                        .on_action(
                            cx.listener(move |this, _: &ActivateCollection, window, cx| {
                                this.navigate(keyboard_page.clone(), window, cx)
                            }),
                        )
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            // Choosing entries also works on top of a link.
                            if !(event.modifiers().modified() || this.selection.choosing) {
                                this.navigate(page.clone(), window, cx);
                            } else {
                                this.click_entry(index, event, cx);
                            }
                        })),
                )
                .into_any_element();
        }
        if column == Column::Format {
            let palette = self.studio_palette();
            let hires = song.is_hires();
            return cell
                .flex()
                .justify_end()
                .child(
                    div()
                        .px_2()
                        .py(px(2.))
                        .rounded_full()
                        .bg(if hires { palette.gold_bg } else { palette.pill })
                        .font_family(cx.theme().mono_font_family.clone())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if hires { palette.gold } else { muted })
                        .truncate()
                        .child(song.format_badge()),
                )
                .into_any_element();
        }
        let age = |time| mixdio_core::listening::age_label(time, mixdio_core::model::now());
        let text = match column {
            Column::Year => song.year.map(|year| year.to_string()),
            Column::Plays => (song.play_count > 0).then(|| song.play_count.to_string()),
            Column::LastPlayed => song.last_played.map(age),
            Column::Added => Some(age(song.added_at)),
            Column::Size => Some(format!(
                "{:.1} MB",
                song.details.file_size as f64 / 1_048_576.
            )),
            _ => None,
        };
        cell.text_right()
            .truncate()
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(muted)
            .child(text.unwrap_or_default())
            .into_any_element()
    }
}
