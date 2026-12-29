// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Desktop composition: a full-height sidebar, the page, an optional side panel, and a dock that
//! floats over the page.

mod cards;
mod checkup;
pub(super) mod controls;
mod dock;
mod drawer;
mod filters;
mod folders;
mod fullscreen;
mod header;
mod home;
mod library;
mod listening;
mod lyrics;
mod metadata;
mod notice;
mod overlays;
mod page_actions;
mod player;
mod rows;
pub(super) mod scroll_area;
mod selection_bar;
mod settings;
mod sidebar;
mod smart_mix;
mod toolbar;
mod unavailable;
mod view_options;
mod window;
mod work;

pub(super) use unavailable::LibraryFailure;

use super::{
    panels::{show, show_anew},
    *,
};

impl MusicApp {
    pub(in crate::ui) fn render_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let header = self.render_header(window, cx);
        let content = self.render_content(window, cx);
        let content = motion::unveil(
            div().flex_1().min_h_0().flex().flex_col().child(content),
            ("page-enter", self.page_revision),
            cx.theme().background,
            self.preferences.reduce_motion,
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .child(header)
            .child(content)
            .into_any_element()
    }

    /// The window without fullscreen: the sidebar, then the page and side panel with the dock
    /// floating over both.
    pub(super) fn render_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let side = |width: f32| {
            StyleRefinement::default()
                .w(px(width))
                .h_full()
                .flex_shrink_0()
        };
        // A list is drawn anew with each frame, so that its entries can be reused one by one.
        let style = StyleRefinement::default().flex_1().min_w_0().h_full();
        let page = if self.page_has_cells() {
            show_anew(&self.panels.page, style)
        } else {
            self.clear_cells(cx);
            show(&self.panels.page, style, window)
        };
        // The page takes its new width at once, and only the side panel and the dock move.
        let open = self.right_drawer.is_some();
        let shown = self
            .drawer_motion
            .follow(open, self.preferences.reduce_motion, window);
        if shown == 0. || self.drawer_content != RightDrawer::Queue {
            // Reopening the panel starts at the playing track.
            self.drawer_position = None;
        }
        let (dock_right, dock_width) = self.dock_between(shown, window);
        let notice = self.render_notice(window, cx);
        let dock = StyleRefinement::default()
            .w(px(dock_width))
            .h(px(columns::DOCK_SPACE));
        // The page moves over at once here too, while the sidebar grows or shrinks beside it.
        let sidebar = self.sidebar_width(window);
        let named = self.sidebar_motion.follow(
            sidebar == columns::SIDEBAR_WIDTH,
            self.preferences.reduce_motion || !self.initialized,
            window,
        );
        let sidebar_shown =
            columns::RAIL_WIDTH + (columns::SIDEBAR_WIDTH - columns::RAIL_WIDTH) * named;
        let ground = cx.theme().background;
        let panels = &self.panels;
        let workspace = div()
            .flex_1()
            .min_h_0()
            .relative()
            .flex()
            .child(div().w(px(sidebar)).flex_shrink_0())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .flex()
                    .child(page)
                    .when(open, |d| {
                        d.child(div().w(px(columns::DRAWER_WIDTH)).flex_shrink_0())
                    })
                    .when(open || shown > 0., |d| {
                        d.child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .right(px(-columns::DRAWER_WIDTH * (1. - shown)))
                                .child(show(&panels.drawer, side(columns::DRAWER_WIDTH), window))
                                // The same in the side panel, for as far as the dock covers it.
                                .when(dock_right < columns::DRAWER_WIDTH * shown, |d| {
                                    let card = self.studio_palette().card;
                                    d.child(
                                        div()
                                            .absolute()
                                            .bottom_0()
                                            .left(px(1.))
                                            .right_0()
                                            .h(px(columns::DOCK_SPACE))
                                            .bg(linear_gradient(
                                                180.,
                                                linear_color_stop(card.opacity(0.), 0.),
                                                linear_color_stop(card, 0.45),
                                            )),
                                    )
                                }),
                        )
                    })
                    // What scrolls below the dock fades out instead of showing beneath its edge.
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right(px(columns::DRAWER_WIDTH * shown))
                            .h(px(columns::DOCK_SPACE))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(ground.opacity(0.), 0.),
                                linear_color_stop(ground, 0.45),
                            )),
                    )
                    .children(notice)
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .right(px(dock_right))
                            .child(show(&panels.dock, dock, window)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(sidebar_shown))
                    .overflow_hidden()
                    .bg(cx.theme().sidebar)
                    .border_r_1()
                    .border_color(self.studio_palette().hairline)
                    .child(show(&panels.sidebar, side(sidebar), window)),
            );
        if !open && shown == 0. {
            self.panels.hide(&[&self.panels.drawer], cx);
        }
        self.panels.hide(&[&self.panels.fullscreen], cx);
        workspace
    }
}
