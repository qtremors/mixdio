// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! What can be done with the keyboard, and the keys for it.

use gpui_kit::*;

actions!(
    mixdio,
    [
        TogglePlayback,
        NextTrack,
        PreviousTrack,
        FocusSearch,
        FilterPage,
        MoveUp,
        MoveDown,
        MoveLeft,
        MoveRight,
        ExtendUp,
        ExtendDown,
        SelectAll,
        ToggleShuffle,
        CycleRepeat,
        FavoriteCurrent,
        NewPlaylist,
        OpenSettings,
        Forward,
        VolumeUp,
        VolumeDown,
        Mute,
        SeekForward,
        SeekBackward,
        ShowQueue,
        ShowLyrics,
        Fullscreen,
        MiniPlayerMode,
        ToggleSidebar,
        Back,
        Escape,
        PageUp,
        PageDown,
        ScrollTop,
        ScrollBottom,
        ActivateCollection,
        OpenMenu,
        SaveDraft,
        FindCurrent,
        ShowShortcuts,
        Undo
    ]
);

/// Keys that would type something in a field, or move through a menu.
const LISTS: &str = "Player && !Input && !PopupMenu && !Slider";
/// Keys that also work while typing.
const ANYWHERE: &str = "Player && !PopupMenu";
/// A cover that has the focus.
const CARD: &str = "CollectionCard";
/// A dialog over the page.
const DIALOG: &str = "PlayerModal && !PopupMenu";

pub(super) fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", ActivateCollection, Some(CARD)),
        KeyBinding::new("space", ActivateCollection, Some(CARD)),
        KeyBinding::new("ctrl-k", FocusSearch, Some(ANYWHERE)),
        KeyBinding::new("ctrl-f", FilterPage, Some(ANYWHERE)),
        KeyBinding::new("ctrl-shift-m", MiniPlayerMode, Some(ANYWHERE)),
        KeyBinding::new("ctrl-b", ToggleSidebar, Some(ANYWHERE)),
        KeyBinding::new("f11", Fullscreen, Some(ANYWHERE)),
        KeyBinding::new("escape", Escape, Some(ANYWHERE)),
        KeyBinding::new("f1", ShowShortcuts, Some(ANYWHERE)),
        KeyBinding::new("escape", Escape, Some(DIALOG)),
        KeyBinding::new("ctrl-s", SaveDraft, Some(ANYWHERE)),
        KeyBinding::new("menu", OpenMenu, Some(LISTS)),
        KeyBinding::new("shift-f10", OpenMenu, Some(LISTS)),
        KeyBinding::new("ctrl-right", NextTrack, Some(LISTS)),
        KeyBinding::new("ctrl-left", PreviousTrack, Some(LISTS)),
        KeyBinding::new("/", FocusSearch, Some(LISTS)),
        KeyBinding::new("shift-right", SeekForward, Some(LISTS)),
        KeyBinding::new("shift-left", SeekBackward, Some(LISTS)),
        KeyBinding::new("up", MoveUp, Some(LISTS)),
        KeyBinding::new("down", MoveDown, Some(LISTS)),
        KeyBinding::new("left", MoveLeft, Some(LISTS)),
        KeyBinding::new("right", MoveRight, Some(LISTS)),
        KeyBinding::new("shift-up", ExtendUp, Some(LISTS)),
        KeyBinding::new("shift-down", ExtendDown, Some(LISTS)),
        KeyBinding::new("ctrl-up", VolumeUp, Some(LISTS)),
        KeyBinding::new("ctrl-down", VolumeDown, Some(LISTS)),
        KeyBinding::new("ctrl-a", SelectAll, Some(LISTS)),
        KeyBinding::new("ctrl-s", ToggleShuffle, Some(LISTS)),
        KeyBinding::new("ctrl-r", CycleRepeat, Some(ANYWHERE)),
        KeyBinding::new("ctrl-d", FavoriteCurrent, Some(ANYWHERE)),
        KeyBinding::new("ctrl-n", NewPlaylist, Some(ANYWHERE)),
        KeyBinding::new("ctrl-,", OpenSettings, Some(ANYWHERE)),
        KeyBinding::new("alt-right", Forward, Some(ANYWHERE)),
        KeyBinding::new("ctrl-m", Mute, Some(ANYWHERE)),
        KeyBinding::new("ctrl-q", ShowQueue, Some(ANYWHERE)),
        KeyBinding::new("ctrl-j", FindCurrent, Some(ANYWHERE)),
        KeyBinding::new("ctrl-l", ShowLyrics, Some(ANYWHERE)),
        KeyBinding::new("alt-left", Back, Some(ANYWHERE)),
        KeyBinding::new("pageup", PageUp, Some(LISTS)),
        KeyBinding::new("pagedown", PageDown, Some(LISTS)),
        KeyBinding::new("home", ScrollTop, Some(LISTS)),
        KeyBinding::new("end", ScrollBottom, Some(LISTS)),
        KeyBinding::new("ctrl-z", Undo, Some(LISTS)),
        KeyBinding::new("?", ShowShortcuts, Some(LISTS)),
        KeyBinding::new("shift-/", ShowShortcuts, Some(LISTS)),
    ]);
}
