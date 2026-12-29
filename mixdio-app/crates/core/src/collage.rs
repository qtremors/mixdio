// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Covers of playlists that are put together from the albums inside.
//!
//! What is chosen is only an arrangement and an order, so the picture follows the playlist as its
//! tracks change. With the covers at hand it becomes a path that names them all, and whatever
//! shows covers shows that path as one picture.

use crate::{drawing, picture};
use image::RgbImage;
use std::path::{Path, PathBuf};

const PREFIX: &str = "collage:";
/// Between the parts of a path that names covers. No file can have it in its name.
const SEPARATOR: char = '\0';
/// As many covers as a playlist keeps to choose from.
pub const MOST: usize = 36;

/// How covers share the square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    One,
    Halves,
    Thirds,
    Four,
    /// A large one with five around it.
    Six,
    Nine,
}

/// A part of the square, in steps of its grid: left, top, width, height.
type Cell = [u32; 4];

impl Layout {
    pub const ALL: [Self; 6] = [
        Self::Four,
        Self::Nine,
        Self::Six,
        Self::Thirds,
        Self::Halves,
        Self::One,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::One => "one album",
            Self::Halves => "two albums",
            Self::Thirds => "three albums",
            Self::Four => "four albums",
            Self::Six => "a large and five small albums",
            Self::Nine => "nine albums",
        }
    }

    /// How many different covers it takes.
    pub fn covers(self) -> usize {
        self.cells().1.len()
    }

    /// The steps on each side, and who gets which of them.
    fn cells(self) -> (u32, &'static [Cell]) {
        match self {
            Self::One => (1, &[[0, 0, 1, 1]]),
            Self::Halves => (2, &[[0, 0, 1, 2], [1, 0, 1, 2]]),
            Self::Thirds => (3, &[[0, 0, 1, 3], [1, 0, 1, 3], [2, 0, 1, 3]]),
            Self::Four => (2, &[[0, 0, 1, 1], [1, 0, 1, 1], [0, 1, 1, 1], [1, 1, 1, 1]]),
            Self::Six => (
                3,
                &[
                    [0, 0, 2, 2],
                    [2, 0, 1, 1],
                    [2, 1, 1, 1],
                    [0, 2, 1, 1],
                    [1, 2, 1, 1],
                    [2, 2, 1, 1],
                ],
            ),
            Self::Nine => (
                3,
                &[
                    [0, 0, 1, 1],
                    [1, 0, 1, 1],
                    [2, 0, 1, 1],
                    [0, 1, 1, 1],
                    [1, 1, 1, 1],
                    [2, 1, 1, 1],
                    [0, 2, 1, 1],
                    [1, 2, 1, 1],
                    [2, 2, 1, 1],
                ],
            ),
        }
    }

    fn numbered(number: &str) -> Option<Self> {
        let covers: usize = number.parse().ok()?;
        Self::ALL.into_iter().find(|it| it.covers() == covers)
    }
}

/// An arrangement of whatever covers there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Collage {
    pub layout: Layout,
    /// The order of the covers: that of the playlist for 0, and another for every other number.
    pub variation: u32,
}

impl Collage {
    pub fn path(self) -> PathBuf {
        format!("{PREFIX}{}-{}", self.layout.covers(), self.variation).into()
    }

    /// The choice a path stands for, unless it is something else.
    pub fn from_path(path: &Path) -> Option<Self> {
        let (layout, variation) = path.to_str()?.strip_prefix(PREFIX)?.split_once('-')?;
        Some(Self {
            layout: Layout::numbered(layout)?,
            variation: variation.parse().ok()?,
        })
    }

    /// The path of the picture made of these different covers. If there are too few by now, an
    /// arrangement of fewer takes its place.
    pub fn of(self, covers: &[PathBuf]) -> Option<PathBuf> {
        let mut covers: Vec<&str> = covers.iter().filter_map(|path| path.to_str()).collect();
        let layout = if self.layout.covers() <= covers.len() {
            self.layout
        } else {
            Layout::ALL
                .into_iter()
                .filter(|layout| layout.covers() <= covers.len())
                .max_by_key(|layout| layout.covers())?
        };
        if self.variation > 0 {
            // Each cover has its own place in the order, so a new one leaves the others in theirs.
            let salt = self.variation;
            covers.sort_by_key(|cover| drawing::fingerprint(&format!("{salt} {cover}")));
        }
        covers.truncate(layout.covers());
        if let [only] = covers[..] {
            return Some(only.into());
        }
        let mut path = format!("{PREFIX}{}", covers.len());
        for cover in covers {
            path.push(SEPARATOR);
            path.push_str(cover);
        }
        Some(path.into())
    }
}

/// Paint the picture of a path from [`Collage::of`]. Other paths have none.
pub fn paint(path: &Path, edge: u32) -> Option<RgbImage> {
    let mut parts = path.to_str()?.strip_prefix(PREFIX)?.split(SEPARATOR);
    let (steps, cells) = Layout::numbered(parts.next()?)?.cells();
    let mut whole = RgbImage::new(edge, edge);
    for (cell, cover) in cells.iter().zip(parts) {
        let [left, top, width, height] = cell.map(|step| step * edge / steps);
        // The last cell of a row or column takes what rounding left over.
        let reach = |step: u32, size: u32, from: u32| {
            if step == steps { edge - from } else { size }
        };
        let width = reach(cell[0] + cell[2], width, left).max(1);
        let height = reach(cell[1] + cell[3], height, top).max(1);
        let part = part(Path::new(cover), width, height);
        image::imageops::replace(&mut whole, &part, left.into(), top.into());
    }
    Some(whole)
}

/// The middle of a cover in the shape of its cell.
fn part(cover: &Path, width: u32, height: u32) -> RgbImage {
    let longest = width.max(height);
    let image = match drawing::Drawing::from_path(cover) {
        Some(drawing) => drawing.paint(longest),
        None => match picture::open(cover) {
            Ok(image) => image.into_rgb8(),
            // One missing file should not take the others along.
            Err(_) => drawing::Drawing::for_name(&cover.to_string_lossy()).paint(longest),
        },
    };
    let (full_width, full_height) = image.dimensions();
    let (wide, high) = (u64::from(width), u64::from(height));
    let (used_width, used_height) = if u64::from(full_width) * high > u64::from(full_height) * wide
    {
        ((u64::from(full_height) * wide / high) as u32, full_height)
    } else {
        (full_width, (u64::from(full_width) * high / wide) as u32)
    };
    let (used_width, used_height) = (used_width.max(1), used_height.max(1));
    let middle = image::imageops::crop_imm(
        &image,
        (full_width - used_width) / 2,
        (full_height - used_height) / 2,
        used_width,
        used_height,
    );
    if used_width >= width && used_height >= height {
        image::imageops::thumbnail(&*middle, width, height)
    } else {
        let filter = image::imageops::FilterType::Triangle;
        image::imageops::resize(&*middle, width, height, filter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{Drawing, Style};

    fn covers(count: u32) -> Vec<PathBuf> {
        let drawing = |number| Drawing::new(Style::Overlap, number).path();
        (0..count).map(drawing).collect()
    }

    #[test]
    fn every_layout_fills_the_square_once() {
        for layout in Layout::ALL {
            let (steps, cells) = layout.cells();
            let mut filled = vec![0; (steps * steps) as usize];
            for [left, top, width, height] in cells {
                for row in *top..top + height {
                    for column in *left..left + width {
                        filled[(row * steps + column) as usize] += 1;
                    }
                }
            }
            assert!(filled.iter().all(|times| *times == 1), "{layout:?}");
            let choice = Collage {
                layout,
                variation: 7,
            };
            assert_eq!(Collage::from_path(&choice.path()), Some(choice));
        }
        for path in ["", "cover.png", "collage:5-0", "collage:4", "collage:4-x"] {
            assert_eq!(Collage::from_path(Path::new(path)), None, "{path}");
        }
    }

    #[test]
    fn covers_keep_their_order_until_shuffled_and_make_room_for_new_ones() {
        let collage = |layout, variation| Collage { layout, variation };
        let all = covers(12);
        let named = |path: PathBuf| -> Vec<PathBuf> {
            let path = path.to_str().unwrap().to_owned();
            path.split(SEPARATOR).skip(1).map(PathBuf::from).collect()
        };
        let in_order = collage(Layout::Four, 0).of(&all).unwrap();
        assert_eq!(named(in_order), all[..4]);
        let before = named(collage(Layout::Nine, 3).of(&all[..11]).unwrap());
        let after = named(collage(Layout::Nine, 3).of(&all).unwrap());
        assert_ne!(before, all[..9]);
        let kept: Vec<_> = before.iter().filter(|it| after.contains(it)).collect();
        let still: Vec<_> = after.iter().filter(|it| before.contains(it)).collect();
        assert_eq!(kept, still);
        assert!(kept.len() >= 8);
        // Too few for the choice: the largest that they fill, a single cover, or nothing.
        let fewer = collage(Layout::Nine, 0).of(&all[..5]).unwrap();
        assert_eq!(named(fewer), all[..4]);
        assert_eq!(
            collage(Layout::Nine, 0).of(&all[..1]).as_ref(),
            Some(&all[0])
        );
        assert_eq!(collage(Layout::One, 0).of(&[]), None);
    }

    #[test]
    fn a_collage_is_painted_at_any_size_even_if_a_cover_is_gone() {
        let mut some = covers(8);
        some.push("/nowhere/cover.png".into());
        for layout in [Layout::Halves, Layout::Thirds, Layout::Six, Layout::Nine] {
            let choice = Collage {
                layout,
                variation: 0,
            };
            let path = choice.of(&some).unwrap();
            for edge in [1, 20, 97, 256] {
                let picture = paint(&path, edge).unwrap();
                assert_eq!(picture.dimensions(), (edge, edge));
                let black = picture.pixels().filter(|pixel| pixel.0 == [0; 3]).count();
                assert!(edge < 97 || black < 50, "{layout:?} at {edge}");
            }
        }
        assert!(paint(&covers(1)[0], 20).is_none());
    }
}
