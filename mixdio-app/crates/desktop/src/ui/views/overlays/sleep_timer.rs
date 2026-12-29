// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! When the music should stop by itself.

use super::*;

impl MusicApp {
    pub(super) fn sleep_timer_dialog(&self, cx: &mut Context<Self>) -> Dialog {
        let mut dialog = Dialog::new();
        dialog = dialog
            .child(dialog_title("Sleep timer"))
            .child(dialog_text("Pause playback after a set time.", cx))
            .child(dialog_option(
                "Finish the current track after the timer",
                Switch::new("timer-finish-track")
                    .checked(self.timer_finish_track)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.timer_finish_track = *checked;
                        cx.notify();
                    })),
            ))
            .child(dialog_option(
                "Fade out over the final 10 seconds",
                Switch::new("timer-fade")
                    .checked(self.timer_fade)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.timer_fade = *checked;
                        cx.notify();
                    })),
            ));
        let duration = |minutes: u64, cx: &mut Context<Self>| {
            Button::new(("timer-minutes", minutes as usize))
                .flex_1()
                .label(format!("{minutes} min"))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.start_timer(minutes, window, cx)),
                )
        };
        let mut durations = div().pt_1().flex().flex_col().gap_2();
        for row in [[5, 15, 30], [45, 60, 90]] {
            durations = durations.child(
                div()
                    .flex()
                    .gap_2()
                    .children(row.map(|minutes| duration(minutes, cx))),
            );
        }
        durations = durations.child(
            Button::new("timer-track")
                .label("End of this track")
                .disabled(!(self.is_playing || self.loading))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.stop_after_track();
                    this.close_overlay(window, cx);
                })),
        );
        dialog = dialog.child(durations);
        if self.sleep_timer.is_some() {
            dialog = dialog.child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .child(format!("Active: {}", self.timer_label)),
            );
            dialog = dialog.action(Button::new("cancel-timer").label("Cancel timer").on_click(
                cx.listener(|this, _, window, cx| {
                    this.cancel_timer();
                    this.close_overlay(window, cx);
                    cx.notify();
                }),
            ));
        }
        dialog
    }
}
