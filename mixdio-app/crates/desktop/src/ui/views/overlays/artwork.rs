// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Choosing the cover of a playlist, mix, or artist: albums put together, one that Mixdio draws, or
//! a picture.

use super::*;
use crate::ui::file_tasks::FileTask;
use mixdio_core::{
    collage::{Collage, Layout},
    drawing::{Drawing, Style},
};

const GAP: f32 = 12.;
/// Room around a cover for what marks the chosen one.
const MARK: f32 = 5.;
/// Four drawings with their gaps fill the dialog, and so do three collages.
const DRAWING: f32 = 111.;
const COLLAGE: f32 = 152.;

/// A cover to choose, and what it is called.
struct Choice {
    name: String,
    /// What is stored, and what is shown. A collage is stored without the covers in it.
    stored: PathBuf,
    shown: PathBuf,
}

impl MusicApp {
    /// What the dialog shows first: the kind that is chosen now, or else albums, if there are enough
    /// to put together.
    pub(in crate::ui) fn first_covers(&self, page: &Page) -> CoverChoices {
        let key = actions::artwork_key(page).unwrap_or_default();
        let chosen = self.snapshot.artwork.get(&key);
        let collage = chosen.and_then(|path| Collage::from_path(path));
        let drawn = chosen.is_some_and(|path| Drawing::from_path(path).is_some());
        let enough = self.snapshot.covers_in(&key).len() >= Layout::Halves.covers();
        let albums = enough && !drawn;
        CoverChoices {
            albums,
            variation: match collage {
                Some(collage) if albums => collage.variation,
                _ if albums => 0,
                _ => any_variation(),
            },
        }
    }

    pub(super) fn cover_dialog(
        &self,
        page: &Page,
        choices: CoverChoices,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let Some(key) = actions::artwork_key(page) else {
            return Dialog::new();
        };
        let CoverChoices { albums, variation } = choices;
        let covers = self.snapshot.covers_in(&key);
        let (columns, size, offered): (usize, f32, Vec<Choice>) = if albums {
            (3, COLLAGE, collages(covers, variation))
        } else {
            (4, DRAWING, drawings(variation))
        };
        // The covers themselves line up with the text.
        let mut grid = div().m(px(-MARK)).flex().flex_col().gap(px(GAP));
        for (row, offered) in offered.chunks(columns).enumerate() {
            let mut tiles = div().flex().gap(px(GAP));
            for (column, choice) in offered.iter().enumerate() {
                let index = row * columns + column;
                tiles = tiles.child(self.cover_choice(index, choice, size, &key, window, cx));
            }
            grid = grid.child(tiles);
        }
        let kinds = (!covers.is_empty()).then(|| {
            let page = page.clone();
            let kinds = segments(
                "kind-of-cover",
                &["From its albums", "Drawn by Mixdio"],
                Some(usize::from(!albums)),
                move |this, kind, _, cx| {
                    let choices = CoverChoices {
                        albums: kind == 0,
                        variation: if kind == 0 { 0 } else { any_variation() },
                    };
                    this.overlay = Some(Overlay::Cover(page.clone(), choices));
                    cx.notify();
                },
                cx,
            );
            div().flex().child(kinds)
        });
        let chosen = self.snapshot.artwork.contains_key(&key);
        let picture = key.clone();
        let more = page.clone();
        // One album has nothing to swap places with.
        let others = !albums || covers.len() > 1;
        let options = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(others.then(|| {
                Button::new("other-covers")
                    .icon(Icon::new(IconName::Shuffle))
                    .label("Show others")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let choices = CoverChoices {
                            albums,
                            variation: variation.wrapping_add(1),
                        };
                        this.overlay = Some(Overlay::Cover(more.clone(), choices));
                        cx.notify();
                    }))
            }))
            .child(
                Button::new("own-cover")
                    .icon(Icon::new(IconName::Image))
                    .label("Use a picture…")
                    .disabled(self.picking_file)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick_file(FileTask::Artwork(picture.clone()));
                        this.close_overlay(window, cx);
                    })),
            )
            .children(chosen.then(|| {
                Button::new("no-cover").label("Reset").on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.send_library(LibraryCommand::SetArtwork(key.clone(), None));
                        this.close_overlay(window, cx);
                    },
                ))
            }));
        let title = self.page_title(page);
        let explanation = if albums {
            format!("Put together from the albums in {title}. It follows when they change.")
        } else {
            format!("Mixdio drew these for {title}. Show others until one fits.")
        };
        Dialog::new()
            .child(dialog_title("Choose a cover"))
            .children(kinds)
            .child(hint(explanation, cx).text_sm())
            .child(grid)
            .child(options)
    }

    fn cover_choice(
        &self,
        index: usize,
        choice: &Choice,
        size: f32,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let current = self.snapshot.artwork.get(key) == Some(&choice.stored);
        let choose = {
            let key = key.to_owned();
            let path = choice.stored.clone();
            move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.send_library(LibraryCommand::SetArtwork(key.clone(), Some(path.clone())));
                this.close_overlay(window, cx);
            }
        };
        let pressed = choose.clone();
        let accent = cx.theme().primary;
        let id = ("cover-choice", index);
        let tile = div()
            .id(id)
            .tab_index(0)
            .key_context("CollectionCard")
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(format!("Use the cover: {}", choice.name))
            .size(px(size))
            .p(px(3.))
            .rounded_2xl()
            .border_2()
            .focus_visible(|d| d.border_color(accent))
            .active(|d| d.opacity(0.8))
            .cursor_pointer()
            .child(
                covers::cover_image(choice.shown.clone(), size)
                    .size_full()
                    .rounded_xl(),
            )
            .on_action(
                cx.listener(move |this, _: &ActivateCollection, window, cx| {
                    pressed(this, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| choose(this, window, cx)));
        // Only its edge lights up.
        let clear = accent.opacity(0.);
        let (tile, light) = motion::lit(tile, id, motion::Surface::bare(clear, clear), window, cx);
        tile.border_color(accent.opacity(if current { 1. } else { 0.6 * light }))
    }
}

/// Where to start among the drawings, so that the dialog offers something new each time.
fn any_variation() -> u32 {
    mixdio_core::model::now() as u32
}

fn drawings(variation: u32) -> Vec<Choice> {
    let choice = |style: Style| {
        let path = Drawing::new(style, variation).path();
        Choice {
            name: style.name().into(),
            stored: path.clone(),
            shown: path,
        }
    };
    Style::ALL.map(choice).into()
}

/// The layouts that there are enough covers for.
fn collages(covers: &[PathBuf], variation: u32) -> Vec<Choice> {
    let fits = |layout: &Layout| layout.covers() <= covers.len();
    let choice = |layout: Layout| {
        let collage = Collage { layout, variation };
        Some(Choice {
            name: layout.name().into(),
            stored: collage.path(),
            shown: collage.of(covers)?,
        })
    };
    let layouts = Layout::ALL.into_iter().filter(fits);
    layouts.filter_map(choice).collect()
}
