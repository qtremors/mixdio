// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What the app has to say: results and errors, above the dock.

use super::*;

impl MusicApp {
    /// Running work, results, and errors float above the dock instead of moving the page.
    pub(super) fn render_notice(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let worth_showing = !self.status.is_empty()
            && self.status != "Your library is ready."
            && self.status != "Add a music folder to get started.";
        let notice = self.warnings.unread() > 0 || worth_showing;
        let warnings = self.warnings.unread();
        let choosing = self.selection_bar_shown();
        let reduced = self.preferences.reduce_motion;
        let shown = self.notice_motion.follow(notice, reduced, window);
        if notice {
            self.notice_text.clone_from(&self.status);
        }
        let work = self.render_work(cx);
        if !notice && shown == 0. && !choosing && work.is_none() {
            return None;
        }
        let palette = self.studio_palette();
        // In the middle of the dock, wherever that is while the side panel opens.
        let open = self
            .drawer_motion
            .follow(self.right_drawer.is_some(), reduced, window);
        let (right, width) = self.dock_between(open, window);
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
                .pr_1()
                .py_1()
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
                .when(warnings > 0, |d| {
                    d.child(
                        Button::new("show-warnings")
                            .ghost()
                            .label(if self.notice_text.contains("warning") {
                                "Show".into()
                            } else {
                                count_label(warnings, "warning")
                            })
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
                            .label("Undo")
                            .tooltip("Undo · Ctrl+Z")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.undo_last(window, cx);
                                cx.notify();
                            })),
                    )
                })
                .child(
                    Button::new("dismiss-status")
                        .ghost()
                        .icon(Icon::new(IconName::X))
                        .accessibility_label("Dismiss notice")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.status.clear();
                            this.warnings.read();
                            cx.notify();
                        })),
                )
        });
        Some(
            div()
                .absolute()
                .right(px(right))
                .w(px(width))
                .bottom(px(columns::DOCK_SPACE))
                .px_4()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .children(notice)
                .children(bar)
                // Last, so that nothing that comes and goes above can move it.
                .children(work)
                .into_any_element(),
        )
    }
}
