// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! A small window with the playing track and its controls, shown instead of the main window. Both
//! draw the same [`MusicApp`].

use super::{button::TOOL, views::controls::round_button, *};
use crate::native;
use gpui_kit::{TitlebarOptions, WindowControlArea, WindowDecorations};

const WIDTH: f32 = 388.;
const HEIGHT: f32 = 134.;
const COVER: f32 = 80.;
/// Distance from the corner of the screen where it first appears.
const MARGIN: f32 = 24.;

/// The mini player while it is open.
pub(super) struct Open {
    pub(super) window: AnyWindowHandle,
    view: Entity<MiniPlayer>,
}

pub(super) struct MiniPlayer {
    app: WeakEntity<MusicApp>,
    /// The main window's seek bar belongs to that window, so this one has its own.
    seek: Entity<SliderState>,
    seeking: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl MiniPlayer {
    fn new(app: &Entity<MusicApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let seek = cx.new(|_| SliderState::new().min(0.).max(100.).step(0.1));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // Some window managers only listen once the window exists.
        window.request_decorations(WindowDecorations::Client);
        let view = app.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            // Closing leads back to the main window, which decides whether to quit.
            let _ = view.update(cx, |app, cx| app.leave_mini_player(window, cx));
            false
        });
        Self {
            app: app.downgrade(),
            focus,
            seeking: false,
            _subscriptions: vec![
                cx.observe_in(app, window, |this, _, window, cx| this.follow(window, cx)),
                cx.subscribe_in(&seek, window, |this, _, event, _, cx| {
                    let (percent, done) = match event {
                        SliderEvent::Change(SliderValue::Single(percent)) => (*percent, false),
                        SliderEvent::Release(SliderValue::Single(percent)) => (*percent, true),
                        _ => return,
                    };
                    this.seeking = !done;
                    let _ = this.app.update(cx, |app, cx| {
                        if done && !app.seeking {
                            return;
                        }
                        app.seeking = !done;
                        let position = app.duration * f64::from(percent) / 100.;
                        if done {
                            app.seek_to(position);
                        } else {
                            app.position = position;
                        }
                        cx.notify();
                    });
                }),
                cx.observe_window_bounds(window, |this, window, cx| {
                    let placement = window_state::Placement::of(window.window_bounds());
                    let _ = this.app.update(cx, |app, _| app.mini_placement = placement);
                }),
            ],
            seek,
        }
    }

    /// Move the seek bar along and draw again.
    pub fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(app) = self.app.upgrade() {
            let app_state = app.read(cx);
            if self.seeking && !app_state.seeking {
                self.seeking = false;
            }
            if !self.seeking {
                let percent = app_state.played_percent();
                self.seek
                    .update(cx, |slider, cx| slider.set_value(percent, window, cx));
            }
        }
        cx.notify();
    }
}

impl Render for MiniPlayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        covers::begin_frame(cx.entity_id(), cx);
        let seek = self.seek.clone();
        let focus = self.focus.clone();
        self.app
            .update(cx, |app, cx| app.render_mini(&seek, &focus, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

impl MusicApp {
    pub(in crate::ui) fn played_percent(&self) -> f32 {
        if self.duration > 0. {
            (self.position / self.duration * 100.).clamp(0., 100.) as f32
        } else {
            0.
        }
    }

    pub(in crate::ui) fn toggle_mini_player(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mini.is_some() {
            self.leave_mini_player(window, cx);
        } else {
            self.enter_mini_player(window, cx);
        }
    }

    /// Replace the main window, which is `window`, with the mini player.
    pub(in crate::ui) fn enter_mini_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mini) = &self.mini {
            let handle = mini.window;
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    native::show(window);
                    cx.activate(true);
                });
            });
            return;
        }
        if self.mini_opening {
            return;
        }
        // Unsaved edits and questions stay in sight.
        if self.draft_dirty() || self.metadata_busy() || self.overlay.is_some() {
            self.status = "Finish what is open before switching to the mini player.".into();
            cx.notify();
            return;
        }
        if self.immersive {
            self.fullscreen(window, cx);
        }
        self.mini_opening = true;
        let app = cx.entity();
        let bounds = window_state::mini_bounds(
            &self.paths.data,
            size(px(WIDTH), px(HEIGHT)),
            px(MARGIN),
            cx,
        );
        // The app is being updated, and the new window draws it right away.
        window.defer(cx, move |window, cx| {
            if app.read(cx).mini.is_some() {
                app.update(cx, |app, _| app.mini_opening = false);
                return;
            }
            let opened = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(bounds.size),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Mixdio mini player".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_decorations: Some(WindowDecorations::Client),
                    is_resizable: false,
                    ..window_state::identity()
                },
                cx,
                |window, cx| cx.new(|cx| MiniPlayer::new(&app, window, cx)),
            );
            match opened {
                Ok((handle, view)) => {
                    #[cfg(windows)]
                    let _ = handle.update(cx, |_, window, _| native::keep_on_top(window, true));
                    native::hide(window);
                    app.update(cx, |app, cx| {
                        app.mini_opening = false;
                        app.mini = Some(Open {
                            window: handle,
                            view,
                        });
                        cx.notify();
                    });
                }
                Err(error) => {
                    log::error!("Could not open the mini player: {error:#}");
                    app.update(cx, |app, cx| {
                        app.mini_opening = false;
                        app.status = "Could not open the mini player.".into();
                        cx.notify();
                    });
                }
            }
        });
    }

    /// Return to the main window. `window` is either of the two.
    pub(in crate::ui) fn leave_mini_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mini_opening = false;
        self.seeking = false;
        let Some(mini) = self.mini.take() else {
            return;
        };
        if let Some(placement) = &self.mini_placement
            && let Err(error) = placement.save_mini(&self.paths.data)
        {
            log::warn!("Could not remember the mini player: {error}");
        }
        covers::end_frames(mini.view.entity_id(), cx);
        let main = self.main_window;
        if window.window_handle() == main {
            native::show(window);
            let _ = mini
                .window
                .update(cx, |_, window, _| window.remove_window());
        } else {
            window.remove_window();
            let _ = main.update(cx, |_, window, _| native::show(window));
        }
        cx.notify();
    }

    /// Let the mini player follow the position without drawing anything else.
    pub(in crate::ui) fn mini_moved(&self, cx: &mut Context<Self>) {
        let Some(mini) = &self.mini else { return };
        let view = mini.view.clone();
        let handle = mini.window;
        // The view reads this app, which is still being updated.
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                view.update(cx, |view, cx| view.follow(window, cx));
            });
        });
    }

    fn render_mini(
        &mut self,
        seek: &Entity<SliderState>,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let light = self.preferences.light_theme;
        let disabled = self.playback_disabled();
        let current = self.queue.current().cloned();
        let title = current
            .as_ref()
            .map_or_else(|| "Nothing playing".into(), |song| song.title.clone());
        let artist = current
            .as_ref()
            .map_or_else(String::new, |song| song.artist.clone());
        let surface = self.active_artwork_tint(cx).map_or(palette.dock, |tint| {
            palette
                .dock
                .blend(tint.opacity(if light { 0.14 } else { 0.22 }))
        });
        let mono = cx.theme().mono_font_family.clone();
        let muted = cx.theme().muted_foreground;
        let width = self.time_width(false);
        let time = move |seconds: f64, right: bool| {
            div()
                .w(px(width))
                .flex_shrink_0()
                .whitespace_nowrap()
                .when(right, |d| d.text_right())
                .font_family(mono.clone())
                .text_xs()
                .text_color(muted)
                .child(duration_label(seconds))
        };
        let favorite = current
            .as_ref()
            .map(|song| self.favorite_button("mini-favorite", song, cx));

        // Everything that reacts to a click keeps it from moving the window.
        let track = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .truncate()
                    .text_sm()
                    .line_height(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .line_height(px(16.))
                    .text_color(cx.theme().muted_foreground)
                    .child(artist),
            );
        // The icons at the sides line up with the text and the times.
        let expand = div().occlude().mt(px(-7.)).mr(px(-7.)).child(
            round_button(
                "mini-expand",
                Icon::new(IconName::Maximize),
                "Back to the full window",
            )
            .height(TOOL)
            .tooltip("Back to the full window · Ctrl+Shift+M")
            .on_click(cx.listener(|this, _, window, cx| this.leave_mini_player(window, cx))),
        );
        let controls = div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().w(px(TOOL)).ml(px(-8.)).occlude().children(favorite))
            .child(div().occlude().child(self.transport_controls(false, cx)))
            .child(div().mr(px(-7.)).occlude().child(self.mute_button(cx)));
        let position = div()
            .flex()
            .items_center()
            .gap_2()
            .child(time(self.position, false))
            .child(
                div().flex_1().occlude().child(
                    Slider::new(seek)
                        .quiet()
                        .accessibility_label("Playback position")
                        .disabled(disabled || self.duration <= 0.),
                ),
            )
            .child(time(self.duration, true));

        let content = div()
            .size_full()
            .p_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(cover_element(
                        current.as_ref().map(|song| song.shown_cover()),
                        COVER,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap_2()
                                    .child(track)
                                    .child(expand),
                            )
                            .child(controls),
                    ),
            )
            .child(position);

        let mini_focus = focus.clone();
        Self::playback_actions(div(), cx)
            .id("mini-player")
            .key_context("Player")
            .track_focus(focus)
            .size_full()
            .font_family(cx.theme().font_family.clone())
            .text_color(cx.theme().foreground)
            .bg(surface)
            .when(!cfg!(windows), |d| {
                d.border_1().border_color(palette.outline)
            })
            .window_control_area(WindowControlArea::Drag)
            .when(!cfg!(windows), |d| {
                d.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            })
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                this.wheel_volume(event, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveLeft, _, cx| {
                this.seek_to((this.position - 5.).max(0.));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MoveRight, _, cx| {
                this.seek_to((this.position + 5.).min(this.duration));
                cx.notify();
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if window.focused(cx).as_ref() != Some(&mini_focus) {
                    return;
                }
                if event.keystroke.key == "space" && !event.keystroke.modifiers.modified() {
                    this.toggle();
                    this.queue_changed();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_action(
                cx.listener(|this, _: &Escape, window, cx| this.leave_mini_player(window, cx)),
            )
            .child(content)
            .into_any_element()
    }
}
