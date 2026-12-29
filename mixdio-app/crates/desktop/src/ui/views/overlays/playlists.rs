// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Naming playlists and adding tracks to them.

use super::*;

impl MusicApp {
    /// Create a playlist, rename one, or keep the queue as one.
    pub(super) fn playlist_name_dialog(&self, overlay: &Overlay, cx: &mut Context<Self>) -> Dialog {
        let (title, text, label) = match overlay {
            Overlay::RenamePlaylist(_) => (
                "Rename playlist",
                "Its tracks, order, and artwork stay as they are.",
                "Save changes",
            ),
            Overlay::SaveQueue => (
                "Save queue as playlist",
                "Keeps every track in the queue, in this order.",
                "Create playlist",
            ),
            _ => (
                "New playlist",
                "Fill it by dragging tracks onto it, or from any track's menu.",
                "Create playlist",
            ),
        };
        let nameless = self.playlist_name.read(cx).value().trim().is_empty();
        Dialog::new()
            .child(dialog_title(title))
            .child(dialog_text(text, cx))
            .child(inputs::field(&self.playlist_name).aria_label("Playlist name"))
            .action(
                confirm(
                    label,
                    false,
                    |this, window, cx| this.save_playlist(window, cx),
                    cx,
                )
                .disabled(nameless),
            )
    }

    pub(super) fn add_to_playlist_dialog(&self, songs: Vec<i64>, cx: &mut Context<Self>) -> Dialog {
        let palette = self.studio_palette();
        let mut dialog = Dialog::new();
        let typed = self.playlist_name.read(cx).value().trim().to_owned();
        let wanted = mixdio_core::text::fold(&typed);
        dialog = dialog
            .child(dialog_title("Add to playlist"))
            .child(
                div()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(match &songs[..] {
                        [id] => self
                            .snapshot
                            .songs
                            .iter()
                            .find(|song| song.id == *id)
                            .map(|song| song.title.clone())
                            .unwrap_or_default(),
                        _ => count_label(songs.len(), "track"),
                    }),
            )
            .child(inputs::field(&self.playlist_name).aria_label("Search or create playlist"));
        let mut list = Vec::new();
        let mut known = false;
        for playlist in &self.snapshot.playlists {
            let name = mixdio_core::text::fold(&playlist.name);
            known |= playlist.name.to_lowercase() == typed.to_lowercase();
            if !name.contains(&wanted) {
                continue;
            }
            let id = playlist.id;
            let present: std::collections::HashSet<_> =
                playlist.entries.iter().map(|entry| entry.song_id).collect();
            let complete = songs.iter().all(|song| present.contains(song));
            let songs = songs.clone();
            list.push(
                div()
                    .id(("pick-playlist", id as usize))
                    .tab_index(0)
                    .key_context("CollectionCard")
                    .role(gpui_kit::accesskit::Role::Button)
                    .aria_label(format!("Add to {}", playlist.name))
                    .flex_shrink_0()
                    .h(px(40.))
                    .px_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(palette.hairline)
                    .focus_visible(|d| d.border_color(cx.theme().primary))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        Icon::new(IconName::ListMusic)
                            .size_4()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(playlist.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(if complete {
                                "Already there".into()
                            } else {
                                count_label(playlist.entries.len(), "track")
                            }),
                    )
                    .on_action({
                        let songs = songs.clone();
                        cx.listener(move |this, _: &ActivateCollection, window, cx| {
                            this.add_to_playlist(id, songs.clone());
                            this.close_overlay(window, cx);
                        })
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_to_playlist(id, songs.clone());
                        this.close_overlay(window, cx);
                    }))
                    .map(|choice| motion::lights(choice, palette.lit())),
            );
        }
        if !list.is_empty() {
            dialog = dialog.child(div().flex().flex_col().gap_2().children(list));
        }
        if !typed.is_empty() && !known {
            dialog = dialog.action(
                Button::new("create-with-tracks")
                    .primary()
                    .label("Create and add")
                    .on_click(cx.listener(|this, _, window, cx| this.save_playlist(window, cx))),
            );
        }
        dialog
    }
}
