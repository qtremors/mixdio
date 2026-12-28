// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What stands in the place of a library that cannot be opened, and the ways out.

use super::{controls::hint, *};
use mixdio_core::{library::safety::Recovery, listening::age_label, model::now};

/// Why there is no library.
pub(in crate::ui) struct LibraryFailure {
    pub reason: String,
    pub copied_at: Option<i64>,
}

impl MusicApp {
    pub(super) fn render_unavailable(
        &self,
        failure: &LibraryFailure,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let description = format!(
            "Your music files are not affected. The library is kept in {}. {}",
            self.paths.database.display(),
            if failure.copied_at.is_some() {
                "Mixdio keeps a copy of it, and can go back to that."
            } else {
                "Another program may be using it, so trying again can help."
            }
        );
        let recover = |id: &'static str, label: String, recovery: Recovery, cx: &mut Context<_>| {
            Button::new(id)
                .rounded_full()
                .px_5()
                .label(label)
                .on_click(cx.listener(move |this: &mut Self, _, _, cx| {
                    this.library_failed = None;
                    this.send_library(LibraryCommand::Recover(recovery));
                    cx.notify();
                }))
        };
        let actions = div()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_2()
            .when_some(failure.copied_at, |actions, at| {
                let age = age_label(at, now()).to_lowercase();
                actions.child(
                    recover(
                        "library-copy",
                        format!("Use the copy ({age})"),
                        Recovery::UseCopy,
                        cx,
                    )
                    .primary(),
                )
            })
            .child(recover(
                "library-again",
                "Try again".into(),
                Recovery::TryAgain,
                cx,
            ))
            .child(recover(
                "library-empty",
                "Start with an empty library".into(),
                Recovery::StartEmpty,
                cx,
            ));
        let details = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .child(actions)
            .child(hint(
                format!(
                    "{} · The damaged file is kept beside the new one.",
                    failure.reason
                ),
                cx,
            ));
        self.render_empty(
            "Your library could not be opened",
            &description,
            IconName::TriangleAlert,
            Some(details.into_any_element()),
            cx,
        )
    }
}
