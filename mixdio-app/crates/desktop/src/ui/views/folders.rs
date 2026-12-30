// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Music-folder management and scan diagnostics.

use super::{
    controls::{Columns, TWO_COLUMNS, WIDEST, hint},
    scroll_area::{page_area, scrolled},
    *,
};
use std::path::Path;

const PROMISE: &str = "Choose the folders your music is in, or drop them on this window. Everything Mixdio can play joins the library, and scanning never changes your files.";

impl MusicApp {
    pub(in crate::ui) fn render_folders(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let roots = self.snapshot.roots.clone();
        let warnings = self.render_warnings(cx);
        let folders: Vec<_> = roots
            .iter()
            .enumerate()
            .map(|(index, root)| div().child(self.render_music_folder(index, root, cx)))
            .collect();
        let room = self.card_room(window);
        let add = self.render_add_folder(cx);
        let filters = div().child(self.render_filters(cx));
        let columns = Columns {
            across: warnings,
            ..if folders.is_empty() || room < TWO_COLUMNS {
                let folders = [add].into_iter().chain(folders);
                Columns::new(folders.collect(), vec![filters])
            } else {
                Columns::new(vec![add, filters], folders)
            }
        };
        let content = div()
            .w_full()
            .max_w(px(WIDEST))
            .child(columns.arrange(room));
        scrolled(
            page_area("folders-content").child(content),
            &self.page_scroll,
        )
        .into_any_element()
    }

    fn folder_card(&self) -> Div {
        let palette = self.studio_palette();
        div()
            .rounded_2xl()
            .bg(palette.card)
            .border_1()
            .border_color(palette.hairline)
    }

    fn render_add_folder(&self, cx: &mut Context<Self>) -> Div {
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("folder-add")
                    .primary()
                    .w(px(190.))
                    .label(if self.folders.picking {
                        "Choosing folder…"
                    } else {
                        "Add music folder…"
                    })
                    .disabled(self.scanning || self.picking_file)
                    .icon(Icon::new(IconName::FolderPlus))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pick_folder();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("scan")
                    .w(px(118.))
                    .label(if self.scanning {
                        "Scanning…"
                    } else {
                        "Scan folders"
                    })
                    .disabled(self.scanning || self.snapshot.roots.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_scan();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("folder-checkup")
                    .ghost()
                    .icon(Icon::new(IconName::ListChecks))
                    .label("Library check-up")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.navigate(Page::CheckUp, window, cx)),
                    ),
            );
        self.folder_card()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(hint(PROMISE, cx))
            .child(buttons)
    }

    /// A folder with what it holds. Clicking it shows its music.
    fn render_music_folder(&self, index: usize, root: &Path, cx: &mut Context<Self>) -> AnyElement {
        let name = root.file_name().map_or_else(
            || root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let missing = self.folders.missing.contains(root);
        let holds = match self.snapshot.overview.folders.get(index) {
            Some((0, _)) | None => "No tracks".to_owned(),
            Some((tracks, seconds)) => format!(
                "{} · {}",
                count_label(*tracks, "track"),
                total_label(*seconds)
            ),
        };
        let page = Page::Folder(root.to_path_buf());
        let menu = MenuOf::collection(&page, false);
        let (moved, removed) = (root.to_path_buf(), root.to_path_buf());
        let theme = cx.theme();
        let color = if missing {
            theme.warning
        } else {
            theme.primary
        };
        let icon = if missing {
            IconName::FolderX
        } else {
            IconName::Folder
        };
        let ring = theme.ring;
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name.clone()),
            )
            .child(hint(root.display().to_string(), cx).truncate())
            .child(hint(holds, cx))
            .when(missing, |text| {
                text.child(
                    hint(
                        "Not found. Connect its drive, or relocate the folder if it was moved. Its music stays in your library.",
                        cx,
                    )
                    .text_color(color),
                )
            });
        let card = self
            .folder_card()
            .id(("music-folder", index))
            .flex()
            .items_center()
            .gap_4()
            .px_6()
            .py_4()
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(format!("Browse {name}"))
            .focusable()
            .tab_index(0)
            .focus_visible(move |card| card.border_color(ring))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.navigate(page.clone(), window, cx);
            }))
            .child(
                div()
                    .size(px(38.))
                    .rounded_full()
                    .bg(color.opacity(0.14))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size_4().text_color(color)),
            )
            .child(text)
            .child(
                Button::new(("folder-edit", index))
                    .ghost()
                    .label("Relocate…")
                    .disabled(self.scanning || self.picking_file)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.relocate_folder(moved.clone());
                        cx.notify();
                    })),
            )
            .child(
                Button::new(("folder-remove", index))
                    .ghost()
                    // Its text ends where the buttons of the other cards do.
                    .mr(px(-17.))
                    .label("Remove")
                    .disabled(self.scanning)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_overlay(Overlay::RemoveFolder(removed.clone()), window, cx);
                    })),
            );
        let palette = self.studio_palette();
        let card = popup::with_menu(card, menu, true, cx);
        motion::lights(card, palette.lit_from(palette.card)).into_any_element()
    }

    fn render_warnings(&self, cx: &mut Context<Self>) -> Option<Div> {
        let warnings = self.warnings.all();
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(self.studio_palette().gold)
                    .child(count_label(warnings.len(), "warning")),
            )
            .child(
                Button::new("dismiss-warnings")
                    .ghost()
                    .mr(px(-17.))
                    .label("Dismiss")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.warnings.clear();
                        cx.notify();
                    })),
            );
        (!warnings.is_empty()).then(|| {
            self.folder_card()
                .p_6()
                .flex()
                .flex_col()
                .gap_2()
                .child(title)
                .children(warnings.iter().map(|warning| hint(warning.clone(), cx)))
        })
    }
}
