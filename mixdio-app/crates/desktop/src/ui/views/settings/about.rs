// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! What this is, where it keeps things, and how to reach the people who make it.

use super::{super::sidebar::brand_mark, *};

const PROJECT: &str = "https://github.com/qtremors/mixdio";
const WEBSITE: &str = "https://qtremors.github.io/mixdio/";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Files that come with the app and lie beside it, or where Linux keeps such files.
fn companion(name: &str) -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?;
    [
        folder.join(name),
        folder.join("../share/doc/mixdio").join(name),
    ]
    .into_iter()
    .find(|file| file.is_file())
}

/// A button that opens a page in the browser, which is the only way the app ever goes online.
fn page_button(id: &'static str, label: &'static str, address: String) -> Button {
    Button::new(id)
        .label(label)
        .on_click(move |_, _, cx| cx.open_url(&address))
}

fn file_button(id: &'static str, label: &'static str, file: PathBuf) -> Button {
    Button::new(id)
        .label(label)
        .on_click(move |_, _, cx| cx.open_with_system(&file))
}

/// One number about the library.
fn figure(value: String, label: &'static str, palette: theme::StudioPalette, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w(px(130.))
        .p_4()
        .rounded_xl()
        .bg(palette.card_high)
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .truncate()
                .text_xl()
                .font_weight(FontWeight::EXTRA_BOLD)
                .child(value),
        )
        .child(hint(label, cx))
}

impl MusicApp {
    pub(super) fn render_settings_about(&self, cx: &mut Context<Self>) -> Columns {
        let palette = self.studio_palette();
        Columns {
            across: Some(self.render_identity(palette, cx)),
            ..Columns::new(
                vec![self.render_figures(palette, cx), render_help(palette, cx)],
                vec![
                    self.render_own_files(palette, cx),
                    render_licenses(palette, cx),
                ],
            )
        }
    }

    /// Name and version, across the page and in the colour of the accent.
    fn render_identity(&self, palette: theme::StudioPalette, cx: &mut Context<Self>) -> Div {
        let light = self.preferences.light_theme;
        plain_card(palette)
            .p_8()
            .bg(linear_gradient(
                120.,
                linear_color_stop(
                    cx.theme().primary.opacity(if light { 0.14 } else { 0.22 }),
                    0.,
                ),
                linear_color_stop(palette.card, 0.7),
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_8()
                    .gap_y_5()
                    .child(img(brand_mark()).size(px(112.)).flex_shrink_0())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(300.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(38.))
                                    .line_height(px(44.))
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .child("Mixdio"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .child("A player for the music you own, on your own computer."),
                            )
                            .child(
                                hint(
                                    format!("Version {VERSION} · Made by Tremors and contributors"),
                                    cx,
                                )
                                .mt_1(),
                            )
                            .child(hint(
                                "Free software under the GNU General Public License, version 3",
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                page_button(
                                    "about-releases",
                                    "All versions",
                                    format!("{PROJECT}/releases"),
                                )
                                .tooltip("Mixdio does not check for updates itself"),
                            )
                            .child(page_button("about-website", "Website", WEBSITE.into()))
                            .child(page_button("about-source", "Source code", PROJECT.into())),
                    ),
            )
    }

    fn render_figures(&self, palette: theme::StudioPalette, cx: &mut Context<Self>) -> Div {
        use mixdio_core::model::{grouped, size_label, total_label};
        let overview = &self.snapshot.overview;
        let figures = [
            (grouped(self.snapshot.songs.len()), "Tracks"),
            (grouped(overview.albums), "Albums"),
            (grouped(overview.artists), "Artists"),
            (total_label(overview.duration), "Playing time"),
            (size_label(overview.size), "On disk"),
            (grouped(overview.lossless), "Lossless tracks"),
        ];
        card(
            "Your library",
            "Everything in your music folders.",
            palette,
            cx,
        )
        .child(
            div().flex().flex_wrap().gap_3().children(
                figures
                    .into_iter()
                    .map(|(value, label)| figure(value, label, palette, cx)),
            ),
        )
    }

    fn render_own_files(&self, palette: theme::StudioPalette, cx: &mut Context<Self>) -> Div {
        let log = self.paths.data.join("startup.log");
        let library = self.paths.database.clone();
        card(
            "On this computer",
            "Your library, preferences, and artwork. Nothing is sent anywhere.",
            palette,
            cx,
        )
        .child(setting(
            "Library data",
            self.paths.data.display().to_string(),
            Button::new("about-data")
                .label("Show in file manager")
                .on_click(move |_, _, cx| cx.reveal_path(&library)),
            cx,
        ))
        .when(log.is_file(), |card| {
            card.child(divider(palette)).child(setting(
                "Log",
                "What happened since the app started, for reports about problems",
                file_button("about-log", "Open log", log),
                cx,
            ))
        })
    }

    /// What helps with a report, without anything about the music.
    fn report_details(&self, window: &Window) -> String {
        let graphics = window.gpu_specs().map_or_else(
            || "unknown".to_owned(),
            |gpu| {
                let driver = [&gpu.driver_name, &gpu.driver_info]
                    .into_iter()
                    .filter(|text| !text.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("{} ({driver})", gpu.device_name)
            },
        );
        let bounds = window.viewport_size();
        format!(
            "Mixdio {VERSION} ({}, {})\nSystem: {}\nGraphics: {graphics}\nWindow: {} x {} at {}x\n\
            Output: {:?}, {}\nLibrary: {} in {}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            crate::native::system(),
            f32::from(bounds.width).round(),
            f32::from(bounds.height).round(),
            window.scale_factor(),
            self.preferences.output_mode,
            if self.preferences.output_device.is_some() {
                "chosen device"
            } else {
                "system device"
            },
            count_label(self.snapshot.songs.len(), "track"),
            count_label(self.snapshot.roots.len(), "folder"),
        )
    }
}

fn render_help(palette: theme::StudioPalette, cx: &mut Context<MusicApp>) -> Div {
    card(
        "Help",
        "Find your way around, or tell what went wrong.",
        palette,
        cx,
    )
    .child(setting(
        "Keyboard shortcuts",
        "Everything the keys do, also with F1 on any page",
        Button::new("about-shortcuts")
            .label("Show shortcuts")
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_overlay(Overlay::Shortcuts, window, cx);
            })),
        cx,
    ))
    .child(divider(palette))
    .child(setting(
        "Report a problem",
        "The copied details name your system, graphics, and sound output, but none of your music",
        div()
            .flex()
            .gap_2()
            .child(
                Button::new("about-copy-details")
                    .label("Copy details")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let details = this.report_details(window);
                        cx.write_to_clipboard(ClipboardItem::new_string(details));
                        this.status = "Details copied. Paste them into your report.".into();
                        cx.notify();
                    })),
            )
            .child(page_button(
                "about-report",
                "Report a problem",
                format!("{PROJECT}/issues"),
            )),
        cx,
    ))
}

fn render_licenses(palette: theme::StudioPalette, cx: &mut Context<MusicApp>) -> Div {
    let own = companion("LICENSE.md");
    let others = companion("THIRD-PARTY.txt");
    card(
        "Open source",
        "The license of Mixdio, and those of the work it includes.",
        palette,
        cx,
    )
    .child(
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(match own {
                Some(file) => file_button("about-license", "License", file),
                None => page_button(
                    "about-license",
                    "License",
                    format!("{PROJECT}/blob/v{VERSION}/LICENSE.md"),
                ),
            })
            .children(
                others.map(|file| file_button("about-others", "Licenses of included work", file)),
            ),
    )
}
