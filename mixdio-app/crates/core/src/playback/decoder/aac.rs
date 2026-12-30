// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Every kind of AAC that music comes in.
//!
//! The decoder Symphonia brings reads the plain kind in one or two channels. Videos and web radio
//! are often saved as HE-AAC, films have more channels, and calls use the low-delay kinds.

use rusty_aac::{
    Error,
    config::{self, StreamConfig},
    decode::Decoder,
};
use symphonia_core::{
    audio::{
        AsGenericAudioBufferRef, Audio, AudioBuffer, AudioMut, AudioSpec, Channels,
        GenericAudioBufferRef,
    },
    codecs::{
        CodecInfo,
        audio::{
            AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
            well_known::{
                CODEC_ID_AAC,
                profiles::{CODEC_PROFILE_AAC_LTP, CODEC_PROFILE_AAC_MAIN},
            },
        },
        registry::{RegisterableAudioDecoder, SupportedAudioCodec},
    },
    errors::{Result, decode_error, unsupported_error},
    packet::PacketRef,
    support_audio_codec,
};

const MAIN: u8 = 1;
const LOW_COMPLEXITY: u8 = 2;
const LONG_TERM: u8 = 4;

pub(super) struct AacDecoder {
    params: AudioCodecParameters,
    config: StreamConfig,
    decoder: Decoder,
    /// The first packet. HE-AAC describes its upper half there, and then only now and then.
    opening: Option<(i64, Box<[u8]>)>,
    /// Nothing was decoded since the start, or since going somewhere else.
    fresh: bool,
    out: AudioBuffer<f32>,
}

impl AacDecoder {
    fn try_new(params: &AudioCodecParameters) -> Result<Self> {
        let config = match params.extra_data.as_deref() {
            Some(described) => match config::parse(described) {
                Ok(config) => config,
                Err(error) => {
                    log::debug!("AAC setup: {error}");
                    return unsupported_error("this kind of AAC");
                }
            },
            None => Self::undescribed(params)?,
        };
        Ok(Self {
            params: params.clone(),
            decoder: start(&config)?,
            config,
            opening: None,
            fresh: true,
            out: AudioBuffer::default(),
        })
    }

    /// Streams without a container around them only say the rate, the channels, and the profile.
    fn undescribed(params: &AudioCodecParameters) -> Result<StreamConfig> {
        let Some(rate) = params.sample_rate else {
            return unsupported_error("AAC of an unknown rate");
        };
        let kind = match params.profile {
            Some(CODEC_PROFILE_AAC_MAIN) => MAIN,
            Some(CODEC_PROFILE_AAC_LTP) => LONG_TERM,
            _ => LOW_COMPLEXITY,
        };
        let layout = match params.channels.as_ref().map_or(0, Channels::count) {
            count @ 1..=6 => count as u8,
            8 => 7,
            // Found out from what the first packet holds.
            _ => 0,
        };
        Ok(StreamConfig::lc(kind, rate, layout))
    }

    fn decode_packet(&mut self, packet: &PacketRef<'_>) -> Result<()> {
        let at = packet.pts.get();
        if self.fresh {
            match &self.opening {
                None => self.opening = Some((at, packet.data.into())),
                Some((first, opening)) if *first != at => {
                    // Its sound is not wanted here, only what it says about the packets after it.
                    let _ = self.decoder.decode(opening, None);
                }
                Some(_) => {}
            }
            self.fresh = false;
        }
        let sound = match self.decoder.decode(packet.data, None) {
            Ok(sound) => sound,
            Err(Error::Again | Error::Eof) => return Ok(()),
            Err(error) => {
                log::debug!("AAC packet: {error}");
                return decode_error("aac: damaged packet");
            }
        };
        let channels = usize::from(sound.channels);
        let frames = sound.frames();
        if channels == 0 || frames == 0 {
            return Ok(());
        }
        if self.out.spec().rate() != sound.sample_rate
            || self.out.spec().channels().count() != channels
            || self.out.capacity() < frames
        {
            let spec = AudioSpec::new(sound.sample_rate, Channels::Discrete(sound.channels));
            self.out = AudioBuffer::new(spec, frames);
        }
        self.out.render_uninit(Some(frames));
        for channel in 0..channels {
            let Some(plane) = self.out.plane_mut(channel) else {
                continue;
            };
            let samples = sound.samples[channel..].iter().step_by(channels);
            for (to, from) in plane.iter_mut().zip(samples) {
                *to = *from;
            }
        }
        Ok(())
    }
}

fn start(config: &StreamConfig) -> Result<Decoder> {
    Decoder::with_stream_config(config.clone()).or_else(|error| {
        log::debug!("AAC setup: {error}");
        unsupported_error("this kind of AAC")
    })
}

impl AudioDecoder for AacDecoder {
    fn reset(&mut self) {
        if let Ok(decoder) = start(&self.config) {
            self.decoder = decoder;
        }
        self.fresh = true;
        self.out.clear();
    }

    fn codec_info(&self) -> &CodecInfo {
        &Self::supported_codecs()[0].info
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        self.out.clear();
        self.decode_packet(packet)?;
        Ok(self.out.as_generic_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.out.as_generic_audio_buffer_ref()
    }
}

impl RegisterableAudioDecoder for AacDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        _: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        Ok(Box::new(Self::try_new(params)?))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        &[support_audio_codec!(
            CODEC_ID_AAC,
            "aac",
            "Advanced Audio Coding"
        )]
    }
}
