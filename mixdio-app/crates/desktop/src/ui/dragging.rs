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

/// Compute sequential `(from, to)` single-item moves that relocate every index in sorted `selected`
/// as a contiguous block to `target`, preserving their relative order.
fn reorder_moves(selected: &[usize], target: usize) -> Vec<(usize, usize)> {
    let mut moves = Vec::new();
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut at_target = false;
    for &index in selected {
        if index < target {
            before.push(index);
        } else if index == target {
            at_target = true;
        } else {
            after.push(index);
        }
    }
    if !before.is_empty() {
        let dest = if at_target { target - 1 } else { target };
        for (step, &from) in before.iter().enumerate() {
            let current = from - step;
            if current != dest {
                moves.push((current, dest));
            }
        }
    }
    let start = if !before.is_empty() || at_target {
        target + 1
    } else {
        target
    };
    for (dest, &from) in (start..).zip(&after) {
        if from != dest {
            moves.push((from, dest));
        }
    }
    moves
}

impl MusicApp {
    /// Drop music on a place in the queue, or at its end.
    pub(in crate::ui) fn drop_on_queue(&mut self, drag: &Drag, at: Option<usize>) {
        match drag.target {
            Target::Track(
                _,
                Place {
                    queue_index: Some(from),
                    ..
                },
            ) => {
                // Already there, so this only changes its place.
                let to = at.unwrap_or(self.queue.len().saturating_sub(1));
                if from != to {
                    self.queue.move_to(from, to);
                    self.selection.clear_queued();
                    self.clear_undo_queue();
                    self.persist_queue();
                    self.queue_changed();
                }
            }
            Target::Selection if self.page == Page::Queue => {
                let mut selected: Vec<usize> = self
                    .rows
                    .iter()
                    .filter_map(|row| match row {
                        Row::Song {
                            queue_index: Some(index),
                            ..
                        } if self.selection.contains(row) => Some(*index),
                        _ => None,
                    })
                    .collect();
                selected.sort_unstable();
                selected.dedup();
                if selected.is_empty() || self.queue.is_empty() {
                    return;
                }
                let target = at
                    .unwrap_or(self.queue.len().saturating_sub(1))
                    .min(self.queue.len().saturating_sub(1));
                let moves = reorder_moves(&selected, target);
                if !moves.is_empty() {
                    for (from, to) in moves {
                        self.queue.move_to(from, to);
                    }
                    self.selection.clear_queued();
                    self.clear_undo_queue();
                    self.persist_queue();
                    self.queue_changed();
                }
            }
            _ => {
                self.enqueue(at, self.target_songs(&drag.target));
            }
        }
    }

    /// Drop music on a playlist, or on one of its entries.
    pub(in crate::ui) fn drop_on_playlist(
        &mut self,
        drag: &Drag,
        playlist: i64,
        entry: Option<i64>,
    ) {
        let mut order: Vec<i64> = self
            .snapshot
            .playlists
            .iter()
            .find(|p| p.id == playlist)
            .map(|playlist| playlist.entries.iter().map(|e| e.id).collect())
            .unwrap_or_default();
        let at = entry.and_then(|entry| order.iter().position(|id| *id == entry));
        match drag.target {
            Target::Track(
                _,
                Place {
                    playlist: Some((from, moved)),
                    ..
                },
            ) if from == playlist => {
                if let Some(at) = at {
                    let source = order.iter().position(|id| *id == moved);
                    if let Some(source) = source
                        && source != at
                    {
                        let by = at as isize - source as isize;
                        self.clear_undo_playlist(Some(playlist));
                        self.send_library(LibraryCommand::MoveEntry(playlist, moved, by));
                    }
                } else {
                    self.status = "Already in this playlist.".into();
                }
            }
            Target::Selection if self.page == Page::Playlist(playlist) => {
                if let Some(at) = at {
                    let selected_ids: std::collections::HashSet<i64> = self
                        .rows
                        .iter()
                        .filter_map(|row| match row {
                            Row::Song {
                                entry: Some(id), ..
                            } if self.selection.contains(row) => Some(*id),
                            _ => None,
                        })
                        .collect();
                    let selected_positions: Vec<usize> = order
                        .iter()
                        .enumerate()
                        .filter_map(|(pos, id)| selected_ids.contains(id).then_some(pos))
                        .collect();
                    let moves = reorder_moves(&selected_positions, at);
                    if !moves.is_empty() {
                        self.clear_undo_playlist(Some(playlist));
                        for (from_idx, to_idx) in moves {
                            let moved_id = order.remove(from_idx);
                            order.insert(to_idx, moved_id);
                            let delta = to_idx as isize - from_idx as isize;
                            self.send_library(LibraryCommand::MoveEntry(playlist, moved_id, delta));
                        }
                    }
                } else {
                    self.status = "Already in this playlist.".into();
                }
            }
            Target::Collection(Page::Playlist(from)) if from == playlist => {
                self.status = "Already in this playlist.".into();
            }
            _ => {
                let songs = self.target_songs(&drag.target);
                let Some(songs) = self.library_ids(&songs) else {
                    return;
                };
                match at {
                    Some(at) => {
                        self.clear_undo_playlist(Some(playlist));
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

#[cfg(test)]
mod tests {
    use super::reorder_moves;
    use core::prelude::v1::test;

    fn apply(len: usize, selected: &[usize], target: usize) -> Vec<usize> {
        let mut items: Vec<usize> = (0..len).collect();
        for (from, to) in reorder_moves(selected, target) {
            let item = items.remove(from);
            items.insert(to, item);
        }
        items
    }

    #[test]
    fn multi_item_reorder_preserves_order_in_all_directions() {
        // Move down.
        assert_eq!(apply(5, &[0, 1], 3), vec![2, 3, 0, 1, 4]);
        // Move up.
        assert_eq!(apply(5, &[3, 4], 1), vec![0, 3, 4, 1, 2]);
        // Straddling the target.
        assert_eq!(apply(5, &[0, 4], 2), vec![1, 2, 0, 4, 3]);
        // Dropping onto one of the selected items gathers them around it.
        assert_eq!(apply(5, &[0, 2, 4], 2), vec![1, 0, 2, 4, 3]);
        // Move to end.
        assert_eq!(apply(5, &[0, 2], 4), vec![1, 3, 4, 0, 2]);
        // Already at target is a no-op.
        assert_eq!(apply(5, &[2], 2), vec![0, 1, 2, 3, 4]);
    }
}
