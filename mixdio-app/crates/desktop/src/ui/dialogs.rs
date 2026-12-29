// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Modal focus ownership is independent of the content of each dialog.
use super::*;

/// Something to turn on or off in a dialog, with its switch at the end of the line.
pub(in crate::ui) fn dialog_option(label: &'static str, switch: Switch) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(div().flex_1().min_w_0().text_sm().child(label))
        .child(
            div()
                .flex_shrink_0()
                // Pressing it leaves the focus where it was, like that of a button.
                .capture_any_mouse_down(|event, window, _| {
                    if event.button == MouseButton::Left {
                        window.prevent_default();
                    }
                })
                .child(switch.accessibility_label(label)),
        )
}

impl MusicApp {
    pub(in crate::ui) fn open_overlay(
        &mut self,
        overlay: Overlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.overlay_return_focus = window
                .focused(cx)
                .filter(|focus| self.focus.contains(focus, window));
        } else if matches!(self.overlay, Some(Overlay::RestoreBackup))
            && !matches!(overlay, Overlay::RestoreBackup)
        {
            self.backup_review = None;
        }
        self.overlay_scroll = ScrollHandle::new();
        match &overlay {
            Overlay::CreatePlaylist
            | Overlay::RenamePlaylist(_)
            | Overlay::SaveQueue
            | Overlay::AddToPlaylist(_) => self
                .playlist_name
                .update(cx, |input, cx| input.focus(window, cx)),
            Overlay::SmartMix(_) => self
                .smart_name
                .update(cx, |input, cx| input.focus(window, cx)),
            Overlay::RelocateFolder(_) => self
                .folders
                .new_place
                .update(cx, |input, cx| input.focus(window, cx)),
            _ => window.focus(&self.overlay_focus, cx),
        }
        self.overlay = Some(overlay);
        cx.notify();
    }
    pub(in crate::ui) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(overlay) = self.overlay.take() {
            if matches!(overlay, Overlay::RestoreBackup) {
                self.backup_review = None;
            }
            let focus = self
                .overlay_return_focus
                .take()
                .unwrap_or_else(|| self.focus.clone());
            let focus = if window.is_action_available_in(&Escape, &focus) {
                focus
            } else {
                self.focus.clone()
            };
            window.focus(&focus, cx);
            cx.notify();
        }
    }
}
