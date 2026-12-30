// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Artwork shelves derived exclusively from the local collection.

use super::{
    scroll_area::{page_area, scrolled},
    *,
};
use crate::ui::panels::Spot;

/// Shelves this close to the visible part of the page are ready before they scroll into it.
const READY: Pixels = px(480.);

/// The cards of a shelf worth building: those in view and a few beside them.
fn near(scroll: &ScrollHandle, step: f32, columns: usize) -> std::ops::Range<usize> {
    let width = f32::from(scroll.bounds().size.width);
    let first = (f32::from(-scroll.offset().x).max(0.) / step) as usize;
    // Unknown until it was drawn once.
    let shown = if width > 0. {
        (width / step).ceil() as usize
    } else {
        columns
    };
    first.saturating_sub(2)..first + shown + 3
}

/// Rules that show what the search understands.
const EXAMPLES: [&str; 8] = [
    "genre:jazz",
    "year>=2020",
    "format:flac",
    "hires:true",
    "added<30d",
    "plays>=10",
    "duration>10m",
    "lyrics:yes",
];

impl MusicApp {
    /// A rule that searches for itself when it is clicked.
    fn search_example(&self, rule: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new(rule)
            .accessibility_label(format!("Search for {rule}"))
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .font_features(gpui::FontFeatures::disable_ligatures())
                    .text_xs()
                    .child(rule),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.search.update(cx, |input, cx| {
                    input.set_value(rule, window, cx);
                    input.focus(window, cx);
                });
                this.search_for(rule.to_owned(), cx);
            }))
    }

    /// The height of a part of the page that is too far from view to be worth building.
    fn far_away(&self, item: usize) -> Option<Pixels> {
        let view = self.page_scroll.bounds();
        let part = self.page_scroll.bounds_for_item(item)?;
        let top = part.top() + self.page_scroll.offset().y;
        let far = top > view.bottom() + READY || top + part.size.height < view.top() - READY;
        (far && part.size.height > px(0.)).then_some(part.size.height)
    }

    pub(in crate::ui) fn render_home(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let grid = self.grid(window, Layout::Grid);
        let card_width = grid.card();
        let mut body = page_area("home-content")
            .restrict_scroll_to_axis()
            .px_6()
            .flex()
            .flex_col()
            .gap_7();
        let hires_count = self.snapshot.overview.hires;
        let hires_sub = if hires_count > 0 {
            count_label(hires_count, "track")
        } else {
            "24-bit, >48 kHz & DSD".into()
        };
        let fav_count = self.snapshot.overview.favorites;
        let fav_sub = if fav_count > 0 {
            count_label(fav_count, "favorite")
        } else {
            "No favorites yet".into()
        };
        let mut quick_cards: Vec<AnyElement> = Vec::new();
        for (label, subtitle, page, icon, badge_bg, badge_fg) in [
            (
                "Hi-Res Audio",
                hires_sub,
                Page::SmartPlaylist("builtin:hires".into()),
                IconName::AudioLines,
                palette.gold_bg,
                palette.gold,
            ),
            (
                "Favorites",
                fav_sub,
                Page::Favorites,
                IconName::Heart,
                cx.theme().primary.opacity(0.16),
                cx.theme().primary,
            ),
            (
                "Recently played",
                "Listening history".into(),
                Page::RecentlyPlayed,
                IconName::Clock,
                palette.emerald_bg,
                palette.emerald,
            ),
            (
                "Most played",
                "By play count".into(),
                Page::MostPlayed,
                IconName::TrendingUp,
                palette.pill,
                cx.theme().foreground,
            ),
        ] {
            let focus = self.collection_focus(
                &format!("home-quick-{label}"),
                scrolling::FocusTarget::Body(0),
                window,
                cx,
            );
            let keyboard_page = page.clone();
            quick_cards.push(
                div()
                    .id(SharedString::from(format!("home-quick-{label}")))
                    .track_focus(&focus)
                    .tab_index(0)
                    .key_context("CollectionCard")
                    .role(gpui_kit::accesskit::Role::Button)
                    .aria_label(label)
                    .focus_visible(|d| d.border_color(cx.theme().ring))
                    .on_action(
                        cx.listener(move |this, _: &ActivateCollection, window, cx| {
                            this.navigate(keyboard_page.clone(), window, cx)
                        }),
                    )
                    .flex_1()
                    .min_w_0()
                    .p_4()
                    .rounded_2xl()
                    .border_1()
                    .border_color(palette.hairline)
                    .flex()
                    .items_center()
                    .gap_3()
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(42.))
                            .rounded_full()
                            .bg(badge_bg)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(icon).size_5().text_color(badge_fg)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(subtitle),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate(page.clone(), window, cx)
                    }))
                    .map(|tile| motion::lights(tile, palette.lit_from(palette.card)))
                    .into_any_element(),
            );
        }
        let shortcuts = if self.page_width(window) < 900. {
            let mut iter = quick_cards.into_iter();
            let row1 = div().flex().gap_3().children(iter.by_ref().take(2));
            let row2 = div().flex().gap_3().children(iter);
            div()
                .px_2()
                .flex()
                .flex_col()
                .gap_3()
                .child(row1)
                .child(row2)
        } else {
            div().px_2().flex().gap_3().children(quick_cards)
        };
        body = body.child(shortcuts);
        let mut shown = Vec::new();
        let sections = self.snapshot.overview.home.len();
        for section_index in 0..sections {
            let section = &self.snapshot.overview.home[section_index];
            let (title, count, page) = (section.title, section.rows.len(), section.page.clone());
            let scroll = self.home_scroll.entry(title).or_default().clone();
            // The shortcuts come first among the page's children.
            if let Some(height) = self.far_away(section_index + 1) {
                body = body.child(div().flex_shrink_0().h(height));
                continue;
            }
            let fits = count <= grid.columns;
            // One card stays in view to show where the shelf continues.
            let leap = grid.columns.saturating_sub(1).max(1) as f32;
            let mut shelf = div().flex_shrink_0().flex().flex_col().gap_3().child(
                div()
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .text_xl()
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(title),
                    )
                    .when(!fits, |d| {
                        d.children(
                            [
                                (-1., IconName::ChevronLeft, "Previous collections"),
                                (1., IconName::ChevronRight, "More collections"),
                            ]
                            .into_iter()
                            .map(|(direction, icon, label)| {
                                let handle = scroll.clone();
                                Button::new((
                                    if direction < 0. {
                                        "shelf-prev"
                                    } else {
                                        "shelf-next"
                                    },
                                    section_index,
                                ))
                                .ghost()
                                .icon(Icon::new(icon))
                                .tooltip(label)
                                .accessibility_label(label)
                                .disabled(
                                    (direction < 0. && scroll.offset().x >= px(-0.5))
                                        || (direction > 0.
                                            && scroll.max_offset().x > px(0.)
                                            && -scroll.offset().x
                                                >= scroll.max_offset().x - px(0.5)),
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        let mut offset = glide::destination(&handle, cx);
                                        offset.x -= px(direction * grid.pitch() * leap);
                                        let view = this.panels.page.entity_id();
                                        glide::to(&handle, offset, view, window, cx);
                                    },
                                ))
                            }),
                        )
                    })
                    .child(
                        Button::new(("shelf-all", section_index))
                            .ghost()
                            // Its text ends where the cards do.
                            .mr(px(-17.))
                            .label("See all")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.navigate(page.clone(), window, cx)
                            })),
                    ),
            );
            let mut strip = div()
                .id(("home-strip", section_index))
                .w_full()
                .flex()
                .items_start()
                // Scrolling counts what is on the left also as room behind the last card.
                .pl_4()
                .py_3()
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .track_scroll(&scroll);
            let near = near(&scroll, grid.pitch(), grid.columns);
            for item in 0..count {
                let last = item + 1 == count;
                let width = if last { card_width } else { grid.step(item) };
                let place = div().w(px(width)).flex_shrink_0();
                if !near.contains(&item) {
                    strip = strip.child(place);
                    continue;
                }
                let spot = Spot::Shelf(section_index, item);
                let height = card_width + columns::CARD_TEXT;
                shown.push(spot);
                let card = self.cell(spot, Some(card_width), height, window, cx);
                strip = strip.child(place.child(card));
            }
            shelf = shelf
                // Wider and higher than the cards, so that their shadows are not cut off.
                .child(
                    div()
                        .mx(px(-16.))
                        .mt(px(-12.))
                        .child(strip.horizontal_scrollbar(&scroll)),
                )
                .child(glide::wheel(&scroll));
            body = body.child(shelf);
        }
        self.keep_cells_if(|spot| shown.contains(&spot), cx);
        scrolled(body, &self.page_scroll).into_any_element()
    }

    /// One card on a shelf.
    pub(in crate::ui) fn render_shelf_card(
        &self,
        shelf: usize,
        item: usize,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The library may have changed since the shelf was drawn.
        let section = self.snapshot.overview.home.get(shelf);
        let Some((title, row)) = section.and_then(|s| Some((s.title, s.rows.get(item)?.clone())))
        else {
            return div().into_any_element();
        };
        let scroll = self.home_scroll.get(title).cloned().unwrap_or_default();
        let target = scrolling::FocusTarget::Shelf {
            scroll,
            item,
            section: shelf,
        };
        let key = format!("home-shelf-{title}-{item}");
        self.render_collection_card(row, key, target, width, window, cx)
    }

    pub(in crate::ui) fn render_search_start(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let mut body = page_area("search-start")
            .restrict_scroll_to_axis()
            .flex()
            .flex_wrap()
            .content_start()
            .gap_4()
            .child(
                div()
                    .w_full()
                    .p_5()
                    .rounded_2xl()
                    .bg(palette.card)
                    .border_1()
                    .border_color(palette.hairline)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child("Search by more than names"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .children(EXAMPLES.map(|rule| self.search_example(rule, cx))),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .pt_1()
                    .text_lg()
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child("Browse"),
            );
        for (offset, (label, description, page, icon)) in [
            (
                "Albums",
                "All albums, with their covers",
                Page::Albums,
                IconName::DiscAlbum,
            ),
            (
                "Artists",
                "Albums and songs of each artist",
                Page::Artists,
                IconName::Users,
            ),
            (
                "Songs",
                "Every track, in any order",
                Page::Library,
                IconName::Music,
            ),
            (
                "Genres",
                "Albums and songs of each genre",
                Page::Genres,
                IconName::Tags,
            ),
            (
                "Playlists",
                "Playlists you made or imported",
                Page::Playlists,
                IconName::LayoutGrid,
            ),
            (
                "Folders",
                "Your music as it lies on the disk",
                Page::FolderBrowser,
                IconName::FolderTree,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let focus = self.collection_focus(
                &format!("search-start-{label}"),
                scrolling::FocusTarget::Body(offset + 2),
                window,
                cx,
            );
            let keyboard_page = page.clone();
            body = body.child(
                div()
                    .id(SharedString::from(format!("search-start-{label}")))
                    // Side by side where there is room.
                    .flex_1()
                    .min_w(px(340.))
                    .track_focus(&focus)
                    .tab_index(0)
                    .key_context("CollectionCard")
                    .role(gpui_kit::accesskit::Role::Button)
                    .aria_label(label)
                    .focus_visible(|d| d.border_color(cx.theme().ring))
                    .on_action(
                        cx.listener(move |this, _: &ActivateCollection, window, cx| {
                            this.navigate(keyboard_page.clone(), window, cx)
                        }),
                    )
                    .px_5()
                    .py_4()
                    .rounded_2xl()
                    .bg(palette.card)
                    .border_1()
                    .border_color(palette.hairline)
                    .flex()
                    .items_center()
                    .gap_4()
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(40.))
                            .rounded_full()
                            .bg(cx.theme().primary.opacity(0.14))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(icon).size_5().text_color(cx.theme().primary)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(div().text_base().font_weight(FontWeight::BOLD).child(label))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(description),
                            ),
                    )
                    .child(
                        Icon::new(IconName::ChevronRight).text_color(cx.theme().muted_foreground),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate(page.clone(), window, cx)
                    }))
                    .map(|tile| motion::lights(tile, palette.lit_from(palette.card))),
            );
        }
        scrolled(body, &self.page_scroll).into_any_element()
    }
}
