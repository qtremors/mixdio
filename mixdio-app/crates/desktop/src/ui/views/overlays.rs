// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Confirmation dialogs, playlist selection, and track details.

mod details;
mod playlists;
mod questions;
mod signal_path;
mod sleep_timer;

use super::{controls::*, *};
use std::rc::Rc;

/// What stands in a dialog, and the button that carries it out.
struct Dialog {
    parts: Vec<AnyElement>,
    action: Option<AnyElement>,
    /// What Enter does while no button or field has the focus.
    on_enter: Option<OnEnter>,
}

type OnEnter = Rc<dyn Fn(&mut MusicApp, &mut Window, &mut Context<MusicApp>)>;

impl Dialog {
    fn new() -> Self {
        Self {
            parts: Vec::new(),
            action: None,
            on_enter: None,
        }
    }

    fn question(title: impl Into<SharedString>, text: &'static str, cx: &App) -> Self {
        Self::new()
            .child(dialog_title(title))
            .child(dialog_text(text, cx))
    }

    fn child(mut self, part: impl IntoElement) -> Self {
        self.parts.push(part.into_any_element());
        self
    }

    fn children(mut self, parts: impl IntoIterator<Item = Div>) -> Self {
        self.parts
            .extend(parts.into_iter().map(IntoElement::into_any_element));
        self
    }

    fn action(mut self, button: Button) -> Self {
        self.action = Some(button.into_any_element());
        self
    }

    /// A button that Enter presses too. What cannot be undone has to be clicked.
    fn answer(
        mut self,
        label: &'static str,
        act: impl Fn(&mut MusicApp, &mut Window, &mut Context<MusicApp>) + 'static,
        cx: &mut Context<MusicApp>,
    ) -> Self {
        let act: OnEnter = Rc::new(act);
        self.on_enter = Some(Rc::clone(&act));
        self.action(confirm(
            label,
            true,
            move |this, window, cx| act(this, window, cx),
            cx,
        ))
    }
}

impl MusicApp {
    pub(in crate::ui) fn render_overlay(
        &mut self,
        shade: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let overlay = self.overlay.clone()?;
        let palette = self.studio_palette();
        let title = match &overlay {
            Overlay::RestoreBackup => "Restore a backup",
            Overlay::SleepTimer => "Sleep timer",
            Overlay::CloseUnsaved => "Unsaved changes",
            Overlay::DiscardEdits(..) => "Unsaved changes",
            Overlay::CreatePlaylist => "New playlist",
            Overlay::RenamePlaylist(_) => "Rename playlist",
            Overlay::SmartMix(None) => "New smart mix",
            Overlay::SmartMix(Some(_)) => "Edit smart mix",
            Overlay::SaveQueue => "Save queue as playlist",
            Overlay::Shortcuts => "Keyboard shortcuts",
            Overlay::ClearListening => "Clear listening history",
            Overlay::SignalPath => "Audio signal path",
            Overlay::AddToPlaylist(_) => "Add to playlist",
            Overlay::DeletePlaylist(_) => "Delete playlist",
            Overlay::Discard(_) => "Move music files to the trash",
            Overlay::RemoveFolder(_) => "Remove music folder",
            Overlay::Reset(_) => "Reset library",
            Overlay::Details(_) => "Track details",
            Overlay::RelocateFolder(_) => "Relocate music folder",
        };
        let dismiss_label = match &overlay {
            Overlay::Details(_)
            | Overlay::SignalPath
            | Overlay::SleepTimer
            | Overlay::Shortcuts
            | Overlay::AddToPlaylist(_) => "Close",
            _ => "Cancel",
        };
        let wide_modal = matches!(
            &overlay,
            Overlay::SignalPath | Overlay::Details(_) | Overlay::SmartMix(_) | Overlay::Shortcuts
        );
        let mut panel = div()
            .occlude()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::shade(shade))
            .child(div().absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_overlay(window, cx);
                    cx.notify();
                }),
            ));
        let mut content = div()
            .id("overlay-panel")
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .role(gpui_kit::accesskit::Role::Dialog)
            .aria_label(title)
            .w(px(match &overlay {
                Overlay::Shortcuts => 680.,
                _ if wide_modal => 520.,
                _ => 448.,
            }))
            .max_h((window.viewport_size().height - px(48.)).min(px(600.)))
            .overflow_y_scroll()
            .p_6()
            .rounded_2xl()
            .bg(palette.card)
            .border_1()
            .border_color(palette.hairline)
            .shadow(theme::StudioPalette::dialog_shadow(
                self.preferences.light_theme,
            ))
            .flex()
            .flex_col()
            .gap_3();
        let dialog = match overlay {
            Overlay::RestoreBackup => {
                let (body, action) = self.render_backup_review(cx);
                Dialog {
                    parts: vec![body.into_any_element()],
                    action,
                    on_enter: None,
                }
            }
            Overlay::SmartMix(id) => {
                let (body, action) = self.render_smart_mix(id, cx);
                Dialog {
                    parts: vec![body.into_any_element()],
                    action: Some(action),
                    on_enter: None,
                }
            }
            Overlay::SignalPath => self.signal_path_dialog(cx),
            Overlay::Shortcuts => Dialog::new()
                .child(dialog_title("Keyboard shortcuts"))
                .child(settings::shortcut_list(palette, cx)),
            Overlay::ClearListening => self.clear_listening_dialog(cx),
            Overlay::CloseUnsaved => self.close_unsaved_dialog(cx),
            Overlay::SleepTimer => self.sleep_timer_dialog(cx),
            Overlay::DiscardEdits(page, back) => self.discard_edits_dialog(page, back, cx),
            Overlay::CreatePlaylist | Overlay::RenamePlaylist(_) | Overlay::SaveQueue => {
                self.playlist_name_dialog(&overlay, cx)
            }
            Overlay::RelocateFolder(_) => self.relocate_folder_dialog(cx),
            Overlay::Reset(all) => self.reset_dialog(all, cx),
            Overlay::Details(song) => self.details_dialog(*song, cx),
            Overlay::AddToPlaylist(songs) => self.add_to_playlist_dialog(songs, cx),
            Overlay::DeletePlaylist(id) => self.delete_playlist_dialog(id, cx),
            Overlay::Discard(songs) => self.discard_dialog(songs, cx),
            Overlay::RemoveFolder(root) => self.remove_folder_dialog(root, cx),
        };
        if let Some(act) = dialog.on_enter {
            content =
                content.on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter"
                        && !event.keystroke.modifiers.modified()
                        && !event.is_held
                        && this.overlay_focus.is_focused(window)
                    {
                        act(this, window, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }));
        }
        content = content.children(dialog.parts).child(
            div()
                .mt_2()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("close-overlay")
                        .ghost()
                        .rounded_full()
                        .px_4()
                        .label(dismiss_label)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_overlay(window, cx);
                            cx.notify();
                        })),
                )
                .children(dialog.action),
        );
        let content = content
            .track_scroll(&self.overlay_scroll)
            .focus_trap("modal-focus", &self.overlay_focus)
            .into_any_element();
        let content = motion::enter(
            div()
                .relative()
                .child(content)
                .child(glide::wheel(&self.overlay_scroll))
                .child(
                    div()
                        .absolute()
                        .right_0()
                        .top_4()
                        .bottom_4()
                        .w(px(16.))
                        .child(Scrollbar::vertical(&self.overlay_scroll)),
                ),
            "dialog-enter",
            self.preferences.reduce_motion,
        );
        panel = panel.child(content);
        Some(panel.into_any_element())
    }
}
