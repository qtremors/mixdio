// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Dragging music, and dropping it on a playlist or the queue.

use super::*;

/// Music on its way to a playlist or the queue.
#[derive(Clone)]
pub(super) struct Drag {
    pub target: Target,
    pub title: SharedString,
    pub count: usize,
}

impl Drag {
    pub fn preview(&self, grabbed: Point<Pixels>, _: &mut Window, cx: &mut App) -> Entity<Preview> {
        cx.new(|_| Preview {
            title: self.title.clone(),
            count: self.count,
            grabbed,
        })
    }
}

/// Follows the pointer while dragging.
pub(super) struct Preview {
    title: SharedString,
    count: usize,
    /// Where the entry was grabbed. The preview is placed as if it were the whole entry.
    grabbed: Point<Pixels>,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = div()
            .max_w(px(280.))
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .text_sm()
            .flex()
            .items_center()
            .gap_2()
            .child(Icon::new(IconName::Music).size_4())
            .child(div().min_w_0().truncate().child(self.title.clone()))
            .when(self.count > 1, |d| {
                d.child(
                    div()
                        .px_2()
                        .rounded_full()
                        .bg(cx.theme().primary)
                        .text_color(cx.theme().primary_foreground)
                        .text_xs()
                        .child(self.count.to_string()),
                )
            });
        div()
            .font_family(cx.theme().font_family.clone())
            .pl(self.grabbed.x + px(14.))
            .pt(self.grabbed.y + px(10.))
            .flex()
            .child(label)
    }
}

impl MusicApp {
    /// Drop music on a place in the queue, or at its end.
    pub(in crate::ui) fn drop_on_queue(&mut self, drag: &Drag, at: Option<usize>) {
        if let Target::Track(
            _,
            Place {
                queue_index: Some(from),
                ..
            },
        ) = drag.target
        {
            // Already there, so this only changes its place.
            let to = at.unwrap_or(self.queue.len().saturating_sub(1));
            if from != to {
                self.queue.move_to(from, to);
                self.persist_queue();
                self.queue_changed();
            }
        } else {
            self.enqueue(at, self.target_songs(&drag.target));
        }
    }

    /// Drop music on a playlist, or on one of its entries.
    pub(in crate::ui) fn drop_on_playlist(
        &mut self,
        drag: &Drag,
        playlist: i64,
        entry: Option<i64>,
    ) {
        let entries = |id: i64| {
            let playlist = self.snapshot.playlists.iter().find(|p| p.id == id);
            playlist.map_or(&[][..], |playlist| &playlist.entries[..])
        };
        let at = entry.and_then(|entry| entries(playlist).iter().position(|e| e.id == entry));
        match drag.target {
            Target::Track(
                _,
                Place {
                    playlist: Some((from, moved)),
                    ..
                },
            ) if from == playlist && at.is_some() => {
                let source = entries(playlist).iter().position(|e| e.id == moved);
                if let (Some(source), Some(at)) = (source, at)
                    && source != at
                {
                    let by = at as isize - source as isize;
                    self.send_library(LibraryCommand::MoveEntry(playlist, moved, by));
                }
            }
            _ => {
                let songs = self.target_songs(&drag.target);
                let Some(songs) = self.library_ids(&songs) else {
                    return;
                };
                match at {
                    Some(at) => {
                        for (offset, song) in songs.into_iter().enumerate() {
                            self.send_library(LibraryCommand::InsertEntry {
                                playlist,
                                song,
                                index: at + offset,
                            });
                        }
                    }
                    None => self.add_to_playlist(playlist, songs),
                }
            }
        }
    }
}
