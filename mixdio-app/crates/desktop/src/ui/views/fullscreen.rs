// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Fullscreen: artwork and controls in one half, lyrics or what plays next in the other. With
//! neither of them, the artwork takes the middle.

use super::{controls::round_button, *};

/// Room below the artwork for the title, seek bar, controls, and volume, and around the whole.
const CONTROLS_HEIGHT: f32 = 300.;

impl MusicApp {
    pub(in crate::ui) fn render_fullscreen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let light = self.preferences.light_theme;
        let tint = self.active_artwork_tint(cx);
        let beside = match self.preferences.beside_artwork {
            Beside::Lyrics if !self.has_lyrics() => Beside::Nothing,
            beside => beside,
        };
        let split = beside != Beside::Nothing;
        let lyrics = beside == Beside::Lyrics;
        let viewport = window.viewport_size();
        let half = f32::from(viewport.width) * if split { 0.5 } else { 1. };
        let cover_size = (f32::from(viewport.height) - CONTROLS_HEIGHT)
            .min(half - 128.)
            .clamp(200., 720.);

        let column_width = if split {
            cover_size.max(360.).min((half - 32.).max(220.))
        } else {
            cover_size.max(360.)
        };
        let cover_size = cover_size.min(column_width);

        let artwork = div()
            .w(px(half))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(self.render_fullscreen_player(cover_size, column_width, cx));
        let halves = div()
            .size_full()
            .flex()
            .child(artwork)
            .when(lyrics, |d| {
                d.child(
                    div()
                        .w(px(half))
                        .h_full()
                        .min_w_0()
                        // Lines never run below the buttons in the corner.
                        .pr(px(84.))
                        .when(self.lyric_tools, |d| d.pt(px(68.)))
                        .flex()
                        .child(self.render_lyric_lines(true, window, cx)),
                )
            })
            .when(beside == Beside::Queue, |d| {
                d.child(
                    div()
                        .w(px(half))
                        .h_full()
                        .min_w_0()
                        // Below the buttons in the corner.
                        .pt(px(64.))
                        .pr(px(32.))
                        .flex()
                        .flex_col()
                        .child(self.drawer_queue(cx)),
                )
            });

        let background = cx.theme().background;
        let glow = tint.map_or(background, |tint| {
            background.blend(tint.opacity(if light { 0.30 } else { 0.42 }))
        });
        let glow = self
            .glow
            .follow(glow, self.preferences.reduce_motion, window);
        let root = div()
            .size_full()
            .relative()
            .bg(linear_gradient(
                145.,
                linear_color_stop(glow, 0.0),
                linear_color_stop(background, 0.9),
            ))
            .child(halves)
            .child(
                div()
                    .absolute()
                    .top_4()
                    .right_5()
                    .h(px(crate::ui::button::CONTROL))
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(lyrics && self.lyric_tools, |d| {
                        d.child(self.render_lyric_tools(cx))
                    })
                    .when(lyrics, |d| d.child(self.lyric_tools_button(cx)))
                    .child(self.beside_button(RightDrawer::Lyrics, cx))
                    .child(self.beside_button(RightDrawer::Queue, cx))
                    .child(
                        round_button(
                            "exit-fullscreen",
                            Icon::new(IconName::Minimize),
                            "Exit fullscreen",
                        )
                        .tooltip("Exit fullscreen · Esc")
                        .on_click(cx.listener(|this, _, window, cx| this.fullscreen(window, cx))),
                    ),
            );
        motion::enter(root, "fullscreen-enter", self.preferences.reduce_motion)
    }

    /// Shows or hides the lyrics or what plays next beside the artwork.
    fn beside_button(&self, content: RightDrawer, cx: &mut Context<Self>) -> Button {
        let (id, icon, beside, name, keys) = match content {
            RightDrawer::Lyrics => (
                "fullscreen-lyrics",
                IconName::Mic,
                Beside::Lyrics,
                "lyrics",
                "Ctrl+L",
            ),
            RightDrawer::Queue => (
                "fullscreen-queue",
                IconName::ListMusic,
                Beside::Queue,
                "up next",
                "Ctrl+Q",
            ),
        };
        let missing = content == RightDrawer::Lyrics && !self.has_lyrics();
        let on = self.preferences.beside_artwork == beside && !missing;
        let label = format!("{} {name}", if on { "Hide" } else { "Show" });
        let primary = cx.theme().primary;
        round_button(
            id,
            Icon::new(icon).when(on, |icon| icon.text_color(primary)),
            label.clone(),
        )
        .selected(on)
        .toggled(on)
        .disabled(missing)
        .tooltip(if missing {
            "This track has no lyrics".into()
        } else {
            format!("{label} · {keys}")
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            this.toggle_beside(content, window, cx);
        }))
    }

    fn render_fullscreen_player(
        &mut self,
        cover_size: f32,
        column_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let light = self.preferences.light_theme;
        let current = self.queue.current().cloned();
        let artwork = self.playing_artwork("fullscreen-artwork", cover_size, cx);
        let title = current
            .as_ref()
            .map_or_else(|| "Nothing playing".into(), |song| song.title.clone());
        let artist = current.as_ref().map(|song| song.artist.clone());
        let album = current.as_ref().map(|song| song.album.clone());
        let pill = self.signal_pill(cx);
        let link = |id: &'static str,
                    kind: &'static str,
                    text: String,
                    page: Page,
                    cx: &mut Context<Self>| {
            let key_page = page.clone();
            let aria = format!("Open {kind}: {text}");
            div()
                .id(id)
                .focusable()
                .tab_index(0)
                .key_context("CollectionCard")
                .role(gpui_kit::accesskit::Role::Button)
                .aria_label(aria)
                .focus_visible(|d| d.text_color(cx.theme().foreground))
                .truncate()
                .cursor_pointer()
                .hover(|d| d.text_color(cx.theme().foreground))
                .child(text)
                .on_action(
                    cx.listener(move |this, _: &ActivateCollection, window, cx| {
                        this.navigate(key_page.clone(), window, cx);
                    }),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.navigate(page.clone(), window, cx);
                }))
        };
        let mut credits = div()
            .flex()
            .min_w_0()
            .gap_2()
            .text_base()
            .font_weight(FontWeight::MEDIUM)
            .text_color(cx.theme().muted_foreground);
        if let (Some(artist), Some(song)) = (artist, &current) {
            let page = mixdio_core::browsing::artist_page(song);
            credits = credits.child(link("fullscreen-artist", "artist", artist, page, cx));
            if let Some(album) = album.filter(|album| !album.is_empty()) {
                let page = Page::Album(album.clone(), song.album_artist.clone());
                credits =
                    credits
                        .child("·")
                        .child(link("fullscreen-album", "album", album, page, cx));
            }
        }
        div()
            .w(px(column_width))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .size(px(cover_size))
                    .rounded_2xl()
                    .bg(cx.theme().muted)
                    .shadow(theme::StudioPalette::artwork_shadow(light))
                    .child(artwork),
            )
            .child(
                div()
                    .w_full()
                    .mt_6()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_2xl()
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .child(title),
                            )
                            .child(credits),
                    )
                    .children(
                        current
                            .as_ref()
                            .map(|song| self.favorite_button("fullscreen-favorite", song, cx))
                            // The icon ends where the artwork does.
                            .map(|button| button.mr(px(-8.))),
                    ),
            )
            .child(div().w_full().mt_4().child(self.seek_controls(true, cx)))
            .child(div().mt_3().child(self.transport_controls(true, cx)))
            .child(
                div()
                    .w_full()
                    .mt_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().children(pill))
                    .child(self.volume_controls(120., cx)),
            )
            .into_any_element()
    }
}
