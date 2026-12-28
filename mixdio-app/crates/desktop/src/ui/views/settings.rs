// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Settings, one tab for each subject.

mod appearance;
mod audio_output;
mod backup;
mod equalizer;
mod library;
mod playback;
mod shortcuts;
mod sound;

use super::{controls::*, *};
pub(super) use shortcuts::shortcut_list;

impl MusicApp {
    pub(in crate::ui) fn render_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.studio_palette();
        let tabs = SettingsTab::ALL;
        let strip = segments(
            "settings-tab",
            &tabs.map(SettingsTab::label),
            tabs.iter().position(|tab| *tab == self.settings_tab),
            move |this, index, _, _| {
                this.settings_tab = tabs[index];
                this.page_scroll.set_offset(point(px(0.), px(0.)));
                #[cfg(any(windows, target_os = "linux"))]
                if this.settings_tab == SettingsTab::AudioOutput {
                    this.refresh_output_devices();
                }
            },
            palette,
            cx,
        );
        let tabs = div()
            .flex_shrink_0()
            .px_8()
            .pb_4()
            .flex()
            .items_center()
            .child(strip);

        let body = match self.settings_tab {
            SettingsTab::AudioOutput => self.render_settings_audio_output(cx),
            SettingsTab::DspEq => self.render_settings_sound(cx),
            SettingsTab::Playback => self.render_settings_playback(cx),
            SettingsTab::Library => self.render_settings_library(cx),
            SettingsTab::Appearance => self.render_settings_appearance(cx),
            SettingsTab::Backup => self.render_settings_backup(cx),
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(tabs)
            .child(
                div()
                    .id("settings-content")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_8()
                    .pb(px(columns::DOCK_SPACE + 16.))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(860.))
                            .flex()
                            .flex_col()
                            .gap_5()
                            .child(motion::enter(
                                div().child(body),
                                ("settings-enter", self.settings_tab as usize),
                                self.preferences.reduce_motion,
                            ))
                            .child(
                                div()
                                    .pt_2()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "Mixdio Studio · v{} · 100% Local & Offline · Pure-Rust Audio Pipeline",
                                        env!("CARGO_PKG_VERSION")
                                    )),
                            ),
                    )
                    .track_scroll(&self.page_scroll)
                    .vertical_scrollbar(&self.page_scroll),
            )
            .into_any_element()
    }
}
