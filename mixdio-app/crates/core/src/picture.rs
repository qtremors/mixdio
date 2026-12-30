// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Reading and writing the picture formats Mixdio supports, with limits for hostile files.
//!
//! Naming the formats keeps readers and writers for every other one out of the program.

use anyhow::{Result, bail};
use image::{
    DynamicImage, ImageDecoder, Limits,
    codecs::{
        jpeg::JpegDecoder,
        png::{CompressionType, FilterType, PngDecoder, PngEncoder},
        webp::WebPDecoder,
    },
};
use std::{io::Cursor, path::Path};

/// File extensions of these formats.
pub const EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    limits
}

pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    fn read(mut decoder: impl ImageDecoder) -> Result<DynamicImage> {
        decoder.set_limits(limits())?;
        Ok(DynamicImage::from_decoder(decoder)?)
    }
    let input = Cursor::new(bytes);
    if bytes.starts_with(PNG_SIGNATURE) {
        read(PngDecoder::with_limits(input, limits())?)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        read(JpegDecoder::new(input)?)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        read(WebPDecoder::new(input)?)
    } else {
        bail!("Pictures must be JPEG, PNG, or WebP")
    }
}

/// Decode a file of at most [`MAX_BYTES`].
pub fn open(path: &Path) -> Result<DynamicImage> {
    decode(&read_file(path)?)
}

pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        bail!("Artwork must be 20 MiB or smaller");
    }
    Ok(bytes)
}

pub fn encode_png(image: &DynamicImage) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Adaptive);
    image.write_with_encoder(encoder)?;
    Ok(bytes)
}

/// Whether a PNG has its header, size, and end, so an interrupted write is noticed cheaply.
pub(crate) fn is_complete_png(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let check = || -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        // The signature, then the first chunk: its length, name, width, and height.
        let mut start = [0_u8; 24];
        file.read_exact(&mut start)?;
        let mut end = [0_u8; 12];
        file.seek(SeekFrom::End(-12))?;
        file.read_exact(&mut end)?;
        let side = |bytes: &[u8]| bytes.iter().any(|byte| *byte != 0);
        Ok(start.starts_with(PNG_SIGNATURE)
            && &start[12..16] == b"IHDR"
            && side(&start[16..20])
            && side(&start[20..24])
            && end == *b"\x00\x00\x00\x00IEND\xae\x42\x60\x82")
    };
    check().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_survive_and_everything_else_is_refused() {
        let image = DynamicImage::from(image::RgbImage::from_fn(20, 10, |x, y| {
            image::Rgb([x as u8, y as u8, 7])
        }));
        let png = encode_png(&image).unwrap();
        assert_eq!(decode(&png).unwrap().into_rgb8(), image.to_rgb8());
        assert!(decode(b"GIF89a").is_err());
        assert!(decode(&png[..40]).is_err());

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cover.png");
        std::fs::write(&path, &png).unwrap();
        assert!(is_complete_png(&path));
        std::fs::write(&path, &png[..png.len() - 1]).unwrap();
        assert!(!is_complete_png(&path));
    }
}
