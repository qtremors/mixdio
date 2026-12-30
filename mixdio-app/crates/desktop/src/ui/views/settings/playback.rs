// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Gapless playback, loudness, and the listening history.

use super::*;

/// Lengths to choose from, in seconds.
const CROSSFADES: [(&str, u8); 5] = [("Off", 0), ("3 s", 3), ("5 s", 5), ("8 s", 8), ("12 s", 12)];

impl MusicApp {
    pub(super) fn render_settings_playback(&self, cx: &mut Context<Self>) -> Columns {
        let palette = self.studio_palette();
        let measuring = self
            .file_work
            .as_ref()
            .filter(|work| work.task == Task::Loudness);
        let measured = match measuring {
            Some(work) => format!(
                "Measured {} of {} tracks",
                mixdio_core::model::grouped(work.done),
                mixdio_core::model::grouped(work.total)
            ),
            None => {
                "Listens through every album (EBU R128) and stores ReplayGain tags in the files"
                    .into()
            }
        };

        let playback_card = card(
            "Playback",
            "How tracks follow each other, and what happens when they end.",
            palette,
            cx,
        )
        .child(setting(
            "Gapless playback",
            "Let the next track begin exactly where this one ends",
            switch(
                "gapless-playback",
                "Gapless playback",
                self.preferences.gapless,
                |this, on, _| {
                    this.preferences.gapless = on;
                    this.persist_modes();
                    this.sync_preload();
                },
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Crossfade",
            "Fade each track into the next. Tracks that follow each other on an album stay as they are",
            segments(
                "crossfade",
                &CROSSFADES.map(|(label, _)| label),
                CROSSFADES
                    .iter()
                    .position(|(_, seconds)| *seconds == self.preferences.crossfade),
                |this, index, _, _| {
                    this.preferences.crossfade = CROSSFADES[index].1;
                    this.persist_modes();
                    this.sync_preload();
                },
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Autoplay similar music",
            "When the queue ends, continue with related tracks from your library",
            switch(
                "autoplay",
                "Autoplay similar music",
                self.preferences.autoplay,
                |this, on, _| {
                    this.set_autoplay(on);
                },
                cx,
            ),
            cx,
        ))
        .when(cfg!(windows), |card| {
            card.child(divider(palette)).child(setting(
                "Keep playing when closed",
                "Closing the window leaves Mixdio in the notification area. Quit it from the icon's menu",
                preference(
                    "close-to-tray",
                    "Keep playing when closed",
                    self.preferences.close_to_tray,
                    |preferences| &mut preferences.close_to_tray,
                    cx,
                ),
                cx,
            ))
        });

        let loudness_card = card(
            "Loudness",
            "Quiet and loud recordings, one after the other.",
            palette,
            cx,
        )
        .child(setting(
            "Even out loudness",
            "Play all tracks about equally loud, using the loudness stored in their tags",
            switch(
                "replaygain-toggle",
                "Even out loudness",
                self.preferences.replay_gain,
                |this, on, _| {
                    this.preferences.replay_gain = on;
                    this.persist_modes();
                    this.sync_loudness();
                },
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(
            setting(
                "Keep albums as they are mixed",
                "Quiet tracks of an album stay quieter than loud ones",
                switch(
                    "album-replaygain",
                    "Keep albums as they are mixed",
                    self.preferences.album_replay_gain,
                    |this, on, _| {
                        this.preferences.album_replay_gain = on;
                        this.persist_modes();
                        this.sync_loudness();
                    },
                    cx,
                )
                .disabled(!self.preferences.replay_gain),
                cx,
            )
            .opacity(if self.preferences.replay_gain {
                1.
            } else {
                0.6
            }),
        )
        .child(divider(palette))
        .child(setting(
            "Measure loudness",
            &measured,
            Button::new("scan-all-replaygain")
                .label(if measuring.is_some() {
                    "Measuring…"
                } else {
                    "Measure library"
                })
                .disabled(
                    self.scanning || self.file_work.is_some() || self.snapshot.songs.is_empty(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.scanning || this.file_work.is_some() || this.snapshot.songs.is_empty() {
                        return;
                    }
                    this.library.cancel.store(false, Ordering::Relaxed);
                    this.file_work = Some(FileProgress {
                        task: Task::Loudness,
                        done: 0,
                        total: this.snapshot.songs.len(),
                        current: String::new(),
                    });
                    this.status = "Measuring loudness…".into();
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
            switch(
                "remember-listening",
                "Remember what I play",
                self.preferences.remember_listening,
                |this, on, _| {
                    this.preferences.remember_listening = on;
                    this.save_preferences();
                },
                cx,
            ),
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Clear listening history",
            "Forget all plays, play counts, and recently played tracks",
            Button::new("clear-listening")
                .danger()
                .label("Clear history")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_overlay(Overlay::ClearListening, window, cx);
                })),
            cx,
        ));

        let shortcuts = card(
            "Keyboard shortcuts",
            "Press F1 or ? anywhere to see these.",
            palette,
            cx,
        )
        // Every line brings some room of its own.
        .child(shortcut_list(palette, cx).my_neg_1());

        Columns::new(
            vec![playback_card, loudness_card],
            vec![history_card, shortcuts],
        )
    }
}
