// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What is being edited and not saved yet, in whichever editor is open.

use super::*;

impl MusicApp {
    pub(in crate::ui) fn draft_dirty(&self) -> bool {
        self.metadata.as_ref().is_some_and(|editor| editor.dirty)
            || self
                .lyric_editor
                .as_ref()
                .is_some_and(|editor| editor.dirty)
            || self.batch_editor.as_ref().is_some_and(batch::Editor::dirty)
    }

    /// Whether an editor is saving, and must not be left or changed.
    pub(in crate::ui) fn metadata_busy(&self) -> bool {
        self.metadata.as_ref().is_some_and(|editor| editor.saving)
            || self
                .lyric_editor
                .as_ref()
                .is_some_and(|editor| editor.saving)
    }

    /// Save what the open editor holds. Returns whether there is one.
    pub(in crate::ui) fn save_draft(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match self.page {
            Page::Metadata(_) => self.save_metadata(cx),
            Page::BatchMetadata(_) => self.save_batch(window, cx),
            Page::LyricsEditor(_) => self.save_lyrics(cx),
            _ => return false,
        }
        true
    }

    /// Read the file again, and forget what was changed.
    pub(in crate::ui) fn revert_draft(&mut self, cx: &mut Context<Self>) {
        if self.metadata_busy() {
            return;
        }
        // What was typed stays until the file has been read.
        match self.page {
            Page::Metadata(id) => {
                if let Some(editor) = &mut self.metadata {
                    editor.reverting = true;
                }
                self.send_library(LibraryCommand::ReadMetadata(id));
            }
            Page::LyricsEditor(id) => {
                if let Some(editor) = &mut self.lyric_editor {
                    editor.reverting = true;
                }
                self.send_library(LibraryCommand::ReadLyrics(id));
            }
            _ => {}
        }
        cx.notify();
    }

    /// Close every editor without saving.
    pub(in crate::ui) fn forget_drafts(&mut self) {
        self.metadata = None;
        self.lyric_editor = None;
        self.batch_editor = None;
    }
}
