// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The main window: the workspace or fullscreen, dialogs above it, and what keys and mouse buttons do.

use super::*;

impl MusicApp {
    /// Keyboard control of playback, which works in the main window and the mini player.
    pub(in crate::ui) fn playback_actions<E: InteractiveElement>(
        element: E,
        cx: &mut Context<Self>,
    ) -> E {
        element
            .on_action(cx.listener(|this, _: &ToggleShuffle, window, cx| {
                // The same keys save in an editor, also when no field has the focus.
                if this.mini.is_some() || !this.save_draft(window, cx) {
                    this.toggle_shuffle(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SaveDraft, window, cx| {
                if this.mini.is_some() {
                    this.toggle_shuffle(cx);
                } else {
                    this.save_draft(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleRepeat, _, cx| this.cycle_repeat(cx)))
            .on_action(cx.listener(|this, _: &FavoriteCurrent, _, cx| {
                if let Some(song) = this.queue.current().cloned()
                    && let Some(ids) = this.library_ids(&[song])
                {
                    for id in ids {
                        this.send_library(LibraryCommand::Favorite(id));
                    }
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TogglePlayback, _, cx| {
                this.toggle();
                this.queue_changed();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NextTrack, _, cx| {
                this.next();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PreviousTrack, _, cx| {
                this.previous();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &VolumeUp, window, cx| {
                let next = (this.preferences.volume + 0.05).min(1.);
                this.set_volume(next, window, cx);
            }))
            .on_action(cx.listener(|this, _: &VolumeDown, window, cx| {
                let next = (this.preferences.volume - 0.05).max(0.);
                this.set_volume(next, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Mute, _, cx| this.mute(cx)))
            .on_action(cx.listener(|this, _: &SeekForward, _, cx| {
                this.seek_to((this.position + 10.).min(this.duration));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SeekBackward, _, cx| {
                this.seek_to((this.position - 10.).max(0.));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MiniPlayerMode, window, cx| {
                this.toggle_mini_player(window, cx)
            }))
    }
}

impl Render for MusicApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        covers::begin_frame(cx.entity_id(), cx);
        self.sync_window_title(window);
        glide::allow(!self.preferences.reduce_motion, cx);
        if cx.reduce_motion() != self.preferences.reduce_motion {
            cx.set_reduce_motion(self.preferences.reduce_motion);
        }
        let shade = self.shade.follow(
            self.overlay.is_some(),
            self.preferences.reduce_motion,
            window,
        );
        let overlay = self.render_overlay(shade, window, cx).or_else(|| {
            // The dialog has closed already. The window behind it lights up again.
            (shade > 0.).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme::shade(shade))
                    .into_any_element()
            })
        });
        let popup = self.render_popup();
        let content = if self.immersive {
            let panels = &self.panels;
            panels.hide(
                &[&panels.sidebar, &panels.page, &panels.drawer, &panels.dock],
                cx,
            );
            let fullscreen = show(
                &panels.fullscreen,
                StyleRefinement::default().size_full(),
                window,
            );
            self.clear_cells(cx);
            div().flex_1().min_h_0().child(fullscreen)
        } else {
            self.render_workspace(window, cx)
        };

        Self::playback_actions(div(), cx)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .track_focus(&self.focus)
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                if this.overlay.is_none() {
                    window.focus(&this.focus, cx);
                }
            }))
            .on_scroll_wheel(cx.listener(|this, _, window, cx| {
                if this.overlay.is_none()
                    && window.focused(cx).is_some_and(|focus| {
                        window.is_action_available_in(&ActivateCollection, &focus)
                    })
                {
                    window.focus(&this.focus, cx);
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // Buttons and fields keep these keys for themselves while they have the focus.
                if this.overlay.is_some() || window.focused(cx).as_ref() != Some(&this.focus) {
                    return;
                }
                if this.type_ahead(&event.keystroke, window, cx) {
                    return cx.stop_propagation();
                }
                if event.keystroke.modifiers.modified() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "space" => {
                        this.toggle();
                        this.queue_changed();
                    }
                    "enter" => this.activate_cursor(window, cx),
                    "delete" => this.delete_selected(window, cx),
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| {
                    if this.overlay.is_none() {
                        this.go_back(window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| {
                    if this.overlay.is_none() {
                        this.go_forward(window, cx);
                    }
                }),
            )
            .drag_over::<ExternalPaths>(|root, _, _, _| root.opacity(0.6))
            .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| {
                this.drop_files(files.paths());
                cx.notify();
            }))
            .key_context(if self.overlay.is_some() {
                "PlayerModal"
            } else {
                "Player"
            })
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &PageUp, window, cx| {
                this.keyboard_scroll(-1., false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &PageDown, window, cx| {
                this.keyboard_scroll(1., false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ScrollTop, window, cx| {
                this.keyboard_scroll(-1., true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ScrollBottom, window, cx| {
                this.keyboard_scroll(1., true, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &MoveUp, window, cx| this.arrow(-1, 0, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveDown, window, cx| this.arrow(1, 0, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveLeft, window, cx| this.arrow(0, -1, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveRight, window, cx| this.arrow(0, 1, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExtendUp, window, cx| this.arrow(-1, 0, true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExtendDown, window, cx| this.arrow(1, 0, true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &FilterPage, window, cx| this.open_filter(window, cx)))
            .on_action(
                cx.listener(|this, _: &NewPlaylist, window, cx| this.new_playlist(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.navigate(Page::Settings, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Forward, window, cx| this.go_forward(window, cx)))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                if !matches!(
                    this.page,
                    Page::Metadata(_) | Page::BatchMetadata(_) | Page::LyricsEditor(_)
                ) {
                    this.search.update(cx, |input, cx| input.focus(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowQueue, _, cx| {
                this.toggle_drawer(RightDrawer::Queue, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowLyrics, _, cx| {
                this.toggle_drawer(RightDrawer::Lyrics, cx);
            }))
            .on_action(cx.listener(|this, _: &Fullscreen, window, cx| {
                this.fullscreen(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Undo, window, cx| {
                this.undo_last(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowShortcuts, window, cx| {
                this.open_overlay(Overlay::Shortcuts, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Back, window, cx| {
                this.go_back(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                this.escape(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &FindCurrent, window, cx| {
                this.find_current(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenMenu, window, cx| {
                this.open_cursor_menu(window, cx);
            }))
            .child(content)
            .children(overlay)
            .children(popup)
    }
}
