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

impl MusicApp {
    pub(super) fn render_settings_about(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.render_identity(palette, cx))
            .child(self.render_own_files(palette, cx))
            .child(render_licenses(palette, cx))
    }

    fn render_identity(&self, palette: theme::StudioPalette, cx: &mut Context<Self>) -> Div {
        plain_card(palette)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    // The picture has a clear edge, and its visible part starts where the text does.
                    .child(img(brand_mark()).size(px(64.)).ml(px(-3.)).mr(px(-3.)).flex_shrink_0())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .child("Mixdio"),
                            )
                            .child(hint(
                                format!("Version {VERSION} · Made by Tremors and contributors"),
                                cx,
                            ))
                            .child(hint(
                                "Free software under the GNU General Public License, version 3",
                                cx,
                            )),
                    )
                    .child(page_button("about-website", "Website", WEBSITE.into())),
            )
            .child(divider(palette))
            .child(setting(
                "Newer versions",
                "Mixdio does not check for updates itself",
                page_button(
                    "about-releases",
                    "See all versions",
                    format!("{PROJECT}/releases"),
                ),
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
            .child(page_button("about-source", "Source code", PROJECT.into()))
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
