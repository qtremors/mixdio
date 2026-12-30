// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Regions of the window that repaint on their own. All state lives in [`MusicApp`]; a panel only
//! decides when its part is drawn again. Pointing at a sidebar link therefore redraws the sidebar,
//! and a moving seek bar redraws the dock, while everything else reuses the previous frame. In a list
//! of music every row and cover is a region too, because a region that redraws takes everything
//! inside it along.

use super::*;
use std::{collections::HashMap, ops::Range};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Region {
    Sidebar,
    Page,
    Drawer,
    Dock,
    Fullscreen,
}

pub(super) struct Panel {
    region: Region,
    app: WeakEntity<MusicApp>,
    _subscription: Subscription,
}

impl Panel {
    fn new(region: Region, app: &Entity<MusicApp>, cx: &mut Context<Self>) -> Self {
        Self {
            region,
            app: app.downgrade(),
            _subscription: cx.observe(app, |_, _, cx| cx.notify()),
        }
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        covers::begin_frame(cx.entity_id(), cx);
        let region = self.region;
        self.app
            .update(cx, |app, cx| match region {
                Region::Sidebar => app.render_sidebar(window, cx),
                Region::Page => app.render_page(window, cx),
                Region::Drawer => app.render_right_drawer(cx),
                Region::Dock => app.render_dock(window, cx),
                Region::Fullscreen => app.render_fullscreen(window, cx),
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// Which part of a page a cell shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Spot {
    /// An entry of the current list.
    Entry(usize),
    /// A card on a shelf of Home, by the number of the shelf and its own.
    Shelf(usize, usize),
}

/// One entry of the current list, or one card on Home.
struct Cell {
    spot: Spot,
    /// Width of a cover, or nothing for a table row.
    width: Option<f32>,
    app: WeakEntity<MusicApp>,
    _subscription: Subscription,
}

impl Render for Cell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        covers::begin_frame(cx.entity_id(), cx);
        let (spot, width) = (self.spot, self.width);
        self.app
            .update(cx, |app, cx| match (spot, width) {
                (Spot::Entry(index), Some(width)) => app.render_card(index, width, window, cx),
                (Spot::Entry(index), None) => app.render_row(index, window, cx),
                (Spot::Shelf(shelf, item), width) => {
                    app.render_shelf_card(shelf, item, width.unwrap_or_default(), window, cx)
                }
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// Regions for the entries on screen, kept while they stay there.
#[derive(Default)]
pub(super) struct Cells {
    cells: HashMap<Spot, Entity<Cell>>,
    page: usize,
}

/// Show a region, reusing its last frame when nothing in it changed. Reused frames are missing
/// from what screen readers see, so everything is drawn while one is listening.
pub(super) fn show<V: Render>(
    region: &Entity<V>,
    style: StyleRefinement,
    window: &Window,
) -> AnyElement {
    if window.is_a11y_active() {
        show_anew(region, style)
    } else {
        region.clone().cached(style).into_any_element()
    }
}

/// Show a region that draws with every frame. Regions inside it can still be reused, which they
/// cannot inside one from [`show`]. Scrolling it leaves the regions beside it alone.
pub(super) fn show_anew<V: Render>(region: &Entity<V>, style: StyleRefinement) -> AnyElement {
    let mut holder = div();
    *holder.style() = style;
    holder.child(region.clone()).into_any_element()
}

pub(super) struct Panels {
    pub sidebar: Entity<Panel>,
    pub page: Entity<Panel>,
    pub drawer: Entity<Panel>,
    pub dock: Entity<Panel>,
    pub fullscreen: Entity<Panel>,
}

impl Panels {
    pub fn new(cx: &mut Context<MusicApp>) -> Self {
        let app = cx.entity();
        let mut panel = |region| cx.new(|cx| Panel::new(region, &app, cx));
        Self {
            sidebar: panel(Region::Sidebar),
            page: panel(Region::Page),
            drawer: panel(Region::Drawer),
            dock: panel(Region::Dock),
            fullscreen: panel(Region::Fullscreen),
        }
    }

    /// Let go of artwork held for regions that are not on screen.
    pub fn hide(&self, regions: &[&Entity<Panel>], cx: &mut App) {
        for region in regions {
            covers::end_frames(region.entity_id(), cx);
        }
    }
}

impl MusicApp {
    /// Give back the memory of artwork while the window is minimized or hidden.
    pub(in crate::ui) fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panels = &self.panels;
        let all = [
            &panels.sidebar,
            &panels.page,
            &panels.drawer,
            &panels.dock,
            &panels.fullscreen,
        ];
        panels.hide(&all, cx);
        self.clear_cells(cx);
        covers::end_frames(cx.entity_id(), cx);
        covers::release_idle(window, self.mini.as_ref().map(|mini| mini.window), cx);
        // The last frame still refers to that artwork, so it must not be shown again.
        cx.notify();
    }

    /// Redraw only what shows the playback position.
    pub(in crate::ui) fn position_moved(&self, lyrics: bool, cx: &mut Context<Self>) {
        self.mini_moved(cx);
        if self.resting {
            return;
        }
        let mut repaint = |panel: &Entity<Panel>| panel.update(cx, |_, cx| cx.notify());
        if self.immersive {
            repaint(&self.panels.fullscreen);
            return;
        }
        repaint(&self.panels.dock);
        if lyrics && self.page == Page::Lyrics {
            repaint(&self.panels.page);
        }
        if lyrics && self.right_drawer == Some(RightDrawer::Lyrics) {
            repaint(&self.panels.drawer);
        }
    }

    /// Redraw what shows the volume, and let the rest of the app know.
    pub(in crate::ui) fn volume_moved(&self, cx: &mut Context<Self>) {
        self.position_moved(false, cx);
        self.signal.raise();
    }

    /// Whether what the current page lists is made of regions of their own.
    pub(in crate::ui) fn page_has_cells(&self) -> bool {
        let shelves = self.page == Page::Home && !self.snapshot.songs.is_empty();
        shelves
            || self.page != Page::Lyrics && self.view_kind().is_some() && !self.listed().is_empty()
    }

    /// A part of the page as its own region.
    pub(in crate::ui) fn cell(
        &mut self,
        spot: Spot,
        width: Option<f32>,
        height: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.cells.page != self.page_revision {
            self.clear_cells(cx);
            self.cells.page = self.page_revision;
        }
        let app = cx.entity();
        let cell = self
            .cells
            .cells
            .entry(spot)
            .or_insert_with(|| {
                cx.new(|cx| Cell {
                    spot,
                    width,
                    app: app.downgrade(),
                    _subscription: cx.observe(&app, |_, _, cx| cx.notify()),
                })
            })
            .clone();
        if cell.read(cx).width != width {
            cell.update(cx, |cell, cx| {
                cell.width = width;
                cx.notify();
            });
        }
        let style = StyleRefinement::default().h(px(height)).flex_shrink_0();
        let style = match width {
            Some(width) => style.w(px(width)),
            None => style.w_full(),
        };
        show(&cell, style, window)
    }

    /// Forget entries that scrolled away. The first one stays, because lists measure it.
    pub(in crate::ui) fn keep_cells(&mut self, shown: Range<usize>, cx: &mut App) {
        if shown.len() < 2 {
            return;
        }
        self.keep_cells_if(
            |spot| matches!(spot, Spot::Entry(index) if index == 0 || shown.contains(&index)),
            cx,
        );
    }

    pub(in crate::ui) fn keep_cells_if(&mut self, shown: impl Fn(Spot) -> bool, cx: &mut App) {
        let mut scrolled_away = false;
        self.cells.cells.retain(|spot, cell| {
            let keep = shown(*spot);
            if !keep {
                covers::end_frames(cell.entity_id(), cx);
                scrolled_away = true;
            }
            keep
        });
        if scrolled_away {
            // Their artwork may be too much to keep.
            self.signal.raise();
        }
    }

    pub(in crate::ui) fn clear_cells(&mut self, cx: &mut App) {
        for cell in self.cells.cells.values() {
            covers::end_frames(cell.entity_id(), cx);
        }
        self.cells = Cells::default();
    }
}
