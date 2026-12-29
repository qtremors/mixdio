// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Work on many files, such as a scan, with how far it is and a way to stop it.

use super::*;
use mixdio_core::model::grouped;

const WIDTH: f32 = 500.;
const HEIGHT: f32 = 100.;
/// Room for the longer of the two labels, so that the button never changes its size.
const CANCEL_WIDTH: f32 = 124.;

/// What runs at the moment, in the parts that are shown.
struct Work<'a> {
    title: &'static str,
    done: usize,
    total: usize,
    file: &'a str,
}

impl Work<'_> {
    fn count(&self) -> String {
        if self.total == 0 {
            String::new()
        } else {
            format!("{} of {}", grouped(self.done), grouped(self.total))
        }
    }

    fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.
        } else {
            (self.done as f32 / self.total as f32).min(1.)
        }
    }
}

impl MusicApp {
    fn work(&self) -> Option<Work<'_>> {
        if let Some(work) = &self.file_work {
            return Some(Work {
                title: match work.task {
                    Task::Loudness => "Measuring loudness",
                    Task::Tags => "Saving tags",
                    Task::Discarding => "Moving files",
                },
                done: work.done,
                total: work.total,
                file: &work.current,
            });
        }
        self.scanning.then(|| {
            let scan = &self.scan_progress;
            Work {
                title: "Scanning music folders",
                done: scan.discovered,
                total: scan.total.max(scan.discovered),
                file: &scan.current,
            }
        })
    }

    /// Whether the running work was told to stop, which takes until the file at hand is done.
    fn cancelling(&self) -> bool {
        self.library.cancel.load(Ordering::Relaxed)
    }

    fn cancel_work(&mut self, cx: &mut Context<Self>) {
        self.library.cancel.store(true, Ordering::Relaxed);
        cx.notify();
    }

    /// Nothing in here may change its size with the text: the button has to stay under the pointer.
    pub(super) fn render_work(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let work = self.work()?;
        let palette = self.studio_palette();
        let cancelling = self.cancelling();
        let muted = cx.theme().muted_foreground;
        let panel = div()
            .occlude()
            .w(px(WIDTH))
            .max_w_full()
            .h(px(HEIGHT))
            .flex_shrink_0()
            .px_5()
            .rounded_2xl()
            .shadow_lg()
            .bg(palette.card_high)
            .border_1()
            .border_color(palette.outline)
            .flex()
            .items_center()
            .gap_5()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_xs()
                    .line_height(px(18.))
                    .child(
                        div()
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child(work.title),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(muted)
                                    .child(work.count()),
                            ),
                    )
                    .child(
                        div()
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .overflow_hidden()
                            .bg(palette.outline)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(work.fraction()))
                                    .rounded_full()
                                    .bg(cx.theme().primary),
                            ),
                    )
                    .child(div().h(px(18.)).truncate().text_color(muted).child(
                        if work.total == 0 {
                            "Looking for files…".to_owned()
                        } else {
                            work.file.to_owned()
                        },
                    )),
            )
            .child(
                Button::new("cancel-work")
                    .w(px(CANCEL_WIDTH))
                    .label(if cancelling {
                        "Cancelling…"
                    } else {
                        "Cancel"
                    })
                    .disabled(cancelling)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_work(cx))),
            );
        Some(motion::enter(
            div().max_w_full().child(panel),
            "work-enter",
            self.preferences.reduce_motion,
        ))
    }
}
