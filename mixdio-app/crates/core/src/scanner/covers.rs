// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! The cache of cover pictures, and what the interface makes of them.

use crate::{collage, drawing::Drawing, file_io, model::Song, picture, playback::holding::Holder};
use anyhow::{Context, Result};
use std::{
    borrow::Borrow,
    collections::HashSet,
    hash::{Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// Longest side of a cached cover.
const EDGE: u32 = 512;

/// Whether a cover is there and complete. An interrupted write is repaired by the next scan.
pub(super) fn is_cached(path: &Path) -> bool {
    picture::is_complete_png(path)
}

/// Store a picture for display and return where it is.
pub(crate) fn cache_cover(bytes: &[u8], covers: &Path) -> Result<PathBuf> {
    let mut hash = crate::text::StableHasher::new();
    bytes.hash(&mut hash);
    let hash = hash.finish();
    let target = covers.join(format!("{hash:016x}.png"));
    // Album tracks usually embed the same picture. While one reader prepares it, others wait for
    // the result instead of repeating the work.
    static PREPARING: [Mutex<()>; 16] = [const { Mutex::new(()) }; 16];
    let _preparing = PREPARING[(hash % 16) as usize]
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !is_cached(&target) {
        let image = picture::decode(bytes)?;
        let image = if image.width() > EDGE || image.height() > EDGE {
            image.thumbnail(EDGE, EDGE)
        } else {
            image
        };
        std::fs::create_dir_all(covers)?;
        let mut temporary = tempfile::NamedTempFile::new_in(covers)?;
        temporary.write_all(&picture::encode_png(&image)?)?;
        file_io::replace(&target, temporary, &Holder::default())?;
    }
    Ok(target)
}

pub fn cleanup_covers<S: Borrow<Song>>(covers: &Path, songs: &[S]) -> Result<usize> {
    // Match by filename inside the covers directory so relative/symlinked MIXDIO_DATA_DIR
    // path form changes never purge referenced cache files.
    let used_names: HashSet<_> = songs
        .iter()
        .filter_map(|s| s.borrow().cover.as_ref())
        .filter_map(|p| p.file_name())
        .map(|n| n.to_os_string())
        .collect();
    let mut removed = 0;
    for entry in std::fs::read_dir(covers)? {
        let entry = entry?;
        let path = entry.path();
        // Delete only cache files created by this scanner, never arbitrary user files.
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if entry.file_type()?.is_file()
            && path.extension().is_some_and(|s| s == "png")
            && stem.len() == 16
            && stem.chars().all(|c| c.is_ascii_hexdigit())
            && !path
                .file_name()
                .is_some_and(|name| used_names.contains(name))
        {
            std::fs::remove_file(path)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Decoded artwork ready for display, with pixels in BGRA order.
pub struct CoverPixels {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Read the picture a path stands for, draw it, or put it together.
fn open(path: &Path, edge: u32) -> Result<image::DynamicImage> {
    if let Some(drawing) = Drawing::from_path(path) {
        return Ok(drawing.paint(edge).into());
    }
    if let Some(collage) = collage::paint(path, edge) {
        return Ok(collage.into());
    }
    picture::open(path).with_context(|| format!("Cannot decode {}", path.display()))
}

/// Decode a cached cover no larger than `edge` pixels per side.
pub fn load_cover_bgra(path: &Path, edge: u32) -> Result<CoverPixels> {
    let image = open(path, edge)?;
    let image = if image.width() > edge || image.height() > edge {
        image.thumbnail(edge, edge)
    } else {
        image
    };
    let image = image.into_rgba8();
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(CoverPixels {
        width,
        height,
        pixels,
    })
}

/// Extract a harmonious dominant accent color `(h, s, l)` (all in `0.0..=1.0`) from album artwork.
/// Uses a fast 24×24 downsample and saturation-weighted 24-bin hue clustering.
pub fn extract_cover_hsl(path: &Path) -> Option<(f32, f32, f32)> {
    let img = open(path, 48).ok()?;
    let small = img
        .resize_exact(24, 24, image::imageops::FilterType::Nearest)
        .to_rgb8();

    let mut bin_weight = [0.0f32; 24];
    let mut bin_h_sin = [0.0f32; 24];
    let mut bin_h_cos = [0.0f32; 24];
    let mut bin_s = [0.0f32; 24];
    let mut bin_l = [0.0f32; 24];

    for px in small.pixels() {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let l = (max + min) * 0.5;
        if delta < 0.06 || !(0.08..=0.92).contains(&l) {
            continue;
        }
        let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        if s < 0.14 {
            continue;
        }
        let h_deg = if (max - r).abs() < 1e-6 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max - g).abs() < 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        let bin = ((h_deg / 15.0).floor() as usize).min(23);
        let midtone = 1.0 - (l - 0.52).abs() * 1.3;
        let weight = s.powf(1.5) * midtone.max(0.15);
        let rad = h_deg.to_radians();
        bin_weight[bin] += weight;
        bin_h_sin[bin] += rad.sin() * weight;
        bin_h_cos[bin] += rad.cos() * weight;
        bin_s[bin] += s * weight;
        bin_l[bin] += l * weight;
    }

    let (best_bin, &best_w) = bin_weight
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    if best_w <= 0.05 {
        return None;
    }
    let h_rad = bin_h_sin[best_bin].atan2(bin_h_cos[best_bin]);
    let h = (h_rad.to_degrees().rem_euclid(360.0)) / 360.0;
    let s = (bin_s[best_bin] / best_w).clamp(0.32, 0.78);
    let l = (bin_l[best_bin] / best_w).clamp(0.38, 0.62);
    Some((h, s, l))
}
