// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The bar above every page: sidebar, history, search, and music folders.

use super::{controls::round_button, *};

impl MusicApp {
    pub(super) fn render_toolbar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        div()
            .h(px(60.))
            .flex_shrink_0()
            .px_8()
            .flex()
            .items_center()
            .gap_3()
            .when(self.has_room_for_sidebar(window), |d| {
                let compact = self.preferences.compact_sidebar;
                let label = if compact {
                    "Show names in the sidebar"
                } else {
                    "Show only icons in the sidebar"
                };
                d.child(
                    round_button("toggle-sidebar", Icon::new(IconName::PanelLeft), label)
                        .tooltip(format!("{label} · Ctrl+B"))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                )
            })
            .child(
                Button::new("back")
                    .ghost()
                    .small()
                    .rounded_full()
                    .icon(Icon::new(IconName::ChevronLeft))
                    .accessibility_label("Back")
                    .tooltip("Back · Alt+Left")
                    .disabled(self.history.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.go_back(window, cx);
                    })),
            )
            .child(
                Button::new("forward")
                    .ghost()
                    .small()
                    .rounded_full()
                    .icon(Icon::new(IconName::ChevronRight))
                    .accessibility_label("Forward")
                    .tooltip("Forward · Alt+Right")
                    .disabled(self.future.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.go_forward(window, cx);
                    })),
            )
            .child(
                div().w(px(420.)).max_w(relative(0.55)).child(
                    inputs::search(&self.search)
                        .cleanable(true)
                        .disabled(matches!(
                            self.page,
                            Page::Metadata(_) | Page::BatchMetadata(_) | Page::LyricsEditor(_)
                        )),
                ),
            )
            .child(div().flex_1())
            .when(
                !self.snapshot.roots.is_empty() && self.page != Page::Folders,
                |d| {
                    d.child(
                        round_button(
                            "toolbar-rescan",
                            Icon::new(IconName::FolderSync),
                            "Rescan music folders",
                        )
                        .disabled(self.scanning)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.start_scan();
                            cx.notify();
                        })),
                    )
                },
            )
            .when(self.initialized && !self.page_adds_folders(), |d| {
                d.child(
                    Button::new("toolbar-add-folder")
                        .ghost()
                        .small()
                        .rounded_full()
                        .icon(Icon::new(IconName::FolderPlus).size_4())
                        .label("Add folder")
                        .accessibility_label("Add music folder")
                        .tooltip("Add music folder")
                        .disabled(self.picking_file || self.scanning)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_folder();
                            cx.notify();
                        })),
                )
            })
    }
}
