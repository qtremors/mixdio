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

    fn output_device_row(&self, row: DeviceRow, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = self.studio_palette();
        let selected = self.preferences.output_device == row.device;
        let primary = cx.theme().primary;
        let background = if selected {
            primary.opacity(0.10)
        } else {
            cx.theme().background
        };
        div()
            .id(("output-device", row.index))
            .cursor_pointer()
            .px_4()
            .py_3()
            .rounded_xl()
            .bg(background)
            .when(!selected, |d| {
                d.hover(|d| d.bg(palette.card_high))
                    .active(|d| d.bg(palette.pressed))
            })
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
            .on_click(cx.listener(move |this, _, _, cx| {
                let device = row.device.clone();
                this.choose_output(|preferences| preferences.output_device = device);
                cx.notify();
            }))
    }

    fn output_device_card(&self, cx: &mut Context<Self>) -> Div {
        let mut rows = vec![DeviceRow {
            index: 0,
            icon: IconName::Headphones,
            name: "System default".into(),
            about: "Follows the output chosen in your system settings".into(),
            device: None,
        }];
        for (index, device) in self.output_devices.iter().enumerate() {
            let default = if device.is_default { " · default" } else { "" };
            rows.push(DeviceRow {
                index: index + 1,
                icon: IconName::HardDrive,
                name: device.name.clone().into(),
                about: format!("{}{default}", device.summary()),
                device: Some(device.name.clone()),
            });
        }
        let mut list = div().flex().flex_col().gap_2();
        for row in rows {
            list = list.child(self.output_device_row(row, cx));
        }
        card(
            "Output Device (DAC / Interface)",
            "Select a dedicated USB DAC, headphone amp, or audio interface without changing your OS default.",
            self.studio_palette(),
            cx,
        )
        .child(list)
        .child(
            div().flex().justify_end().child(
                Button::new("refresh-audio-devices")
                    .small()
                    .ghost()
                    .rounded_full()
                    .label("Refresh devices")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_output_devices();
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
            palette,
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
            palette,
            cx,
        );
        card(
            "Playback Engine & Resampling",
            "Exclusive / Direct Rate negotiates the track's native sample rate directly with your DAC (WASAPI Exclusive on Windows, native ALSA/PipeWire rate on Linux).",
            palette,
            cx,
        )
        .child(setting(
            "Output mode",
            "Switch to Exclusive for native sample-rate switching and bit-perfect passthrough",
            modes,
            cx,
        ))
        .child(divider(palette))
        .child(setting(
            "Sinc resampler quality",
            "Rubato Blackman-Harris windowed-sinc filter used only when source and device rates differ",
            qualities,
            cx,
        ))
    }
}

impl MusicApp {
    pub(super) fn render_settings_audio_output(&self, cx: &mut Context<Self>) -> Div {
        let cards = div().flex().flex_col().gap_5();
        #[cfg(any(windows, target_os = "linux"))]
        let cards = cards
            .child(self.output_device_card(cx))
            .child(self.output_engine_card(cx));
        cards.child(self.signal_path_card(cx))
    }

    fn signal_path_card(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.studio_palette();
        if let Some(sp) = &self.signal_path {
            card(
                "Active Signal Path",
                "Real-time audit of the current playback chain.",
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
                            .small()
                            .primary()
                            .rounded_full()
                            .px_4()
                            .label("Inspect full chain")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_overlay(Overlay::SignalPath, window, cx);
                                cx.notify();
                            })),
                    ),
            )
        } else {
            card(
                "Active Signal Path",
                "Start playing a track to inspect live codec, DSP, resampling, and DAC output telemetry.",
                palette,
                cx,
            )
        }
    }
}
