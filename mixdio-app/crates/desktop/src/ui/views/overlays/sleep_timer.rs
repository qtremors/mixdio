// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! When the music should stop by itself.

use super::*;

impl MusicApp {
    pub(super) fn sleep_timer_dialog(&self, cx: &mut Context<Self>) -> Dialog {
        let mut dialog = Dialog::new();
        dialog = dialog
            .child(dialog_title("Sleep timer"))
            .child(hint("Let your music wind down gently.", cx))
            .child(
                Switch::new("timer-finish-track")
                    .label("Finish the current track after the timer")
                    .checked(self.timer_finish_track)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.timer_finish_track = *checked;
                        cx.notify();
                    })),
            )
            .child(
                Switch::new("timer-fade")
                    .label("Fade out over the final 10 seconds")
                    .checked(self.timer_fade)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.timer_fade = *checked;
                        cx.notify();
                    })),
            );
        let mut durations = div().flex().flex_wrap().gap_2();
        for minutes in [5, 15, 30, 45, 60, 90] {
            durations = durations.child(
                Button::new(("timer-minutes", minutes as usize))
                    .small()
                    .rounded_full()
                    .px_3()
                    .label(format!("{minutes} min"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_timer(minutes, window, cx)
                    })),
            );
        }
        durations = durations.child(
            Button::new("timer-track")
                .small()
                .rounded_full()
                .px_3()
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
            dialog = dialog.action(
                Button::new("cancel-timer")
                    .rounded_full()
                    .label("Cancel timer")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.cancel_timer();
                        this.close_overlay(window, cx);
                        cx.notify();
                    })),
            );
        }
        dialog
    }
}
