// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Sliders for the equalizer, preamp, balance, and speed, and how changes reach playback.

use super::*;
use mixdio_core::playback::effects::Effects;

pub(super) struct Controls {
    pub bands: Vec<Entity<SliderState>>,
    pub preamp: Entity<SliderState>,
    pub balance: Entity<SliderState>,
    pub speed: Entity<SliderState>,
    _subscriptions: Vec<Subscription>,
}

impl Controls {
    pub fn new(window: &mut Window, cx: &mut Context<MusicApp>) -> Self {
        let bands: Vec<_> = (0..10)
            .map(|_| {
                cx.new(|_| {
                    SliderState::new()
                        .min(-12.)
                        .max(12.)
                        .step(0.5)
                        .default_value(0.)
                })
            })
            .collect();
        let preamp = cx.new(|_| {
            SliderState::new()
                .min(-24.)
                .max(12.)
                .step(0.5)
                .default_value(0.)
        });
        let balance = cx.new(|_| {
            SliderState::new()
                .min(-100.)
                .max(100.)
                .step(5.)
                .default_value(0.)
        });
        let speed = cx.new(|_| {
            SliderState::new()
                .min(0.5)
                .max(2.)
                .step(0.05)
                .default_value(1.)
        });
        let mut subscriptions = Vec::new();
        for (index, input) in bands.iter().chain([&preamp, &balance, &speed]).enumerate() {
            subscriptions.push(
                cx.subscribe_in(input, window, move |this, _, event, _, cx| match event {
                    SliderEvent::Change(SliderValue::Single(value)) => {
                        match index {
                            0..10 => this.preferences.audio_effects.bands[index] = *value,
                            10 => this.preferences.audio_effects.preamp_db = *value,
                            11 => this.preferences.audio_effects.balance = *value / 100.,
                            12 => this.preferences.playback_speed = *value,
                            _ => unreachable!(),
                        }
                        this.clear_undo_sound();
                        this.send_audio(AudioCommand::Effects(
                            this.preferences.audio_effects.clone(),
                        ));
                        this.send_audio(AudioCommand::Speed(this.preferences.playback_speed));
                        cx.notify();
                    }
                    SliderEvent::Release(_) => this.persist_modes(),
                    _ => {}
                }),
            );
        }
        Self {
            bands,
            preamp,
            balance,
            speed,
            _subscriptions: subscriptions,
        }
    }
}

impl MusicApp {
    pub(in crate::ui) fn initialize_sound(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preferences.audio_effects = self.preferences.audio_effects.clone().sanitized();
        if !self.preferences.playback_speed.is_finite() {
            self.preferences.playback_speed = 1.;
        }
        self.preferences.playback_speed = self.preferences.playback_speed.clamp(0.5, 2.);
        for (i, band) in self.sound.bands.iter().enumerate() {
            band.update(cx, |slider, cx| {
                slider.set_value(self.preferences.audio_effects.bands[i], window, cx)
            });
        }
        for (input, value) in [
            (&self.sound.preamp, self.preferences.audio_effects.preamp_db),
            (
                &self.sound.balance,
                self.preferences.audio_effects.balance * 100.,
            ),
            (&self.sound.speed, self.preferences.playback_speed),
        ] {
            input.update(cx, |slider, cx| slider.set_value(value, window, cx));
        }
        self.send_audio(AudioCommand::Effects(
            self.preferences.audio_effects.clone(),
        ));
        self.send_audio(AudioCommand::Speed(self.preferences.playback_speed));
    }

    /// Set controls of the sound from the outside, moving their sliders along.
    pub(in crate::ui) fn set_sound(
        &mut self,
        change: impl FnOnce(&mut Preferences),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_undo_sound();
        change(&mut self.preferences);
        self.initialize_sound(window, cx);
        self.persist_modes();
        cx.notify();
    }

    /// Change the sound at once and remember it.
    pub(in crate::ui) fn change_effects(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Effects),
    ) {
        self.clear_undo_sound();
        change(&mut self.preferences.audio_effects);
        self.send_audio(AudioCommand::Effects(
            self.preferences.audio_effects.clone(),
        ));
        self.persist_modes();
        cx.notify();
    }
}
