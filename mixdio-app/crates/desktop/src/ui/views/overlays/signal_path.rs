// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Every step between the file and the sound card.

use super::*;

impl MusicApp {
    pub(super) fn signal_path_dialog(&self, cx: &mut Context<Self>) -> Dialog {
        let mut dialog = Dialog::new();
        let palette = self.studio_palette();
        dialog = dialog.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(IconName::Activity)
                                .size_5()
                                .text_color(cx.theme().primary),
                        )
                        .child(dialog_title("Audio Signal Path")),
                )
                .when_some(self.signal_path.as_ref(), |d, sp| {
                    let (badge, fg, bg) = if sp.bit_perfect {
                        ("BIT-PERFECT", palette.gold, palette.gold_bg)
                    } else if sp.dsp_stages.is_empty() {
                        ("HIGH-PRECISION", palette.emerald, palette.emerald_bg)
                    } else {
                        ("DSP ENHANCED", palette.emerald, palette.emerald_bg)
                    };
                    d.child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .bg(bg)
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(fg)
                            .child(badge),
                    )
                }),
        );

        if let Some(sp) = &self.signal_path {
            let mono = cx.theme().mono_font_family.clone();
            let stage_node =
                |icon: IconName, step_title: &str, detail: String, accent: Hsla, badge_bg: Hsla| {
                    div()
                        .w_full()
                        .p_3()
                        .rounded_xl()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(palette.hairline)
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .size(px(36.))
                                .rounded_full()
                                .bg(badge_bg)
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(icon).size_4().text_color(accent)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(cx.theme().muted_foreground)
                                        .child(step_title.to_owned()),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(detail),
                                ),
                        )
                };
            let connector = || {
                div()
                    .pl(px(29.))
                    .child(div().w(px(2.)).h(px(12.)).bg(palette.hairline))
            };

            let source_desc = if sp.is_dsd {
                format!(
                    "{} (1-bit / {:.2} MHz · {} ch) → 64-bit Blackman-Harris FIR to {:.1} kHz",
                    sp.source_codec,
                    sp.dsd_rate.unwrap_or(2_822_400) as f64 / 1_000_000.0,
                    sp.source_channels,
                    sp.output_sample_rate as f64 / 1000.0,
                )
            } else {
                let bits = sp
                    .source_bit_depth
                    .map(|b| format!("{b}-bit"))
                    .unwrap_or_else(|| "float".into());
                let kbps = sp
                    .source_bitrate_kbps
                    .map(|k| format!(" · {k} kbps"))
                    .unwrap_or_default();
                format!(
                    "{} · {:.1} kHz · {bits} · {} ch{kbps}",
                    sp.source_codec,
                    sp.source_sample_rate as f64 / 1000.0,
                    sp.source_channels,
                )
            };

            let mut chain = div().flex().flex_col().child(stage_node(
                IconName::Disc3,
                "SOURCE FILE",
                source_desc,
                if sp.is_hires() {
                    palette.gold
                } else {
                    cx.theme().primary
                },
                if sp.is_hires() {
                    palette.gold_bg
                } else {
                    palette.pill
                },
            ));

            if let Some(rg_db) = sp.replay_gain_db {
                chain = chain.child(connector()).child(stage_node(
                    IconName::Gauge,
                    "REPLAYGAIN (EBU R128)",
                    format!("{rg_db:+.2} dB applied (peak-protected)"),
                    palette.emerald,
                    palette.emerald_bg,
                ));
            }

            let dsp_desc = if sp.dsp_stages.is_empty() {
                "Bypassed — zero-touch direct pass".to_owned()
            } else {
                format!("64-bit float · {}", sp.dsp_stages.join(" → "))
            };
            chain = chain.child(connector()).child(stage_node(
                IconName::AudioLines,
                "DSP ENGINE",
                dsp_desc,
                if sp.dsp_stages.is_empty() {
                    palette.gold
                } else {
                    palette.emerald
                },
                if sp.dsp_stages.is_empty() {
                    palette.gold_bg
                } else {
                    palette.emerald_bg
                },
            ));

            let resampler_desc = sp
                .resampler
                .clone()
                .unwrap_or_else(|| "Bypassed — native sample rate matched".to_owned());
            chain = chain.child(connector()).child(stage_node(
                IconName::Cpu,
                "SAMPLE RATE CONVERSION",
                resampler_desc,
                if sp.resampler.is_none() {
                    palette.gold
                } else {
                    palette.emerald
                },
                if sp.resampler.is_none() {
                    palette.gold_bg
                } else {
                    palette.emerald_bg
                },
            ));

            let out_desc = format!(
                "{} · {} · {:.1} kHz · {}-bit · {} ch",
                sp.output_device,
                sp.output_mode,
                sp.output_sample_rate as f64 / 1000.0,
                sp.output_bit_depth,
                sp.output_channels,
            );
            chain = chain.child(connector()).child(stage_node(
                IconName::Headphones,
                "OUTPUT DEVICE (DAC)",
                out_desc,
                if sp.exclusive {
                    palette.gold
                } else {
                    cx.theme().primary
                },
                if sp.exclusive {
                    palette.gold_bg
                } else {
                    palette.pill
                },
            ));

            dialog = dialog.child(chain).child(
                div()
                    .pt_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .text_color(if sp.clipped_samples == 0 {
                                palette.emerald
                            } else {
                                palette.gold
                            })
                            .child(format!("Clipped samples: {}", sp.clipped_samples)),
                    )
                    .child(
                        Button::new("sp-open-audio-settings")
                            .small()
                            .rounded_full()
                            .label("Audio output settings")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.settings_tab = SettingsTab::AudioOutput;
                                #[cfg(any(windows, target_os = "linux"))]
                                this.refresh_output_devices();
                                this.close_overlay(window, cx);
                                this.navigate(Page::Settings, window, cx);
                            })),
                    ),
            );
        } else {
            dialog = dialog.child(
                div()
                    .py_4()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Start playing a track to inspect live source codec, DSP chain, resampler, and DAC output telemetry."),
            );
        }
        dialog
    }
}
