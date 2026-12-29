// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What the app has to say: progress, results, and errors, above the dock.

use super::*;

impl MusicApp {
    /// Progress, results, and errors float above the dock instead of moving the page.
    pub(super) fn render_notice(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let busy = self.scanning || self.file_work.is_some();
        let worth_showing = !self.status.is_empty()
            && self.status != "Your library is ready."
            && self.status != "Add a music folder to get started.";
        let notice = busy || self.warnings.unread() > 0 || worth_showing;
        let warnings = self.warnings.unread();
        let choosing = self.selection_bar_shown();
        let reduced = self.preferences.reduce_motion;
        let shown = self.notice_motion.follow(notice, reduced, window);
        if notice {
            self.notice_text.clone_from(&self.status);
        }
        if !notice && shown == 0. && !choosing {
            return None;
        }
        let palette = self.studio_palette();
        let bar = choosing.then(|| {
            let bar = self.render_selection_bar(cx);
            motion::enter(div().child(bar), "selection-bar-enter", reduced)
        });
        let notice = (notice || shown > 0.).then(|| {
            div()
                .relative()
                .top(px(8. * (1. - shown)))
                .opacity(shown)
                .occlude()
                .max_w(px(620.))
                .min_w_0()
                .pl_4()
                .pr_2()
                .py_1()
                .min_h(px(40.))
                .rounded_xl()
                .bg(palette.card_high)
                .border_1()
                .border_color(palette.outline)
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child(self.notice_text.clone()),
                )
                .when(busy, |d| {
                    d.child(
                        Button::new("status-cancel-scan")
                            .ghost()
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, _| {
                                this.library.cancel.store(true, Ordering::Relaxed)
                            })),
                    )
                })
                .when(warnings > 0, |d| {
                    d.child(
                        Button::new("show-warnings")
                            .ghost()
                            .small()
                            .label(count_label(warnings, "warning"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.warnings.read();
                                this.navigate(Page::Folders, window, cx)
                            })),
                    )
                })
                .when(self.can_undo_notice(), |d| {
                    d.child(
                        Button::new("undo-notice")
                            .ghost()
                            .small()
                            .label("Undo")
                            .tooltip("Undo · Ctrl+Z")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.undo_last();
                                cx.notify();
                            })),
                    )
                })
                .when(!busy, |d| {
                    d.child(
                        Button::new("dismiss-status")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::X).size_3())
                            .accessibility_label("Dismiss notice")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.status.clear();
                                this.warnings.read();
                                cx.notify();
                            })),
                    )
                })
        });
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(columns::DOCK_SPACE))
                .px_4()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .children(notice)
                .children(bar)
                .into_any_element(),
        )
    }
}
