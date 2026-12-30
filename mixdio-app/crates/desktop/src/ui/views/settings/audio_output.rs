// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Where the music goes and how it gets there.

use super::*;
#[cfg(any(windows, target_os = "linux"))]
use mixdio_core::playback::{output::OutputMode, resampler::ResamplerQuality};

#[cfg(any(windows, target_os = "linux"))]
struct DeviceRow {
    index: usize,
    icon: IconName,
    name: SharedString,
    about: String,
    /// The name to remember, or nothing to follow the system.
    device: Option<String>,
}

#[cfg(any(windows, target_os = "linux"))]
impl MusicApp {
    fn choose_output(&mut self, change: impl FnOnce(&mut Preferences)) {
        change(&mut self.preferences);
        self.sync_output_config();
        self.persist_modes();
    }

    fn output_device_row(&self, row: DeviceRow, cx: &mut Context<Self>) -> motion::Lights {
        let palette = self.studio_palette();
        let selected = self.preferences.output_device == row.device;
        let primary = cx.theme().primary;
        let surface = if selected {
            motion::Surface {
                rest: primary.opacity(0.10),
                over: primary.opacity(0.14),
                held: primary.opacity(0.18),
            }
        } else {
            palette.lit_from(cx.theme().background)
        };
        let aria = if selected {
            format!("Output device: {} (selected)", row.name)
        } else {
            format!("Output device: {}", row.name)
        };
        let key_device = row.device.clone();
        let choice = div()
            .id(("output-device", row.index))
            .focusable()
            .tab_index(0)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(aria)
            .focus_visible(|d| d.border_color(cx.theme().ring))
            .cursor_pointer()
            .px_4()
            .py_3()
            .rounded_xl()
            .border_1()
            .border_color(if selected { primary } else { palette.hairline })
            .flex()
            .items_center()
            .gap_3()
            .child(Icon::new(row.icon).size_4().text_color(if selected {
                primary
            } else {
                cx.theme().muted_foreground
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(row.name),
                    )
                    .child(hint(row.about, cx).truncate()),
            )
            .when(selected, |d| {
                d.child(Icon::new(IconName::Check).size_4().text_color(primary))
            })
            .on_action(cx.listener(move |this, _: &ActivateCollection, _, cx| {
                let device = key_device.clone();
                this.choose_output(|preferences| preferences.output_device = device);
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                let device = row.device.clone();
                this.choose_output(|preferences| preferences.output_device = device);
                cx.notify();
            }));
        motion::lights(choice, surface)
    }

    fn output_device_card(&self, cx: &mut Context<Self>) -> Div {
        let mut rows = vec![DeviceRow {
            index: 0,
            icon: IconName::Headphones,
            name: "System default".into(),
            about: "Follows the output chosen in your system settings".into(),
            device: None,
        }];
        for (index, device) in self.devices.list().iter().enumerate() {
            let default = if device.is_default { " · default" } else { "" };
            rows.push(DeviceRow {
                index: index + 1,
                icon: IconName::HardDrive,
                name: device.name.clone().into(),
                about: format!("{}{default}", device.summary()),
                device: Some(device.name.clone()),
            });
        }
        let chosen = self.preferences.output_device.as_ref();
        if let Some(name) = chosen.filter(|name| self.devices.lacks(name)) {
            rows.push(DeviceRow {
                index: rows.len(),
                icon: IconName::HardDrive,
                name: name.clone().into(),
                about: "Not connected. Until it is, music plays on the system default".into(),
                device: Some(name.clone()),
            });
        }
        let mut list = div().flex().flex_col().gap_2();
        for row in rows {
            list = list.child(self.output_device_row(row, cx));
        }
        card(
            "Output device",
            "Play through a DAC, amplifier, or audio interface without changing the system default.",
            self.studio_palette(),
            cx,
        )
        .child(list)
        .child(
            div().flex().justify_end().child(
                Button::new("refresh-audio-devices")
                    .label(if self.devices.looking() {
                        "Looking for devices…"
                    } else {
                        "Refresh devices"
                    })
                    .disabled(self.devices.looking())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.devices.look();
                        cx.notify();
                    })),
            ),
        )
    }

    fn output_engine_card(&self, cx: &mut Context<Self>) -> Div {
        const MODES: [OutputMode; 2] = [OutputMode::Shared, OutputMode::Exclusive];
        let palette = self.studio_palette();
        let modes = segments(
            "output-mode",
            &MODES.map(OutputMode::label),
            MODES
                .iter()
                .position(|mode| *mode == self.preferences.output_mode),
            |this, index, _, _| {
                this.choose_output(|preferences| preferences.output_mode = MODES[index]);
            },
            cx,
        );
        let qualities = segments(
            "resampler-quality",
            &ResamplerQuality::ALL.map(ResamplerQuality::label),
            ResamplerQuality::ALL
                .iter()
                .position(|quality| *quality == self.preferences.resampler_quality),
            |this, index, _, _| {
                let quality = ResamplerQuality::ALL[index];
                this.choose_output(|preferences| preferences.resampler_quality = quality);
            },
            cx,
        );
        card(
            "Output quality",
            "How audio reaches the device, and how it is converted when the device needs another sample rate.",
            palette,
            cx,
        )
        .child(setting(
            "Output mode",
            "Exclusive plays each track at its own sample rate and keeps other apps silent where the system allows it",
            modes,
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Sample rate conversion",
            "Used only when the track and the device differ. Higher quality needs a little more processing",
            qualities,
            cx,
        ))
    }
}

impl MusicApp {
    pub(super) fn render_settings_audio_output(&self, cx: &mut Context<Self>) -> Columns {
        #[cfg(any(windows, target_os = "linux"))]
        return Columns::new(
            vec![self.output_device_card(cx)],
            vec![self.output_engine_card(cx), self.signal_path_card(cx)],
        );
        #[cfg(not(any(windows, target_os = "linux")))]
        Columns::new(vec![self.signal_path_card(cx)], Vec::new())
    }

    fn signal_path_card(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        if let Some(sp) = &self.signal_path {
            card(
                "Signal path",
                "What happens to the current track on its way to the device.",
                palette,
                cx,
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .child(format!(
                                "{} · {:.1} kHz{} → {} ({}, {:.1} kHz)",
                                sp.source_codec,
                                sp.source_sample_rate as f64 / 1000.0,
                                sp.source_bit_depth
                                    .map(|b| format!(" · {b}-bit"))
                                    .unwrap_or_default(),
                                sp.output_device,
                                sp.output_mode,
                                sp.output_sample_rate as f64 / 1000.0,
                            )),
                    )
                    .child(
                        Button::new("open-signal-path-modal")
                            .label("Show every step")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_overlay(Overlay::SignalPath, window, cx);
                                cx.notify();
                            })),
                    ),
            )
        } else {
            card(
                "Signal path",
                "Play a track to see each step from the file to your speakers.",
                palette,
                cx,
            )
        }
    }
}
