// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The player at the bottom of the window.

use super::{controls::round_button, *};
use crate::ui::button::TOOL;

fn tool(id: &'static str, icon: Icon, label: impl Into<SharedString>) -> Button {
    round_button(id, icon, label).height(TOOL)
}

impl MusicApp {
    pub(in crate::ui) fn render_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let light = self.preferences.light_theme;
        let active_tint = self.active_artwork_tint(cx);
        let (_, width) = self.dock_frame(window);
        // A narrow window keeps the controls people reach for and drops what has a home elsewhere.
        let narrow = width < 920.;
        let volume = if width < 1120. { 60. } else { 84. };
        // The buttons are in the middle of the dock as long as the tools leave them that much room.
        let inner = width - 2. * (16. + 1. + 12.);
        let tools = if narrow { 5. } else { 7. } * TOOL + volume + 17.;
        let center = (inner - 2. * (16. + tools))
            .min(0.36 * inner)
            .clamp(220., 560.);
        let left = self.dock_track(width, cx);
        let center = div()
            .w(px(center))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.))
            // The times below are smaller than the buttons above, so this looks centered.
            .pt(px(5.))
            .child(self.transport_controls(false, cx))
            .child(self.seek_controls(false, cx));

        let right = self.dock_tools(narrow, volume, cx);
        // Opaque, so the page never shows through where the artwork colours the dock.
        let surface = active_tint.map_or(palette.dock, |tint| {
            palette
                .dock
                .blend(tint.opacity(if light { 0.14 } else { 0.22 }))
        });
        let surface = self
            .dock_color
            .follow(surface, self.preferences.reduce_motion, window);
        div()
            .size_full()
            .px_4()
            .pt(px(columns::DOCK_GAP))
            .pb(px(columns::DOCK_MARGIN))
            .child(
                div()
                    .size_full()
                    // Rows underneath must not react to the pointer.
                    .occlude()
                    // As far from the side as the artwork is from the top.
                    .px_3()
                    .rounded_2xl()
                    .border_1()
                    .border_color(palette.outline)
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(surface, 0.0),
                        linear_color_stop(palette.dock, 0.55),
                    ))
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(left)
                    .child(center)
                    .child(right),
            )
            .into_any_element()
    }

    /// What is playing. Title and artist lead to where it comes from.
    fn dock_track(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let current = self.queue.current().cloned();
        let title = current
            .as_ref()
            .map_or_else(|| "Nothing playing".into(), |song| song.title.clone());
        let artist = current.as_ref().map_or_else(
            || "Select a track or press Space".into(),
            |song| song.artist.clone(),
        );
        let signal_pill = (width >= 1000.).then(|| self.signal_pill(cx)).flatten();
        let favorite = current
            .as_ref()
            .map(|song| self.favorite_button("player-favorite", song, cx));
        let menu = current.as_ref().map(|song| {
            let place = Place {
                queue_index: self.queue.current_index(),
                playlist: None,
            };
            MenuOf::track(song, place, false)
        });
        let playing = current.is_some();
        let artist_page = current
            .as_ref()
            .map(|song| mixdio_core::browsing::artist_page(song));

        let artwork = self.playing_artwork("dock-artwork", 52., cx);

        let left = div()
            .id("dock-track")
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .flex()
            .items_center()
            .gap_3()
            .child(
                Button::new("player-artwork")
                    .ghost()
                    .p_0()
                    .size(px(52.))
                    .accessibility_label("Open fullscreen")
                    .tooltip("Fullscreen · F11")
                    .child(div().rounded_2xl().bg(cx.theme().muted).child(artwork))
                    .on_click(cx.listener(|this, _, window, cx| this.fullscreen(window, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        // Both lines keep their height, whatever stands beside the text.
                        div()
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .gap_1()
                            .min_w_0()
                            .child(
                                div()
                                    .id("dock-title")
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(cx.theme().foreground)
                                    .when(playing, |d| {
                                        d.focusable()
                                            .tab_index(0)
                                            .key_context("CollectionCard")
                                            .role(gpui_kit::accesskit::Role::Button)
                                            .aria_label(format!("Show current track: {title}"))
                                            .focus_visible(|d| {
                                                d.text_color(cx.theme().primary).underline()
                                            })
                                            .cursor_pointer()
                                            .hover(|d| d.text_color(cx.theme().primary).underline())
                                            .on_action(cx.listener(
                                                |this, _: &ActivateCollection, window, cx| {
                                                    this.show_current(window, cx)
                                                },
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.show_current(window, cx)
                                            }))
                                    })
                                    .child(title),
                            )
                            .children(favorite.map(|button| button.flex_shrink_0())),
                    )
                    .child(
                        div()
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .id("dock-artist")
                                    .truncate()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .when_some(artist_page, |d, page| {
                                        let key_page = page.clone();
                                        d.focusable()
                                            .tab_index(0)
                                            .key_context("CollectionCard")
                                            .role(gpui_kit::accesskit::Role::Button)
                                            .aria_label(format!("Open artist: {artist}"))
                                            .focus_visible(|d| {
                                                d.text_color(cx.theme().foreground).underline()
                                            })
                                            .cursor_pointer()
                                            .hover(|d| {
                                                d.text_color(cx.theme().foreground).underline()
                                            })
                                            .on_action(cx.listener(
                                                move |this, _: &ActivateCollection, window, cx| {
                                                    this.navigate(key_page.clone(), window, cx)
                                                },
                                            ))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.navigate(page.clone(), window, cx)
                                            }))
                                    })
                                    .child(artist),
                            )
                            .children(signal_pill),
                    ),
            );

        match menu {
            Some(menu) => popup::with_menu(left, menu, false, cx).into_any_element(),
            None => left.into_any_element(),
        }
    }

    /// Panels, the timer, the volume, and other forms of the player.
    fn dock_tools(&self, narrow: bool, volume: f32, cx: &mut Context<Self>) -> Div {
        let primary = cx.theme().primary;
        // What is on or open has the colour of the accent.
        let marked =
            |icon: IconName, on: bool| Icon::new(icon).when(on, |icon| icon.text_color(primary));
        let dsp_active = !self.preferences.audio_effects.is_bit_perfect_bypass();
        let lyrics_active =
            self.right_drawer == Some(RightDrawer::Lyrics) || self.page == Page::Lyrics;
        let queue_active =
            self.right_drawer == Some(RightDrawer::Queue) || self.page == Page::Queue;
        let timer = if self.timer_label.is_empty() {
            "Sleep timer".to_owned()
        } else {
            format!("Sleep timer · {}", self.timer_label)
        };
        let effects = (!narrow).then(|| {
            tool(
                "dock-dsp",
                marked(IconName::AudioWaveform, dsp_active),
                "Equalizer",
            )
            .selected(self.page == Page::Settings && self.settings_tab == SettingsTab::DspEq)
            .on_click(cx.listener(|this, _, window, cx| {
                this.settings_tab = SettingsTab::DspEq;
                this.navigate(Page::Settings, window, cx);
            }))
        });
        let lyrics = tool(
            "show-lyrics",
            marked(IconName::Mic, lyrics_active),
            "Lyrics",
        )
        .tooltip("Lyrics · Ctrl+L")
        .selected(lyrics_active)
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_drawer(RightDrawer::Lyrics, cx);
        }));
        let queue = tool(
            "show-queue",
            marked(IconName::ListMusic, queue_active),
            "Up next",
        )
        .tooltip("Up next · Ctrl+Q")
        .selected(queue_active)
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_drawer(RightDrawer::Queue, cx);
        }));
        let sleep = tool(
            "sleep-timer",
            marked(IconName::Clock, self.sleep_timer.is_some()),
            timer,
        )
        .selected(self.sleep_timer.is_some())
        .on_click(cx.listener(|this, _, window, cx| {
            this.open_overlay(Overlay::SleepTimer, window, cx);
            cx.notify();
        }));
        let mini = tool(
            "mini-player",
            Icon::new(IconName::PictureInPicture2),
            "Mini player",
        )
        .tooltip("Mini player · Ctrl+Shift+M")
        .on_click(cx.listener(|this, _, window, cx| this.enter_mini_player(window, cx)));
        // The artwork opens it too.
        let fullscreen = (!narrow).then(|| {
            tool(
                "fullscreen-player",
                Icon::new(IconName::Maximize),
                "Fullscreen",
            )
            .tooltip("Fullscreen · F11")
            .on_click(cx.listener(|this, _, window, cx| this.fullscreen(window, cx)))
        });
        // Never smaller than what is in it, which would cover the time beside the seek bar.
        div()
            .flex_1()
            .flex_basis(px(0.))
            .flex()
            .items_center()
            .justify_end()
            .children(effects)
            .child(lyrics)
            .child(
                div()
                    .rounded_full()
                    .drag_over::<Drag>(move |d, _, _, _| d.bg(primary.opacity(0.4)))
                    .on_drop(cx.listener(|this, drag: &Drag, _, cx| {
                        this.drop_on_queue(drag, None);
                        cx.notify();
                    }))
                    .child(queue),
            )
            .child(sleep)
            .child(
                div()
                    .w(px(1.))
                    .h(px(18.))
                    .mx_1()
                    .bg(self.studio_palette().hairline),
            )
            .child(self.volume_controls(volume, cx))
            .child(mini.ml_1())
            .children(fullscreen)
    }
}
