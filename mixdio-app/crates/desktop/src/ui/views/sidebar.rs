// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The sidebar: links to every page, playlists, and mixes. Its small form keeps the icons where
//! they are and leaves out the names.

use super::*;
use gpui_kit::component::tooltip::Tooltip;

/// Height of the title of a group of links, and of the line in its place in the small sidebar.
const TITLE_HEIGHT: f32 = 40.;
/// Room before titles and other text, so that they start where the icons do. Links have a border.
const TEXT_INSET: f32 = 13.;

pub(super) fn brand_mark() -> Arc<Image> {
    static MARK: std::sync::OnceLock<Arc<Image>> = std::sync::OnceLock::new();
    MARK.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/Mixdio-128.png"
            ))
            .to_vec(),
        ))
    })
    .clone()
}

impl MusicApp {
    fn sidebar_link(
        &self,
        label: &str,
        page: Page,
        icon: IconName,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.page == page
            || matches!(
                (&self.page, &page),
                (Page::Album(..), Page::Albums)
                    | (Page::Artist(_), Page::Artists)
                    | (Page::Genre(_), Page::Genres)
                    | (Page::Folder(_), Page::FolderBrowser)
                    | (Page::CheckUp | Page::Issue(_), Page::Folders)
            );
        // Pages with tracks of their own can be played from here.
        let playable = matches!(
            page,
            Page::Library
                | Page::Favorites
                | Page::Recent
                | Page::Playlist(_)
                | Page::SmartPlaylist(_)
        );
        let menu = playable.then(|| MenuOf::collection(&page, false));
        let keyboard_page = page.clone();
        let drop_page = page.clone();
        let accepts = matches!(page, Page::Playlist(_) | Page::Playlists | Page::Favorites);
        let id = SharedString::from(match &page {
            Page::Playlist(id) => format!("nav-playlist-{id}"),
            Page::SmartPlaylist(id) => format!("nav-smart-{id}"),
            _ => format!("nav-{label}"),
        });
        let palette = self.studio_palette();
        let active_bg = cx.theme().primary.opacity(if self.preferences.light_theme {
            0.13
        } else {
            0.18
        });
        let icon = match self.playlist_cover(&page) {
            Some(cover) => covers::cover_image(cover, 18.)
                .size(px(18.))
                // As wide as an icon for the layout, so that all names line up.
                .mx(px(-1.))
                .flex_shrink_0()
                .rounded(px(3.))
                .into_any_element(),
            None => Icon::new(icon)
                .size_4()
                .text_color(if selected {
                    cx.theme().primary
                } else {
                    cx.theme().muted_foreground
                })
                .into_any_element(),
        };
        let name = SharedString::from(label.to_owned());
        let link = div()
            .id(id)
            .tab_index(0)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Link)
            .aria_label(label.to_owned())
            .border_1()
            .border_color(rgba(0x00000000))
            .focus_visible(|d| d.border_color(cx.theme().primary))
            .on_action(
                cx.listener(move |this, _: &ActivateCollection, window, cx| {
                    this.navigate(keyboard_page.clone(), window, cx)
                }),
            )
            .when(accepts, |d| {
                let mark = cx.theme().primary;
                d.drag_over::<Drag>(move |d, _, _, _| d.bg(mark.opacity(0.35)))
                    .on_drop(cx.listener(move |this, drag: &Drag, window, cx| {
                        match &drop_page {
                            Page::Playlist(id) => this.drop_on_playlist(drag, *id, None),
                            Page::Favorites => {
                                this.act(Act::Favorite(true), &drag.target, window, cx)
                            }
                            _ => this.act(Act::AddToPlaylist, &drag.target, window, cx),
                        }
                        cx.notify();
                    }))
            })
            .w_full()
            .h(px(34.))
            // The column scrolls instead of pushing its links together.
            .flex_shrink_0()
            .px_3()
            .rounded_full()
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_3()
            .child(icon)
            .when(compact, |d| {
                let name = name.clone();
                d.tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            })
            .when(!compact, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .when(selected, |d| {
                            d.font_weight(FontWeight::BOLD)
                                .text_color(cx.theme().primary)
                        })
                        .when(!selected, |d| {
                            d.font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground.opacity(0.9))
                        })
                        .child(name),
                )
            })
            .on_click(
                cx.listener(move |this, _, window, cx| this.navigate(page.clone(), window, cx)),
            );
        let link = match menu {
            Some(menu) => popup::with_menu(link, menu, true, cx),
            None => link,
        };
        let surface = if selected {
            motion::Surface {
                rest: active_bg,
                over: active_bg,
                held: active_bg,
            }
        } else {
            motion::Surface::bare(palette.card, palette.card_high)
        };
        motion::lights(link, surface).into_any_element()
    }

    /// The picture of a playlist, or the one chosen for a mix. Others are told apart by icons.
    fn playlist_cover(&self, page: &Page) -> Option<PathBuf> {
        if !self.preferences.show_artwork {
            return None;
        }
        let key = actions::artwork_key(page)?;
        match page {
            Page::Playlist(_) => Some(self.snapshot.list_cover(&key)),
            Page::SmartPlaylist(_) => self.snapshot.artwork.get(&key).cloned(),
            _ => None,
        }
    }

    /// Stands for the title of a group of links in the small sidebar. It is as high as the title, so
    /// that every icon stays where it is when the names come and go.
    fn section_line(&self) -> Div {
        div()
            .h(px(TITLE_HEIGHT))
            .px_2()
            .flex_shrink_0()
            .flex()
            .items_center()
            .child(div().h(px(1.)).w_full().bg(self.studio_palette().hairline))
    }

    /// Title of a group of links, closer to them than to what is above.
    fn section_title(cx: &App) -> Div {
        div()
            .h(px(TITLE_HEIGHT))
            .pt_3()
            .pl(px(TEXT_INSET))
            .pr_1()
            .flex_shrink_0()
            .flex()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(cx.theme().muted_foreground.opacity(0.75))
    }

    /// Title of a group of links. Clicking it folds the group.
    fn section_heading(
        &self,
        title: &'static str,
        folded: bool,
        fold: fn(&mut Preferences) -> &mut bool,
        create: Button,
        cx: &mut Context<Self>,
    ) -> Div {
        let turn = move |this: &mut Self, cx: &mut Context<Self>| {
            let folded = fold(&mut this.preferences);
            *folded = !*folded;
            this.save_preferences_soon();
            cx.notify();
        };
        Self::section_title(cx)
            .child(
                div()
                    .id(title)
                    .tab_index(0)
                    .key_context("CollectionCard")
                    // A click leaves the focus where it was, like that on a button.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .role(gpui_kit::accesskit::Role::Button)
                    .aria_label(title)
                    .on_action(
                        cx.listener(move |this, _: &ActivateCollection, _, cx| turn(this, cx)),
                    )
                    .focus_visible(|d| d.text_color(cx.theme().primary))
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .hover(|d| d.text_color(cx.theme().foreground))
                    .child(title.to_uppercase())
                    .child(
                        Icon::new(if folded {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        })
                        .size_3(),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| turn(this, cx))),
            )
            .child(
                create
                    .ghost()
                    .height(crate::ui::button::ENTRY)
                    .icon(Icon::new(IconName::Plus)),
            )
    }

    pub(in crate::ui) fn render_sidebar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.studio_palette();
        let compact = self.compact_sidebar(window);
        let mut navigation = div()
            .id("library-navigation")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.sidebar_scroll)
            .px_3()
            .pb_3()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(self.sidebar_link("Home", Page::Home, IconName::House, compact, cx))
            .child(if compact {
                self.section_line()
            } else {
                Self::section_title(cx).child("LIBRARY")
            });

        for (label, page, icon) in [
            ("Recently added", Page::Recent, IconName::CalendarPlus),
            ("Albums", Page::Albums, IconName::DiscAlbum),
            ("Artists", Page::Artists, IconName::Users),
            ("Songs", Page::Library, IconName::Music),
            ("Genres", Page::Genres, IconName::Tags),
            ("Favorites", Page::Favorites, IconName::Heart),
            ("Folders", Page::FolderBrowser, IconName::FolderTree),
            ("Listening", Page::Listening, IconName::ChartColumn),
        ] {
            navigation = navigation.child(self.sidebar_link(label, page, icon, compact, cx));
        }

        let create = Button::new("sidebar-new-playlist")
            .accessibility_label("New playlist")
            .tooltip("New playlist · Ctrl+N")
            .on_click(cx.listener(|this, _, window, cx| this.new_playlist(window, cx)));
        let folded = self.preferences.fold_playlists;
        navigation = navigation.child(if compact {
            self.section_line()
        } else {
            self.section_heading(
                "Playlists",
                folded,
                |preferences| &mut preferences.fold_playlists,
                create,
                cx,
            )
        });
        if !folded || compact {
            navigation = navigation.child(self.sidebar_link(
                "All playlists",
                Page::Playlists,
                IconName::LayoutGrid,
                compact,
                cx,
            ));
        }
        if !folded {
            for playlist in &self.snapshot.playlists {
                navigation = navigation.child(self.sidebar_link(
                    &playlist.name,
                    Page::Playlist(playlist.id),
                    IconName::ListMusic,
                    compact,
                    cx,
                ));
            }
        }

        let create = Button::new("sidebar-new-smart")
            .accessibility_label("New smart mix")
            .tooltip("New smart mix")
            .on_click(cx.listener(|this, _, window, cx| {
                this.edit_smart_mix(None, String::new(), window, cx);
            }));
        let folded = self.preferences.fold_mixes;
        let mixes = if folded {
            Vec::new()
        } else {
            mixdio_core::smart::all_smart_playlists(&self.preferences.smart_playlists)
        };
        if !compact {
            navigation = navigation.child(self.section_heading(
                "Smart mixes",
                folded,
                |preferences| &mut preferences.fold_mixes,
                create,
                cx,
            ));
        } else if !mixes.is_empty() {
            navigation = navigation.child(self.section_line());
        }
        for sp in mixes {
            let icon = match sp.id.as_str() {
                "builtin:daily" => IconName::Sparkles,
                "builtin:forgotten" => IconName::Clock,
                "builtin:hires" => IconName::AudioLines,
                "builtin:lossless" => IconName::Disc3,
                "builtin:missing-rg" => IconName::Gauge,
                _ => IconName::ListFilter,
            };
            let page = Page::SmartPlaylist(sp.id);
            navigation = navigation.child(self.sidebar_link(&sp.name, page, icon, compact, cx));
        }

        let total_songs = self.snapshot.songs.len();
        let lossless_count = self.snapshot.overview.lossless;
        let footer_text = if !self.initialized {
            String::new()
        } else if total_songs == 0 {
            "No tracks yet".into()
        } else if lossless_count > 0 {
            format!(
                "{} · {} lossless",
                count_label(total_songs, "track"),
                mixdio_core::model::grouped(lossless_count)
            )
        } else {
            count_label(total_songs, "track")
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(60.))
                    // Its middle lines up with the icons of the links.
                    .pl(px(20.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        img(brand_mark())
                            .size(px(26.))
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Contain),
                    )
                    .when(!compact, |d| {
                        d.child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .child("Mixdio"),
                        )
                    }),
            )
            .child(navigation.vertical_scrollbar(&self.sidebar_scroll))
            .child(glide::wheel(&self.sidebar_scroll))
            .child(
                div()
                    .p_3()
                    .border_t_1()
                    .border_color(palette.hairline)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    // Above the links, which stay in their place without it.
                    .children((!compact).then(|| {
                        div()
                            .pl(px(TEXT_INSET))
                            .pb_2()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(footer_text)
                    }))
                    .child(self.sidebar_link(
                        "Music folders",
                        Page::Folders,
                        IconName::FolderCog,
                        compact,
                        cx,
                    ))
                    .child(self.sidebar_link(
                        "Settings",
                        Page::Settings,
                        IconName::Settings,
                        compact,
                        cx,
                    )),
            )
            .into_any_element()
    }
}
