// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Gapless playback, loudness, and the listening history.

use super::*;

impl MusicApp {
    pub(super) fn render_settings_playback(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        let rg_status = if let Some((done, total, current)) = &self.rg_progress {
            format!("Scanning {done}/{total} · {current}")
        } else {
            "Computes ITU-R BS.1770 / EBU R128 loudness (-18 LUFS) & 4× true peak offline and writes standard ReplayGain 2.0 tags.".into()
        };

        let playback_card = card(
            "Playback & ReplayGain",
            "Control gapless preloading and offline loudness normalization.",
            palette,
            cx,
        )
        .child(setting(
            "Gapless playback",
            "Pre-decode the next local track in the queue for sample-accurate transitions",
            switch("gapless-playback", self.preferences.gapless, |this, on, _| { this.preferences.gapless = on;
                    this.persist_modes();
                    this.sync_preload(); }, cx),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Autoplay similar music",
            "When the queue ends, continue with related tracks from your library",
            switch("autoplay", self.preferences.autoplay, |this, on, _| { this.set_autoplay(on); }, cx),
            cx,
        ))
        .when(cfg!(windows), |card| {
            card.child(divider(palette))
                .child(setting(
                    "Keep playing when closed",
                    "Closing the window leaves Mixdio in the notification area. Quit it from the icon's menu",
                    preference("close-to-tray", self.preferences.close_to_tray, |preferences| &mut preferences.close_to_tray, cx),
                    cx,
                ))
        })
        .child(divider(palette))
        .child(setting(
            "Normalize with ReplayGain",
            "Apply embedded ReplayGain track/album loudness tags with peak limiting",
            switch("replaygain-toggle", self.preferences.replay_gain, |this, on, _| { this.preferences.replay_gain = on;
                    this.persist_modes();
                    this.sync_preload();
                    this.status = "ReplayGain applies on the next track start.".into(); }, cx),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Prefer album ReplayGain",
            "Preserve intended track-to-track dynamics across full albums",
            switch("album-replaygain", self.preferences.album_replay_gain, |this, on, _| { this.preferences.album_replay_gain = on;
                    this.persist_modes();
                    this.sync_preload(); }, cx),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Offline EBU R128 ReplayGain scanner",
            &rg_status,
            Button::new("scan-all-replaygain")
                .small()
                .primary()
                .rounded_full()
                .px_4()
                .label(if self.rg_progress.is_some() {
                    "Scanning…"
                } else {
                    "Scan library albums"
                })
                .disabled(
                    self.scanning || self.rg_progress.is_some() || self.snapshot.songs.is_empty(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.library.cancel.store(false, Ordering::Relaxed);
                    this.status = "Analyzing ReplayGain (EBU R128)…".into();
                    this.send_library(LibraryCommand::ScanReplayGain {
                        song_ids: Vec::new(),
                        album_mode: true,
                    });
                    cx.notify();
                })),
            cx,
        ));

        let history_card = card(
            "Listening history",
            "Used by the Listening page, Most played, and smart mixes. It is stored only on this computer.",
            palette,
            cx,
        )
        .child(setting(
            "Remember what I play",
            "A track counts after half of it, or four minutes",
            switch("remember-listening", self.preferences.remember_listening, |this, on, _| { this.preferences.remember_listening = on;
                    this.save_preferences(); }, cx),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Clear listening history",
            "Forget all plays, play counts, and recently played tracks",
            Button::new("clear-listening")
                .danger()
                .small()
                .rounded_full()
                .label("Clear history")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_overlay(Overlay::ClearListening, window, cx);
                })),
            cx,
        ));

        let shortcuts = card(
            "Keyboard Shortcuts",
            "Press F1 or ? anywhere to see these.",
            palette,
            cx,
        )
        .child(shortcut_list(palette, cx));

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(playback_card)
            .child(history_card)
            .child(shortcuts)
    }
}
