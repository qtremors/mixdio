// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Covers that Mixdio draws itself, for playlists, mixes, and albums that have none.
//!
//! A cover is only a style, a set of colors, and a number that varies it. Every pixel follows from
//! those, so nothing is stored and each size is sharp.

use std::path::{Path, PathBuf};

type Color = [f32; 3];

/// Colors from dark to light.
const PALETTES: [[u32; 5]; 11] = [
    [0x0b1035, 0x3a2a78, 0xd9598c, 0xffb48a, 0xfff0d6],
    [0x0a0612, 0x40104f, 0xb3125f, 0xff5c5c, 0xffd3a1],
    [0x14231f, 0x2f5d50, 0x8fae7a, 0xe9c98d, 0xfbf0da],
    [0x070420, 0x2b1a8f, 0x8a2be2, 0xff4fa3, 0x45d4ff],
    [0x1d1a16, 0x2a7f86, 0xd6452b, 0xf2a541, 0xf6ead4],
    [0x0a1322, 0x1c3557, 0x4a7ba6, 0xf3d9a4, 0xfff7e6],
    [0x2a0a1e, 0x8c1c4a, 0xe8517a, 0xffb199, 0xffe9d6],
    [0x081226, 0x0f4c81, 0x19b5a5, 0xf9d65c, 0xff6f61],
    [0x1b1210, 0x5a2a1a, 0xc9772c, 0xf0c05a, 0xfff2d0],
    [0x10222b, 0x1f4e5f, 0x79a8a9, 0xaacfd0, 0xf4f7f7],
    [0x264653, 0x2a9d8f, 0xef6351, 0xf7b267, 0xfbf3e4],
];

const PREFIX: &str = "drawn:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Bloom,
    Shore,
    Hills,
    Shapes,
    Sunset,
    Rings,
    Glass,
    Night,
    Overlap,
    Arcs,
    Glow,
    Contours,
}

impl Style {
    pub const ALL: [Self; 12] = [
        Self::Bloom,
        Self::Shore,
        Self::Hills,
        Self::Shapes,
        Self::Sunset,
        Self::Rings,
        Self::Glass,
        Self::Night,
        Self::Overlap,
        Self::Arcs,
        Self::Glow,
        Self::Contours,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Bloom => "Bloom",
            Self::Shore => "Shore",
            Self::Hills => "Hills",
            Self::Shapes => "Shapes",
            Self::Sunset => "Sunset",
            Self::Rings => "Rings",
            Self::Glass => "Glass",
            Self::Night => "Night",
            Self::Overlap => "Overlap",
            Self::Arcs => "Arcs",
            Self::Contours => "Contours",
            Self::Glow => "Glow",
        }
    }
}

/// One cover. It travels as a path, so that whatever shows covers shows these as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawing {
    style: Style,
    palette: usize,
    seed: u32,
}

impl Drawing {
    /// Another look for the same style with each number.
    pub fn new(style: Style, variation: u32) -> Self {
        // Neighbors differ in their colors, both in style and in variation.
        let palette = (variation as usize % PALETTES.len() + style as usize * 4) % PALETTES.len();
        Self {
            style,
            palette,
            seed: scramble(variation.wrapping_mul(31).wrapping_add(style as u32)) >> 8,
        }
    }

    /// The cover that something without one gets, always the same for the same name.
    pub fn for_name(name: &str) -> Self {
        let hash = fingerprint(name);
        // Fine lines blur in a sidebar, so the last style is only there to be chosen.
        let styles = &Style::ALL[..Style::ALL.len() - 1];
        Self::new(styles[hash as usize % styles.len()], hash >> 4)
    }

    pub fn for_album(album_artist: &str, album: &str) -> Self {
        Self::for_name(&format!("album:{album_artist}\n{album}"))
    }

    pub fn path(self) -> PathBuf {
        let Self {
            style,
            palette,
            seed,
        } = self;
        format!("{PREFIX}{}-{palette}-{seed}", style as usize).into()
    }

    /// The cover a path stands for, unless it is the path of a file.
    pub fn from_path(path: &Path) -> Option<Self> {
        let mut parts = path.to_str()?.strip_prefix(PREFIX)?.split('-');
        let style = *Style::ALL.get(parts.next()?.parse::<usize>().ok()?)?;
        let palette = parts.next()?.parse().ok()?;
        let seed = parts.next()?.parse().ok()?;
        (palette < PALETTES.len() && parts.next().is_none()).then_some(Self {
            style,
            palette,
            seed,
        })
    }

    /// Paint it with `edge` pixels on each side.
    pub fn paint(self, edge: u32) -> image::RgbImage {
        let brush = Brush::new(self, edge);
        image::RgbImage::from_fn(edge, edge, |column, row| {
            let at = |place: u32| (place as f32 + 0.5) / edge as f32;
            let color = brush.color(self.style, at(column), at(row));
            // Grain, like print. It also keeps soft gradients from showing steps.
            let grain = unit(self.seed ^ 0x5bd1, column as i32, row as i32) * 7. - 3.5;
            image::Rgb(color.map(|part| (part * 255. + grain).clamp(0., 255.) as u8))
        })
    }
}

/// A number that stays with a text, also in later versions.
pub(crate) fn fingerprint(text: &str) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for byte in text.bytes() {
        hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    }
    scramble(hash)
}

fn scramble(value: u32) -> u32 {
    let value = (value ^ (value >> 16)).wrapping_mul(0x7feb_352d);
    let value = (value ^ (value >> 15)).wrapping_mul(0x846c_a68b);
    value ^ (value >> 16)
}

/// A number from 0 to 1 that belongs to a place.
fn unit(seed: u32, x: i32, y: i32) -> f32 {
    let place = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    (scramble(seed ^ place) >> 8) as f32 / (1 << 24) as f32
}

fn mix(from: Color, to: Color, part: f32) -> Color {
    let part = part.clamp(0., 1.);
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part)
}

fn shade(color: Color, light: f32) -> Color {
    color.map(|part| part * light)
}

/// A color on the way through several.
fn ramp(colors: &[Color], place: f32) -> Color {
    let place = place.clamp(0., 1.) * (colors.len() - 1) as f32;
    let first = (place as usize).min(colors.len() - 2);
    mix(colors[first], colors[first + 1], place - first as f32)
}

/// Clouds between 0 and 1, soft at low detail.
fn clouds(seed: u32, x: f32, y: f32) -> f32 {
    let (mut total, mut weight, mut scale) = (0., 0.5, 1.);
    for octave in 0..4 {
        let (px, py) = (x * scale, y * scale);
        let (left, top) = (px.floor(), py.floor());
        let ease = |part: f32| part * part * (3. - 2. * part);
        let (h, v) = (ease(px - left), ease(py - top));
        let corner = |dx: i32, dy: i32| unit(seed + octave, left as i32 + dx, top as i32 + dy);
        let upper = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * h;
        let lower = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * h;
        total += (upper + (lower - upper) * v) * weight;
        weight *= 0.5;
        scale *= 2.;
    }
    total / 0.9375
}

struct Brush {
    colors: [Color; 5],
    seed: u32,
    /// Numbers from 0 to 1 to vary the design with.
    vary: [f32; 24],
    /// Pixels in the full width, to soften edges by one of them.
    edge: f32,
}

impl Brush {
    fn new(drawing: Drawing, edge: u32) -> Self {
        Self {
            colors: PALETTES[drawing.palette].map(|color| {
                [color >> 16, color >> 8, color].map(|part| (part & 255) as f32 / 255.)
            }),
            seed: drawing.seed,
            vary: std::array::from_fn(|i| unit(drawing.seed, i as i32, 977)),
            edge: edge as f32,
        }
    }

    /// How much of a pixel is inside, for its distance to the outline (positive inside).
    fn inside(&self, distance: f32) -> f32 {
        (distance * self.edge + 0.5).clamp(0., 1.)
    }

    fn disc(&self, x: f32, y: f32, radius: f32) -> f32 {
        self.inside(radius - x.hypot(y))
    }

    fn color(&self, style: Style, x: f32, y: f32) -> Color {
        match style {
            Style::Bloom => self.bloom(x, y),
            Style::Shore => self.shore(x, y),
            Style::Hills => self.hills(x, y),
            Style::Shapes => self.shapes(x, y),
            Style::Sunset => self.sunset(x, y),
            Style::Rings => self.rings(x, y),
            Style::Glass => self.glass(x, y),
            Style::Night => self.night(x, y),
            Style::Overlap => self.overlap(x, y),
            Style::Arcs => self.arcs(x, y),
            Style::Contours => self.contours(x, y),
            Style::Glow => self.glow(x, y),
        }
    }

    /// Petals in layers around the middle.
    fn bloom(&self, x: f32, y: f32) -> Color {
        let (dx, dy) = (x - 0.5, y - 0.5);
        let (angle, distance) = (dy.atan2(dx), dx.hypot(dy));
        let petals = 3. + (self.vary[0] * 3.).floor();
        let twist = 0.35 + self.vary[1] * 0.5;
        let mut color = self.colors[0];
        for layer in 0..7 {
            let layer = layer as f32;
            let wave = (angle * petals + layer * twist * petals * 0.5).cos().abs();
            let outline = (0.62 - layer * 0.08) * (0.72 + 0.28 * wave);
            let petal = ramp(&self.colors[1..], layer / 7. + distance / outline * 0.32);
            color = mix(color, petal, self.inside(outline - distance));
        }
        color
    }

    /// A low sun over water.
    fn shore(&self, x: f32, y: f32) -> Color {
        let [night, deep, warm, glow, light] = self.colors;
        let coast = 0.58;
        let middle = 0.36 + self.vary[0] * 0.28;
        if y < coast {
            let sun = (x - middle).hypot(y - 0.5);
            let sky = ramp(&[night, deep, warm, glow], y / 0.62);
            let sky = mix(sky, light, (-(sun / 0.3).powi(2)).exp() * 0.7);
            return mix(sky, light, self.inside(0.135 - sun));
        }
        let depth = y - coast;
        let water = ramp(&[warm, deep, night], depth / 0.42);
        let swell = clouds(self.seed, x * 6., y * 6.) * 7.;
        let ripple = ((9. / (depth + 0.035) + swell).sin() * 0.5 + 0.35).clamp(0., 1.);
        let path = (-((x - middle) / (0.07 + depth * 0.55)).powi(2)).exp();
        mix(water, glow, ripple * path)
    }

    /// Ridges behind one another in the haze.
    fn hills(&self, x: f32, y: f32) -> Color {
        let [dark, deep, middle, haze, light] = self.colors;
        let mut color = ramp(&[light, haze, middle], y / 0.8);
        let sun = (x - 0.2 - self.vary[0] * 0.6, y - 0.2 - self.vary[1] * 0.12);
        color = mix(color, light, self.disc(sun.0, sun.1, 0.085));
        for row in 0..6 {
            let part = row as f32 / 5.;
            let line = clouds(self.seed + row * 13, x * (2.2 + part), row as f32 * 7.3);
            let crest = 0.4 + 0.56 * part - (line - 0.5) * 0.5;
            let fog = (1. - (y - crest) * 4.).clamp(0., 1.) * 0.12;
            let ridge = ramp(&[middle, deep, dark], part);
            let ridge = mix(ridge, haze, (1. - part) * 0.22 + fog * (1. - part));
            color = mix(color, ridge, self.inside(y - crest));
        }
        color
    }

    /// Plain shapes in squares.
    fn shapes(&self, x: f32, y: f32) -> Color {
        let (column, row) = ((x * 3.) as usize, (y * 3.) as usize);
        let cell = (row.min(2) * 3 + column.min(2)) as i32;
        let (u, v) = (x * 3. - column as f32 - 0.5, y * 3. - row as f32 - 0.5);
        let pick = |what: i32| (unit(self.seed + 5, cell, what) * 4096.) as usize;
        let ground = (cell as usize * 2 + self.seed as usize + pick(0) % 2) % 5;
        let shape = self.colors[(ground + 1 + pick(1) % 4) % 5];
        // Turned by quarters, so that few shapes make many patterns.
        let (u, v) = match pick(2) % 4 {
            0 => (u, v),
            1 => (v, -u),
            2 => (-u, -v),
            _ => (-v, u),
        };
        let inside = match pick(3) % 5 {
            0 => 0.34 - u.hypot(v),
            1 => 1. - (u + 0.5).hypot(v + 0.5),
            2 => (0.5 - u.hypot(v - 0.)).min(v),
            3 => u - v,
            _ => ((v + 0.5) * 5. % 1. - 0.5).abs() / 5. - 0.05,
        };
        mix(self.colors[ground], shape, self.inside(inside / 3.))
    }

    /// A striped sun.
    fn sunset(&self, x: f32, y: f32) -> Color {
        let [night, deep, warm, glow, light] = self.colors;
        let distance = (x - 0.5).hypot(y - 0.48);
        let sky = ramp(&[night, deep, warm], y);
        let sky = mix(sky, warm, (-(distance / 0.42).powi(2)).exp() * 0.45);
        let bands = 13. + (self.vary[0] * 7.).floor();
        let from = 0.4 + self.vary[1] * 0.1;
        let gap = ((y - from) * 1.35).clamp(0., 1.);
        let band = (y - from).max(0.) * bands;
        let open = self.inside((band.fract() - gap) / bands);
        let disc = ramp(&[light, glow, warm], (y - 0.16) / 0.64);
        let cut = if y > from { open } else { 1. };
        mix(sky, disc, self.inside(0.32 - distance) * cut)
    }

    /// Turned metal, each ring catching the light elsewhere.
    fn rings(&self, x: f32, y: f32) -> Color {
        let distance = (x - 0.5).hypot(y - 0.5);
        let place = distance * (15. + self.vary[0] * 6.);
        let turn = (y - 0.5).atan2(x - 0.5) / std::f32::consts::TAU;
        let turn = (turn + place.floor() * (0.1 + self.vary[1] * 0.12)).rem_euclid(1.);
        let tone = (turn * 2. - 1.).abs() * (1.05 - distance * 0.9);
        let groove = 0.44 - (place.fract() - 0.5).abs();
        let ring = self.inside(groove / 18.) * self.inside(0.655 - distance);
        mix(self.colors[0], ramp(&self.colors, tone), ring)
    }

    /// Soft lights of every color.
    fn glow(&self, x: f32, y: f32) -> Color {
        let mut color = self.colors[0];
        for light in 0..6 {
            let part = |i: usize| self.vary[light * 3 + i];
            let reach = 0.25 + part(2) * 0.25;
            let distance = (x - part(0)).hypot(y - part(1)) / reach;
            let strength = (-distance * distance * 2.).exp();
            color = mix(color, self.colors[light % 4 + 1], strength);
        }
        color
    }

    /// The lights, seen through ribbed glass.
    fn glass(&self, x: f32, y: f32) -> Color {
        let ribs = 10. + (self.vary[23] * 8.).floor();
        let rib = (x * ribs).floor();
        let across = x * ribs - rib;
        let bend = (across - 0.5) * (across - 0.5).abs() * 1.5;
        let behind = self.glow(((rib + 0.5) / ribs + bend).clamp(0., 1.), y);
        shade(behind, 0.78 + 0.36 * across)
    }

    /// The moon over a town.
    fn night(&self, x: f32, y: f32) -> Color {
        let [dark, deep, middle, light, bright] = self.colors;
        let mut color = ramp(&[dark, deep, middle], y.powf(1.4));
        let (column, row) = ((x * 60.).floor(), (y * 60.).floor());
        let star = unit(self.seed, column as i32, row as i32);
        if star > 0.955 {
            let (dx, dy) = (x - (column + 0.5) / 60., y - (row + 0.5) / 60.);
            let shine = self.disc(dx, dy, 0.0011 + (star - 0.955) * 0.03);
            color = mix(color, bright, shine * 0.8);
        }
        let moon = (x - 0.32 - self.vary[0] * 0.36).hypot(y - 0.38);
        color = mix(color, light, (-(moon / 0.34).powi(2)).exp() * 0.5);
        color = mix(color, light, self.inside(0.16 - moon));

        let house = (x * 11.).floor();
        let wide = x * 11. - house;
        let roof = 0.86 - unit(self.seed + 3, house as i32, 0) * 0.19;
        if y > roof {
            let (column, row) = ((wide * 5.).floor(), ((y - roof) * 26.).floor());
            let (u, v) = ((wide * 5.).fract(), ((y - roof) * 26.).fract());
            let lit = unit(self.seed + house as u32, column as i32, row as i32) > 0.72;
            let glass = (0.25 - (u - 0.5).abs()).min(0.3 - (v - 0.5).abs());
            let pane = if lit && (1. ..4.).contains(&column) && row > 0. {
                self.inside(glass / 40.)
            } else {
                0.
            };
            color = mix(color, mix(dark, light, pane), self.inside(y - roof));
        }
        color
    }

    /// Sheets of colored film.
    fn overlap(&self, x: f32, y: f32) -> Color {
        let [dark, .., light] = self.colors;
        let mut color = light;
        let turn = self.vary[0] * std::f32::consts::TAU;
        for sheet in 0..3 {
            let angle = turn + sheet as f32 * std::f32::consts::TAU / 3.;
            let place = (x - 0.5 - angle.cos() * 0.165, y - 0.5 - angle.sin() * 0.165);
            let film = mix(self.colors[sheet + 1], dark, 0.05);
            let through = std::array::from_fn(|i| color[i] * film[i]);
            color = mix(color, through, self.disc(place.0, place.1, 0.29));
        }
        color
    }

    /// Fans in rows.
    fn arcs(&self, x: f32, y: f32) -> Color {
        let size = 1. / (3. + (self.vary[0] * 2.).floor());
        let mut color = self.colors[0];
        // Rows overlap downwards, so the one above shows only where the next leaves room.
        for row in 0..12 {
            let base = row as f32 * size * 0.5;
            if y > base {
                continue;
            }
            let shift = if row % 2 == 0 { 0. } else { 0.5 };
            let column = (x / size - shift).round() + shift;
            let distance = (x - column * size).hypot(y - base);
            for (ring, part) in [0.5, 0.39, 0.27, 0.15].into_iter().enumerate() {
                let fan = self.inside(part * size - distance);
                color = mix(color, self.colors[ring + 1], fan);
            }
        }
        color
    }

    /// Lines of equal height, as on a map.
    fn contours(&self, x: f32, y: f32) -> Color {
        let height = |x: f32, y: f32| clouds(self.seed, x * 2.6, y * 2.6) * 15.;
        let step = 1. / self.edge;
        let here = height(x, y);
        let slope =
            ((height(x + step, y) - here) / step).hypot((height(x, y + step) - here) / step);
        let away = (here - here.round()).abs() / slope.max(1.);
        let dark_ground = self.vary[0] > 0.5;
        let [first, .., last] = self.colors;
        let (ground, ink) = if dark_ground {
            (first, last)
        } else {
            (last, first)
        };
        let map = mix(ground, ink, self.inside(0.0016 - away) * 0.85);
        let spot = (x - 0.25 - self.vary[1] * 0.5, y - 0.25 - self.vary[2] * 0.5);
        mix(map, self.colors[2], self.disc(spot.0, spot.1, 0.09))
    }
}

#[cfg(test)]
mod tests {
    use super::{Drawing, Style};
    use std::path::Path;

    #[test]
    fn a_drawing_survives_as_a_path_and_files_are_none() {
        for style in Style::ALL {
            for variation in [0, 7, u32::MAX] {
                let drawing = Drawing::new(style, variation);
                assert_eq!(Drawing::from_path(&drawing.path()), Some(drawing));
            }
        }
        for other in [
            "cover.png",
            "/drawn:1-1-1",
            "drawn:",
            "drawn:99-0-0",
            "drawn:0-99-0",
        ] {
            assert_eq!(Drawing::from_path(Path::new(other)), None, "{other}");
        }
    }

    #[test]
    fn a_name_keeps_its_cover_and_names_differ() {
        assert_eq!(Drawing::for_name("a"), Drawing::for_name("a"));
        let mut covers: Vec<_> = (0..40)
            .map(|id| Drawing::for_name(&format!("playlist:{id}")).path())
            .collect();
        covers.sort();
        covers.dedup();
        assert!(covers.len() > 35, "{}", covers.len());
    }

    #[test]
    fn every_style_paints_a_picture_at_any_size() {
        for style in Style::ALL {
            for edge in [1, 64] {
                let picture = Drawing::new(style, 3).paint(edge);
                assert_eq!(picture.dimensions(), (edge, edge));
            }
            let picture = Drawing::new(style, 3).paint(64);
            let light = |pixel: &image::Rgb<u8>| pixel.0.iter().map(|part| u32::from(*part)).sum();
            let (low, high) = picture
                .pixels()
                .map(light)
                .fold((u32::MAX, 0), |(low, high), light: u32| {
                    (low.min(light), high.max(light))
                });
            assert!(high - low > 150, "{} is almost one color", style.name());
        }
    }
}
