// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Playback controls, shared by the dock that floats over the page and by fullscreen.

use super::*;
use crate::ui::assets::Solid;

/// Solid and tinted for a favorite, an outline otherwise.
pub(in crate::ui) fn favorite_icon(favorite: bool, cx: &App) -> Icon {
    if favorite {
        Solid::Heart.icon().text_color(cx.theme().primary)
    } else {
        Icon::new(IconName::Heart)
    }
}

impl MusicApp {
    pub(in crate::ui) fn playback_disabled(&self) -> bool {
        self.queue.current().is_none() || self.metadata_busy()
    }

    /// Format and signal state of the playing track. Opens the signal path inspector.
    pub(in crate::ui) fn signal_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let palette = self.studio_palette();
        self.queue.current().map(|song| {
            let (badge_text, bit_perfect, hires) = if let Some(sp) = &self.signal_path {
                let mut label = sp.short_badge();
                if sp.bit_perfect {
                    label.push_str(" · Bit-Perfect");
                } else if sp.exclusive {
                    label.push_str(" · Direct");
                }
                (label, sp.bit_perfect, sp.is_hires())
            } else {
                (song.format_badge(), false, song.is_hires())
            };
            let (bg, fg, dot) = if bit_perfect {
                (palette.emerald_bg, palette.emerald, palette.emerald)
            } else if hires {
                (palette.gold_bg, palette.gold, palette.gold)
            } else {
                (
                    palette.pill,
                    cx.theme().muted_foreground,
                    cx.theme().muted_foreground,
                )
            };
            div()
                .id("dock-signal-pill")
                .cursor_pointer()
                .px_2()
                .py(px(2.))
                .rounded_full()
                .bg(bg)
                .flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .hover(|d| d.opacity(0.85))
                .child(div().size(px(6.)).rounded_full().bg(dot))
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .truncate()
                        .child(badge_text),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_overlay(Overlay::SignalPath, window, cx);
                    cx.notify();
                }))
                .into_any_element()
        })
    }

    pub(in crate::ui) fn favorite_button(
        &self,
        id: &'static str,
        song: &Song,
        cx: &mut Context<Self>,
    ) -> Button {
        let song_id = song.id;
        let favorite = song.favorite;
        let label = if favorite {
            "Remove favorite"
        } else {
            "Favorite"
        };
        Button::new(id)
            .ghost()
            .small()
            .rounded_full()
            .icon(favorite_icon(favorite, cx).size_4())
            .accessibility_label(label)
            .toggled(favorite)
            .tooltip(label)
            .disabled(song.is_outside())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send_library(LibraryCommand::Favorite(song_id));
                cx.notify();
            }))
    }

    /// Shuffle, previous, play, next, and repeat.
    pub(in crate::ui) fn transport_controls(&self, large: bool, cx: &mut Context<Self>) -> Div {
        let disabled = self.playback_disabled();
        let icon = px(if large { 20. } else { 16. });
        let size = if large {
            gpui_kit::component::Size::Large
        } else {
            gpui_kit::component::Size::Small
        };
        let play_pause_btn = Button::new("play-pause")
            .primary()
            .size(px(if large { 52. } else { 38. }))
            .p_0()
            .rounded_full()
            .icon(
                if self.is_playing {
                    Solid::Pause
                } else {
                    Solid::Play
                }
                .icon()
                .size(px(if large { 24. } else { 18. })),
            )
            .accessibility_label(if self.is_playing { "Pause" } else { "Play" })
            .disabled(
                self.loading
                    || self.metadata_busy()
                    || (disabled && self.snapshot.songs.is_empty()),
            )
            .tooltip(if self.loading {
                "Loading audio…"
            } else {
                "Play / pause · Space"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle();
                this.queue_changed();
                cx.notify();
            }));

        div()
            .flex()
            .items_center()
            .justify_center()
            .when(large, |d| d.gap_5())
            .when(!large, |d| d.gap_2())
            .child(
                Button::new("shuffle")
                    .ghost()
                    .with_size(size)
                    .rounded_full()
                    .icon(
                        Icon::new(IconName::Shuffle)
                            .size(icon)
                            .when(self.queue.shuffle, |icon| {
                                icon.text_color(cx.theme().primary)
                            }),
                    )
                    .accessibility_label(if self.queue.shuffle {
                        "Shuffle on"
                    } else {
                        "Shuffle off"
                    })
                    .selected(self.queue.shuffle)
                    .toggled(self.queue.shuffle)
                    .tooltip("Shuffle · Ctrl+S")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_shuffle(cx))),
            )
            .child(
                Button::new("previous")
                    .ghost()
                    .with_size(size)
                    .rounded_full()
                    .icon(Solid::Previous.icon().size(icon))
                    .accessibility_label("Previous track")
                    .disabled(disabled)
                    .tooltip("Previous / restart · Ctrl+Left")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.previous();
                        cx.notify();
                    })),
            )
            .child(play_pause_btn)
            .child(
                Button::new("next")
                    .ghost()
                    .with_size(size)
                    .rounded_full()
                    .icon(Solid::Next.icon().size(icon))
                    .accessibility_label("Next track")
                    .disabled(disabled)
                    .tooltip("Next · Ctrl+Right")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.next();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("repeat")
                    .ghost()
                    .with_size(size)
                    .rounded_full()
                    .icon(
                        Icon::new(if self.queue.repeat == RepeatMode::One {
                            IconName::Repeat1
                        } else {
                            IconName::Repeat
                        })
                        .size(icon)
                        .when(self.queue.repeat != RepeatMode::Off, |icon| {
                            icon.text_color(cx.theme().primary)
                        }),
                    )
                    .accessibility_label(format!("Repeat: {:?}", self.queue.repeat))
                    .selected(self.queue.repeat != RepeatMode::Off)
                    .toggled(self.queue.repeat != RepeatMode::Off)
                    .tooltip(match self.queue.repeat {
                        RepeatMode::Off => "Repeat: off · Ctrl+R",
                        RepeatMode::All => "Repeat: all · Ctrl+R",
                        RepeatMode::One => "Repeat: this track · Ctrl+R",
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.cycle_repeat(cx))),
            )
    }

    /// Elapsed time, seek bar, and length. In fullscreen the times line up with the artwork's edges.
    pub(in crate::ui) fn seek_controls(&self, large: bool, cx: &mut Context<Self>) -> Div {
        let disabled = self.playback_disabled();
        div()
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w(px(40.))
                    .when(!large, |d| d.text_right())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(duration_label(self.position)),
            )
            .child(
                div().flex_1().child(
                    Slider::new(&self.seek)
                        .horizontal()
                        .disabled(disabled || self.duration <= 0.),
                ),
            )
            .child(
                div()
                    .id("track-length")
                    .w(px(44.))
                    .when(large, |d| d.text_right())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .cursor_pointer()
                    .hover(|d| d.text_color(cx.theme().foreground))
                    .child(if self.preferences.show_remaining && self.duration > 0. {
                        format!(
                            "-{}",
                            duration_label((self.duration - self.position).max(0.))
                        )
                    } else {
                        duration_label(self.duration)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.preferences.show_remaining = !this.preferences.show_remaining;
                        this.save_preferences_soon();
                        cx.notify();
                    })),
            )
    }

    pub(in crate::ui) fn mute_button(&self, cx: &mut Context<Self>) -> Button {
        let volume = self.preferences.volume;
        let icon = match volume {
            _ if self.muted => IconName::VolumeX,
            v if v < 0.01 => IconName::VolumeX,
            v if v < 0.34 => IconName::Volume,
            v if v < 0.67 => IconName::Volume1,
            _ => IconName::Volume2,
        };
        let label = if self.muted { "Unmute" } else { "Mute" };
        Button::new("mute")
            .ghost()
            .small()
            .rounded_full()
            .icon(Icon::new(icon).size_4())
            .accessibility_label(label)
            .tooltip(format!(
                "Volume {:.0}% · {label} with Ctrl+M",
                volume * 100.
            ))
            .on_click(cx.listener(|this, _, _, cx| this.mute(cx)))
    }

    pub(in crate::ui) fn wheel_volume(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One notch of a wheel is 5%, and a touchpad moves in proportion.
        const NOTCH: f32 = 48.;
        let moved = f32::from(event.delta.pixel_delta(px(NOTCH / 3.)).y);
        if moved != 0. {
            let step = (moved / NOTCH * 0.05).clamp(-0.1, 0.1);
            self.set_volume(self.preferences.volume + step, window, cx);
        }
        cx.stop_propagation();
    }

    pub(in crate::ui) fn volume_controls(&self, width: f32, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                this.wheel_volume(event, window, cx)
            }))
            .child(self.mute_button(cx))
            .child(
                div()
                    .w(px(width))
                    .flex_shrink_0()
                    .child(Slider::new(&self.volume).horizontal()),
            )
    }
}
