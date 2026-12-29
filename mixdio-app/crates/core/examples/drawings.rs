// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Writes the covers that Mixdio draws as pictures, for the website:
//! `cargo run -p mixdio-core --example drawings -- <folder> <edge> <variation>...`

use mixdio_core::drawing::{Drawing, Style};

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(arguments.next().unwrap_or_else(|| ".".into()));
    let edge = arguments.next().map_or(Ok(512), |edge| edge.parse())?;
    std::fs::create_dir_all(&folder)?;
    for (set, variation) in arguments.enumerate() {
        for style in Style::ALL {
            let name = format!("{}-{}.png", style.name().to_lowercase(), set + 1);
            let cover = Drawing::new(style, variation.parse()?).paint(edge);
            cover.save(folder.join(name))?;
        }
    }
    Ok(())
}
