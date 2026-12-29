// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Builds the app: its controls, its threads, and what they start with.

use super::super::*;

impl MusicApp {
    pub(in crate::ui) fn new(
        paths: AppPaths,
        requests: Option<mpsc::Receiver<crate::launch::Request>>,
        signal: Signal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| {
                if this.metadata_busy() {
                    this.status = "Finish saving your edits before closing.".into();
                    cx.notify();
                    false
                } else if this.closes_to_tray() {
                    crate::native::hide(window);
                    false
                } else if this.draft_dirty() {
                    this.open_overlay(Overlay::CloseUnsaved, window, cx);
                    false
                } else {
                    true
                }
            })
            .unwrap_or(true)
        });
        let (media, media_rx) = crate::media::open(window, &signal);
        let preferences = mixdio_core::library::saved_preferences(&paths.database);
        let library = service::spawn(paths.clone(), &signal);
        let audio = audio::spawn(&signal);
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search library, or try format:flac rate>=96000…")
        });
        let folder_path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Folder path, e.g. C:\\Music or /home/you/Music")
        });
        let relocate_path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("New folder path, e.g. C:\\Music or /home/you/Music")
        });
        let playlist_name = cx.new(|cx| InputState::new(window, cx).placeholder("Playlist name"));
        let smart_name = cx.new(|cx| InputState::new(window, cx).placeholder("Smart mix name"));
        let smart_query = cx.new(|cx| {
            InputState::new(window, cx).placeholder("e.g. hires:true format:flac rate>=96000")
        });
        let seek = cx.new(|_| SliderState::new().min(0.).max(100.).step(0.1));
        let volume = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(Preferences::default().volume * 100.)
        });
        let overlay_focus = cx.focus_handle();
        let lyrics_scroll = ListState::new(0, ListAlignment::Top, px(200.));
        let view = cx.entity().downgrade();
        lyrics_scroll.set_scroll_handler(move |_, _, cx| {
            let _ = view.update(cx, |this, cx| {
                this.lyric_follow = false;
                cx.notify();
            });
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let (folder_tx, folder_rx) = signal.channel();
        let (file_tx, file_rx) = signal.channel();
        let minimum_duration =
            cx.new(|cx| InputState::new(window, cx).placeholder("Minimum seconds"));
        let filter_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter this page"));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this, state, event, _, cx| {
                if matches!(event, InputEvent::Change)
                    && !matches!(
                        this.page,
                        Page::Metadata(_) | Page::BatchMetadata(_) | Page::LyricsEditor(_)
                    )
                {
                    let query = state.read(cx).value().to_string();
                    if query == this.query {
                        return;
                    }
                    if !query.trim().is_empty() && this.page != Page::Search {
                        this.remember_scroll();
                        if this.history.len() >= 100 {
                            this.history.remove(0);
                        }
                        this.history.push(this.page.clone());
                        this.future.clear();
                        this.page = Page::Search;
                        this.restore_scroll();
                        this.page_revision += 1;
                    }
                    this.selection.clear();
                    this.query = query;
                    this.table_scroll = UniformListScrollHandle::new();
                    this.gallery_scroll = UniformListScrollHandle::new();
                    this.rebuild();
                    cx.notify();
                }
            }),
            cx.subscribe_in(&filter_input, window, |this, state, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let filter = state.read(cx).value().to_string();
                    if filter != this.filter {
                        this.filter = filter;
                        this.table_scroll = UniformListScrollHandle::new();
                        this.gallery_scroll = UniformListScrollHandle::new();
                        this.rebuild();
                    }
                    cx.notify();
                }
            }),
            // Enter goes from typing to the results.
            cx.subscribe_in(&filter_input, window, Self::enter_results),
            cx.subscribe_in(&search, window, Self::enter_results),
            cx.observe_window_bounds(window, |this, window, _| {
                if let Some(placement) = window_state::Placement::of(window.window_bounds()) {
                    this.placement = Some(placement);
                }
            }),
            cx.observe_window_visibility(window, |this, _, window, cx| {
                this.resting = !window.is_visible();
                if this.resting {
                    this.rest(window, cx);
                } else {
                    cx.notify();
                }
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                if this.preferences.follow_system {
                    this.apply_theme(window, cx);
                    cx.notify();
                }
            }),
            cx.subscribe_in(&playlist_name, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.save_playlist(window, cx);
                } else if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&smart_name, window, Self::smart_mix_input),
            cx.subscribe_in(&smart_query, window, Self::smart_mix_input),
            cx.subscribe_in(&relocate_path, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_relocate_folder(window, cx);
                } else if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&seek, window, |this, _, event, _, cx| {
                match event {
                    SliderEvent::Change(SliderValue::Single(v)) => {
                        this.seeking = true;
                        this.position = this.duration * (*v as f64 / 100.);
                    }
                    SliderEvent::Release(SliderValue::Single(v)) => {
                        let position = this.duration * (*v as f64 / 100.);
                        this.seek_to(position);
                        this.seeking = false;
                    }
                    _ => {}
                }
                cx.notify();
            }),
            cx.subscribe_in(&volume, window, |this, _, event, _, cx| {
                match event {
                    SliderEvent::Change(SliderValue::Single(v)) => {
                        this.muted = false;
                        this.preferences.volume = *v / 100.;
                        this.send_audio(AudioCommand::Volume(*v / 100.));
                    }
                    SliderEvent::Release(SliderValue::Single(v)) => {
                        this.preferences.volume = *v / 100.;
                        this.muted = false;
                        this.save_preferences();
                    }
                    _ => {}
                }
                this.volume_moved(cx);
            }),
        ];
        Self::start_clock(signal.clone(), window, cx);
        #[cfg(any(windows, target_os = "linux"))]
        let output_devices = audio::output::list_output_devices();
        let mut app = Self {
            signal,
            panels: panels::Panels::new(cx),
            cells: panels::Cells::default(),
            backup_review: None,
            opening: opening::Opening::new(requests),
            main_window: window.window_handle(),
            mini: None,
            mini_placement: None,
            resting: false,
            #[cfg(windows)]
            tray: None,
            selection: Default::default(),
            typed: Default::default(),
            metadata: None,
            batch_editor: None,
            lyric_editor: None,
            file_tx,
            file_rx,
            picking_file: false,
            minimum_duration,
            sleep_timer: None,
            timer_finish_track: false,
            timer_fade: true,
            timer_label: String::new(),
            timer_gain: 1.,
            page_revision: 0,
            paths,
            library,
            audio,
            signal_path: None,
            #[cfg(any(windows, target_os = "linux"))]
            output_devices,
            settings_tab: SettingsTab::AudioOutput,
            rg_progress: None,
            folder_rx,
            folder_tx,
            picking_folder: false,
            snapshot: Arc::new(Snapshot::default()),
            snapshot_revision: 0,
            initialized: false,
            preferences,
            loaded: false,
            page: Page::Home,
            rows: Vec::new(),
            row_summary: Default::default(),
            artist_collections: Vec::new(),
            show_artist_albums: true,
            gallery_columns: 4,
            page_scroll: ScrollHandle::new(),
            saved_scroll: Vec::new(),
            home_scroll: Default::default(),
            overlay_focus,
            overlay_return_focus: None,
            overlay_scroll: ScrollHandle::new(),
            table_scroll: UniformListScrollHandle::new(),
            gallery_scroll: UniformListScrollHandle::new(),
            query: String::new(),
            search,
            filter: String::new(),
            filter_input,
            filter_open: false,
            playlist_name,
            smart_name,
            smart_query,
            folder_path,
            relocate_path,
            seek,
            volume,
            focus,
            _subscriptions: subscriptions,
            queue: Queue::default(),
            generation: 0,
            prepared_next: None,
            audio_edit_pending: false,
            next_token: 0,
            may_skip: 0,
            sound: audio_settings::Controls::new(window, cx),
            is_playing: false,
            loading: false,
            ended: false,
            position: 0.,
            duration: 0.,
            seeking: false,
            scanning: false,
            status: "Loading your library…".into(),
            status_seen: (String::new(), Instant::now()),
            status_error: None,
            library_failed: None,
            warnings: Vec::new(),
            metadata_error: None,
            lyric_error: None,
            overlay: None,
            history: Vec::new(),
            future: Vec::new(),
            window_title: String::new(),
            placement: None,
            saved_at: Instant::now(),
            painted_position: 0.,
            preferences_changed: None,
            muted: false,
            immersive: false,
            right_drawer: None,
            drawer_content: RightDrawer::Queue,
            drawer_motion: motion::Presence::new(motion::SLIDE),
            sidebar_motion: motion::Presence::new(motion::SLIDE),
            sidebar_scroll: ScrollHandle::new(),
            shade: motion::Presence::new(motion::FADE),
            notice_motion: motion::Presence::new(motion::FADE),
            notice_text: String::new(),
            artwork: Default::default(),
            glow: Default::default(),
            lyric_step: None,
            drawer_scroll: ScrollHandle::new(),
            drawer_line: None,
            drawer_queue_scroll: UniformListScrollHandle::new(),
            drawer_position: None,
            tracker: Default::default(),
            listening_period: Default::default(),
            listening_report: None,
            checkup: None,
            undo: None,
            cover_palette_cache: std::collections::HashMap::new(),
            playing_tint: None,
            dock_color: Default::default(),
            lyrics_scroll,
            lyric_plain_lines: Arc::new(Vec::new()),
            lyrics_source: None,
            lyrics_awaited: false,
            lyric_follow: true,
            lyric_tools: false,
            lyric_index: None,
            lyric_lines: Arc::new(Vec::new()),
            media,
            media_rx,
            media_revision: None,
        };
        app.apply_theme(window, cx);
        app
    }

    fn enter_results(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) {
            self.selection.clear();
            self.move_cursor(1, 0, false, window, cx);
        }
    }
}
