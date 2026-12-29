// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Navigation, folder selection, and playlist naming actions.

use super::*;

impl MusicApp {
    /// Switch between the sidebar with names and the one with icons only.
    pub(in crate::ui) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.preferences.compact_sidebar = !self.preferences.compact_sidebar;
        self.save_preferences_soon();
        cx.notify();
    }

    pub(in crate::ui) fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        self.library.cancel.store(false, Ordering::Relaxed);
        self.scanning = true;
        self.send_library(LibraryCommand::Scan);
    }

    pub(in crate::ui) fn pick_folder(&mut self) {
        if self.picking_folder || self.scanning {
            return;
        }
        self.picking_folder = true;
        let tx = self.folder_tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(
                rfd::FileDialog::new()
                    .set_title("Choose a music folder")
                    .pick_folder(),
            );
        });
    }

    pub(in crate::ui) fn navigate(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page == page
            && matches!(
                page,
                Page::Metadata(_) | Page::BatchMetadata(_) | Page::LyricsEditor(_)
            )
        {
            return;
        }
        if matches!(
            self.page,
            Page::Metadata(_) | Page::BatchMetadata(_) | Page::LyricsEditor(_)
        ) && self.page != page
            && (self.draft_dirty() || self.metadata_busy())
        {
            if !self.metadata_busy() {
                self.open_overlay(Overlay::DiscardEdits(page, false), window, cx);
                cx.notify();
            }
            return;
        }
        // Music opened from outside the library, or removed since, has no page of its own.
        if !self.page_has_music(&page) {
            self.status = format!("{} is not in your library.", self.page_title(&page));
            cx.notify();
            return;
        }
        if self.page != page {
            if self.history.len() >= 100 {
                self.history.remove(0);
            }
            self.history.push(self.page.clone());
            self.future.clear();
        }
        self.show_page(page, false, window, cx);
    }

    /// Return to a page left with Back.
    pub(in crate::ui) fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Unsaved edits are dealt with by whatever leads away from them.
        if self.draft_dirty() || self.metadata_busy() {
            return;
        }
        while let Some(page) = self.future.pop() {
            if self.page_exists(&page) {
                self.history.push(self.page.clone());
                self.show_page(page, true, window, cx);
                return;
            }
        }
    }

    /// Choose the playing track in the current list, or else on its album.
    pub(in crate::ui) fn find_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(playing) = self.queue.current().map(|song| song.id) else {
            return;
        };
        if self.immersive {
            self.fullscreen(window, cx);
        }
        let listed = self
            .listed()
            .iter()
            .any(|row| matches!(row, Row::Song { song, .. } if song.id == playing));
        if listed {
            window.focus(&self.focus, cx);
            self.choose_song(playing, cx);
        } else if playing < 0 {
            // A file that is not in the library has no album.
            self.navigate(Page::Queue, window, cx);
            self.choose_song(playing, cx);
        } else {
            self.show_current(window, cx);
        }
    }

    /// Show an album with the playing track chosen.
    pub(in crate::ui) fn show_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(song) = self.queue.current().cloned() else {
            return;
        };
        let page = Page::Album(song.album.clone(), song.album_artist.clone());
        self.navigate(page, window, cx);
        self.choose_song(song.id, cx);
    }

    /// Albums and artists exist only through their tracks. Other pages may be empty.
    fn page_has_music(&self, page: &Page) -> bool {
        let mut songs = self.snapshot.songs.iter();
        match page {
            Page::Album(album, artist) => {
                songs.any(|song| song.album == *album && song.album_artist == *artist)
            }
            Page::Artist(artist) => songs.any(|song| song.has_artist(artist)),
            _ => true,
        }
    }

    fn page_exists(&self, page: &Page) -> bool {
        match page {
            Page::Playlist(id) => self.snapshot.playlists.iter().any(|p| p.id == *id),
            Page::SmartPlaylist(id) => {
                mixdio_core::smart::all_smart_playlists(&self.preferences.smart_playlists)
                    .iter()
                    .any(|p| p.id == *id)
            }
            _ => true,
        }
    }

    /// Show what matches a search, on a page of its own.
    pub(in crate::ui) fn search_for(&mut self, query: String, cx: &mut Context<Self>) {
        if query == self.query {
            return;
        }
        if !query.trim().is_empty() && self.page != Page::Search {
            self.remember_scroll();
            if self.history.len() >= 100 {
                self.history.remove(0);
            }
            self.history.push(self.page.clone());
            self.future.clear();
            self.page = Page::Search;
            self.restore_scroll();
            self.page_revision += 1;
        }
        self.selection.clear();
        self.query = query;
        self.table_scroll = UniformListScrollHandle::new();
        self.gallery_scroll = UniformListScrollHandle::new();
        self.rebuild();
        cx.notify();
    }

    /// Leave one thing at a time, from what lies on top to what lies below.
    pub(in crate::ui) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let searching = self.search.focus_handle(cx).is_focused(window);
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        } else if self.immersive {
            self.fullscreen(window, cx);
        } else if searching && !self.query.is_empty() {
            // A mistyped search is cleared, to type another.
            self.search
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.search_for(String::new(), cx);
        } else if searching && self.page == Page::Search && !self.history.is_empty() {
            self.go_back(window, cx);
        } else if self.filter_open {
            self.close_filter(window, cx);
        } else if window.focused(cx).as_ref() != Some(&self.focus) {
            // Leave a field or button before anything closes.
            window.focus(&self.focus, cx);
        } else if self.selection.choosing || self.selection.len() > 0 {
            self.selection.clear();
        } else if self.right_drawer.is_some() {
            self.right_drawer = None;
        }
    }

    pub(in crate::ui) fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.page,
            Page::Metadata(_) | Page::BatchMetadata(_) | Page::LyricsEditor(_)
        ) && (self.draft_dirty() || self.metadata_busy())
        {
            if !self.metadata_busy()
                && let Some(page) = self.history.iter().rev().find(|p| self.page_exists(p))
            {
                self.open_overlay(Overlay::DiscardEdits(page.clone(), true), window, cx);
                cx.notify();
            }
            return;
        }
        while let Some(page) = self.history.pop() {
            if self.page_exists(&page) {
                self.future.push(self.page.clone());
                self.show_page(page, true, window, cx);
                return;
            }
        }
    }

    /// Returning to a page also brings back the filter it had.
    fn show_page(
        &mut self,
        page: Page,
        returning: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remember_scroll();
        if self.immersive {
            self.fullscreen(window, cx);
        }
        window.focus(&self.focus, cx);
        let metadata_id = if let Page::Metadata(id) = &page {
            Some(*id)
        } else {
            None
        };
        self.selection.clear();
        self.metadata = None;
        self.batch_editor = None;
        self.lyric_editor = None;
        self.metadata_error = None;
        self.lyric_error = None;
        if let Page::BatchMetadata(ids) = &page {
            self.open_batch_editor(ids, window, cx);
        }
        self.page = page;
        self.page_revision += 1;
        self.refresh_report();
        if let Page::LyricsEditor(id) = self.page {
            self.send_library(LibraryCommand::ReadLyrics(id));
        }
        if let Some(id) = metadata_id {
            self.send_library(LibraryCommand::ReadMetadata(id));
        }
        self.show_artist_albums = true;
        self.restore_scroll();
        if !returning && !self.filter.is_empty() {
            self.filter.clear();
            self.filter_open = false;
            self.table_scroll = UniformListScrollHandle::new();
            self.gallery_scroll = UniformListScrollHandle::new();
        }
        let filter = self.filter.clone();
        self.filter_input
            .update(cx, |input, cx| input.set_value(filter, window, cx));
        self.close_overlay(window, cx);
        self.search.update(cx, |input, cx| {
            input.set_value(self.query.clone(), window, cx)
        });
        self.playlist_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        window.focus(&self.focus, cx);
        self.rebuild();
        cx.notify();
    }

    pub(in crate::ui) fn submit_relocate_folder(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.scanning {
            return;
        }
        let Some(Overlay::RelocateFolder(old)) = self.overlay.clone() else {
            return;
        };
        let path = self.relocate_path.read(cx).value().trim().to_owned();
        if path.is_empty() {
            return;
        }
        self.library.cancel.store(false, Ordering::Relaxed);
        self.scanning = true;
        self.send_library(LibraryCommand::RelocateAndScan(old, PathBuf::from(path)));
        self.close_overlay(window, cx);
        cx.notify();
    }

    pub(in crate::ui) fn save_playlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.playlist_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        if let Some(Overlay::AddToPlaylist(songs)) = self.overlay.clone() {
            let known = self
                .snapshot
                .playlists
                .iter()
                .find(|playlist| playlist.name.to_lowercase() == name.to_lowercase());
            if let Some(id) = known.map(|playlist| playlist.id) {
                self.add_to_playlist(id, songs);
            } else {
                self.status = format!("Added {} to {name}.", count_label(songs.len(), "track"));
                self.send_library(LibraryCommand::CreatePlaylistWith {
                    name,
                    songs,
                    cover: None,
                });
            }
        } else if let Some(Overlay::RenamePlaylist(id)) = self.overlay {
            self.send_library(LibraryCommand::RenamePlaylist(id, name));
        } else if matches!(self.overlay, Some(Overlay::SaveQueue)) {
            let Some(songs) = self.library_ids(&self.queue.ordered()) else {
                return;
            };
            self.status = format!("Saved the queue as {name}.");
            self.send_library(LibraryCommand::CreatePlaylistWith {
                name,
                songs,
                cover: None,
            });
        } else {
            self.status = format!("Created {name}.");
            self.send_library(LibraryCommand::CreatePlaylist(name));
        }
        self.playlist_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.close_overlay(window, cx);
        cx.notify();
    }

    pub(in crate::ui) fn new_playlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.playlist_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.open_overlay(Overlay::CreatePlaylist, window, cx);
    }

    /// Name the playing track in the title bar and the task switcher.
    pub(in crate::ui) fn sync_window_title(&mut self, window: &mut Window) {
        let title = match self.queue.current() {
            Some(song) if self.is_playing => {
                format!("{} — {} · Mixdio", song.title, song.artist)
            }
            _ => format!("Mixdio · v{}", env!("CARGO_PKG_VERSION")),
        };
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
    }

    pub(in crate::ui) fn title(&self) -> String {
        self.page_title(&self.page)
    }

    pub(in crate::ui) fn page_title(&self, page: &Page) -> String {
        match page {
            Page::LyricsEditor(_) => "Edit local lyrics".into(),
            Page::Metadata(_) => "Edit tags".into(),
            Page::BatchMetadata(_) => "Edit tags together".into(),
            Page::RecentlyPlayed => "Recently played".into(),
            Page::Home => "Home".into(),
            Page::Library => "Songs".into(),
            Page::Albums => "Albums".into(),
            Page::Artists => "Artists".into(),
            Page::Genres => "Genres".into(),
            Page::Genre(genre) => genre.clone(),
            Page::Playlists => "Playlists".into(),
            Page::SmartPlaylist(id) => {
                mixdio_core::smart::all_smart_playlists(&self.preferences.smart_playlists)
                    .into_iter()
                    .find(|p| p.id == *id)
                    .map(|p| p.name)
                    .unwrap_or_else(|| "Smart mix".into())
            }
            Page::Search => "Search your library".into(),
            Page::Settings => "Settings".into(),
            Page::Lyrics => "Lyrics".into(),
            Page::Favorites => "Favorites".into(),
            Page::Recent => "Recently added".into(),
            Page::MostPlayed => "Most played".into(),
            Page::Album(album, _) => album.clone(),
            Page::Artist(artist) => artist.clone(),
            Page::Playlist(id) => self
                .snapshot
                .playlists
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            Page::Queue => "Up next".into(),
            Page::FolderBrowser => "Folders".into(),
            Page::Folder(path) => path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            Page::Folders => "Music folders".into(),
            Page::Listening => "Listening".into(),
            Page::CheckUp => "Library check-up".into(),
            Page::Issue(issue) => issue.title().into(),
        }
    }
}
