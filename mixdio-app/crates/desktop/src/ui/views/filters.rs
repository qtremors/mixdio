// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Non-destructive library visibility and folder exclusions.

use super::{controls::hint, *};

impl MusicApp {
    pub(in crate::ui) fn render_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.studio_palette();
        let mut filters = div()
            .p_6()
            .rounded_2xl()
            .bg(palette.card)
            .border_1()
            .border_color(palette.hairline)
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .child("Library filters"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Hide short tracks and folders without losing favorites, playlists, or play counts. With 0 seconds, tracks of every length are shown."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(hint("Hide tracks shorter than", cx).text_sm())
                    .child(
                        div()
                            .w(px(96.))
                            .child(inputs::field(&self.folders.minimum)),
                    )
                    .child(hint("seconds", cx).text_sm())
                    .child(
                        Button::new("apply-minimum-duration")
                            .small()
                            .rounded_full()
                            .label("Apply")
                            .accessibility_label("Hide short tracks")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_minimum_duration(cx);
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("exclude-folder")
                            .small()
                            .rounded_full()
                            .label("Leave out a folder…")
                            .disabled(self.picking_file || self.scanning)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_file(crate::ui::file_tasks::FileTask::ExcludeFolder);
                                cx.notify();
                            })),
                    ),
            );
        for (index, path) in self.preferences.excluded_folders.iter().enumerate() {
            let path = path.clone();
            filters = filters.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_xl()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(palette.hairline)
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .child(path.display().to_string()),
                    )
                    .child(
                        Button::new(("include-folder", index))
                            .ghost()
                            .small()
                            .rounded_full()
                            .label("Include again")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.include_folder(&path, cx);
                            })),
                    ),
            );
        }
        filters.into_any_element()
    }
}
