// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What can be done with the selected entries, above the dock.

use super::{
    controls::{dots_control, round_button},
    *,
};
use mixdio_core::checkup::Issue;

impl MusicApp {
    pub(in crate::ui) fn selection_bar_shown(&self) -> bool {
        self.selection.choosing || self.selection.len() > 1
    }

    /// Floats above the dock, so choosing entries never moves them.
    pub(in crate::ui) fn render_selection_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.studio_palette();
        let nothing = self.selection.len() == 0;
        let button = |id: &'static str, label: &'static str, icon: Icon, act: Act| {
            round_button(id, icon, label)
                .disabled(nothing)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.act(act.clone(), &Target::Selection, window, cx);
                }))
        };
        let mut bar = div()
            .occlude()
            .h(px(44.))
            .pl_4()
            // As much room as above and below the last button.
            .pr(px(3.))
            .rounded_full()
            .bg(palette.card_high)
            .border_1()
            .border_color(palette.outline)
            .flex()
            .items_center()
            .gap_1()
            .child(
                // Wide enough for any number, so that the buttons stay where they are.
                div()
                    .w(px(116.))
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(format!(
                        "{} selected",
                        mixdio_core::model::grouped(self.selection.len())
                    )),
            )
            .child(button(
                "selected-play",
                "Play",
                assets::Solid::Play.icon(),
                Act::Play,
            ))
            .child(button(
                "selected-next",
                "Play next",
                Icon::new(IconName::ListStart),
                Act::PlayNext,
            ))
            .child(button(
                "selected-queue",
                "Add to queue",
                Icon::new(IconName::ListEnd),
                Act::Enqueue,
            ))
            .child(button(
                "selected-playlist",
                "Add to playlist",
                Icon::new(IconName::ListPlus),
                Act::AddToPlaylist,
            ))
            .child(button(
                "selected-favorite",
                "Add to favorites",
                Icon::new(IconName::Heart),
                Act::Favorite(true),
            ));
        if let Some(label) = self.removable_label() {
            bar = bar.child(button(
                "selected-remove",
                label,
                Icon::new(IconName::Minus),
                Act::Remove,
            ));
        }
        // Elsewhere this is rarely wanted, so there it is only in the menu.
        if self.page == Page::Issue(Issue::Duplicates) {
            bar = bar.child(button(
                "selected-discard",
                if cfg!(windows) {
                    "Move to Recycle Bin"
                } else {
                    "Move to trash"
                },
                Icon::new(IconName::Trash),
                Act::Discard,
            ));
        }
        bar.child(if nothing {
            div()
                .size(px(crate::ui::button::CONTROL))
                .into_any_element()
        } else {
            dots_control(
                "selected-more",
                MenuOf::Selection,
                Anchor::BottomRight,
                self,
                cx,
            )
            .into_any_element()
        })
        .child(div().w(px(1.)).h(px(18.)).mx_1().bg(palette.hairline))
        .child(
            Button::new("select-all")
                .ghost()
                .label("All")
                .accessibility_label("Select all")
                .tooltip("Select all · Ctrl+A")
                .on_click(cx.listener(|this, _, _, cx| this.select_all(cx))),
        )
        .child(
            round_button("selection-done", Icon::new(IconName::X), "Clear selection")
                .tooltip("Clear selection · Esc")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.selection.clear();
                    cx.notify();
                })),
        )
        .into_any_element()
    }
}
