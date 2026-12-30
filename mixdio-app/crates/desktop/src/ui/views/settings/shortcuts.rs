// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The list of keyboard shortcuts.

use super::*;

/// Every global shortcut with its action, in as many columns as fit.
pub(in crate::ui) fn shortcut_list(palette: theme::StudioPalette, cx: &App) -> Div {
    let mut grid = div().flex().flex_wrap().mx_neg_3();
    for (keys, action) in [
        ("Space", "Play / pause"),
        ("Ctrl + Left / Right", "Previous / next track"),
        ("Left / Right", "Seek 5 seconds, or move in a grid"),
        ("Shift + Left / Right", "Seek 10 seconds"),
        ("Ctrl + Up / Down", "Volume"),
        ("Ctrl + M", "Mute / unmute"),
        ("Ctrl + S", "Shuffle, or save tags and lyrics"),
        ("Ctrl + R", "Repeat"),
        ("Ctrl + D", "Favorite the playing track"),
        ("Ctrl + J", "Find the playing track"),
        ("Up / Down", "Move through a list"),
        ("Any letters", "Go to what starts with them"),
        ("Enter", "Play or open the selection"),
        ("Menu or Shift + F10", "Open the menu of the selection"),
        ("Ctrl or Shift + click", "Select several"),
        ("Shift + Up / Down", "Extend the selection"),
        ("Ctrl + A", "Select everything listed"),
        ("F2", "Edit tags, or rename a playlist"),
        ("Delete", "Remove what is selected"),
        ("Ctrl + Z", "Undo the last removal"),
        ("Ctrl + F", "Filter this page"),
        ("Ctrl + K or /", "Search the library"),
        ("Alt + Left / Right", "Back / forward"),
        ("F5", "Look for new music"),
        ("Ctrl + N", "New playlist"),
        ("Ctrl + Q", "Show or hide what plays next"),
        ("Ctrl + L", "Show or hide the lyrics"),
        ("Ctrl + B", "Compact sidebar"),
        ("Ctrl + Shift + M", "Mini player"),
        ("F11", "Fullscreen"),
        ("Ctrl + ,", "Settings"),
        ("F1 or ?", "Keyboard shortcuts"),
        ("Escape", "Clear, close, or leave"),
    ] {
        grid = grid.child(
            div()
                .flex_1()
                .min_w(px(360.))
                .px_3()
                .py_1()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(hint(action, cx).flex_1().min_w_0())
                .child(
                    div()
                        .flex_shrink_0()
                        .px_3()
                        .py(px(2.))
                        .rounded_full()
                        .bg(palette.pill)
                        .border_1()
                        .border_color(palette.hairline)
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child(keys),
                ),
        );
    }
    grid
}
