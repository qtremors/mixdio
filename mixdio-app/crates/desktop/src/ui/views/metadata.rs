// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! A dedicated, scrollable metadata editor for local audio files.
use super::{
    scroll_area::{page_area, scrolled},
    *,
};
use crate::ui::file_tasks::FileTask;
use mixdio_core::metadata::PictureType;

/// What a picture shows, in the words of the menu.
const PICTURES: [(PictureType, &str); 21] = [
    (PictureType::CoverFront, "Front cover"),
    (PictureType::CoverBack, "Back cover"),
    (PictureType::Leaflet, "Booklet"),
    (PictureType::Media, "Disc or record"),
    (PictureType::Artist, "Artist"),
    (PictureType::Band, "Band"),
    (PictureType::Composer, "Composer"),
    (PictureType::Illustration, "Illustration"),
    (PictureType::BandLogo, "Band logo"),
    (PictureType::PublisherLogo, "Publisher logo"),
    (PictureType::Other, "Other"),
    (PictureType::Icon, "Icon"),
    (PictureType::OtherIcon, "Other icon"),
    (PictureType::LeadArtist, "Lead artist"),
    (PictureType::Conductor, "Conductor"),
    (PictureType::Lyricist, "Lyricist"),
    (PictureType::RecordingLocation, "Recording location"),
    (PictureType::DuringRecording, "During recording"),
    (PictureType::DuringPerformance, "During performance"),
    (PictureType::ScreenCapture, "Screen capture"),
    (PictureType::BrightFish, "Bright fish"),
];

fn picture_name(kind: PictureType) -> &'static str {
    PICTURES
        .iter()
        .find(|(known, _)| *known == kind)
        .map_or("Other", |(_, name)| *name)
}

impl MusicApp {
    pub(in crate::ui) fn render_metadata(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = &self.metadata else {
            if let Some(error) = &self.metadata_error {
                let song_id = match self.page {
                    Page::Metadata(id) => Some(id),
                    _ => None,
                };
                return div()
                    .px_8()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Could not read the tags of this file"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(error.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .when_some(song_id, |d, id| {
                                d.child(
                                    Button::new("retry-metadata-load")
                                        .primary()
                                        .label("Retry")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.metadata_error = None;
                                            this.send_library(LibraryCommand::ReadMetadata(id));
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(Button::new("metadata-error-back").label("Back").on_click(
                                cx.listener(|this, _, window, cx| this.go_back(window, cx)),
                            )),
                    )
                    .into_any_element();
            }
            return div()
                .px_8()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Reading tags…")
                .into_any_element();
        };
        let id = editor.document.song_id;
        let saving = editor.saving;
        let simple_pictures = editor.document.tag_type == mixdio_core::metadata::TagType::Mp4Ilst;
        let view = cx.entity().downgrade();
        let fields = editor.document.available_fields();
        // The last row needs no room below it.
        let mut form = div().flex().flex_wrap().mx_neg_2().mb_neg_4();
        for (index, (field, input)) in editor
            .document
            .fields
            .iter()
            .zip(&editor.inputs)
            .enumerate()
        {
            let multiline = matches!(input, crate::ui::metadata::FieldInput::Paragraph(_));
            form = form.child(
                div()
                    .id(("metadata-field", index))
                    .w(relative(if multiline { 1. } else { 0.5 }))
                    .px_2()
                    .pb_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(field.label.clone()),
                    )
                    .child(input.element(saving, &field.label)),
            );
        }
        let mut pictures = div().flex().flex_col().gap_3();
        for (index, artwork) in editor.document.pictures.iter().enumerate() {
            let view = cx.entity().downgrade();
            let mut picture = div()
                .p_4()
                .rounded_xl()
                .bg(cx.theme().background)
                .border_1()
                .border_color(self.studio_palette().hairline)
                .flex()
                .items_center()
                .gap_4()
                .child(cover_element(artwork.preview.clone(), 72., cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div().flex().child(
                                Button::new(("picture-type", index))
                                    .label(picture_name(artwork.picture.pic_type()))
                                    .child(Icon::new(IconName::ChevronDown).size_4())
                                    .disabled(saving || simple_pictures)
                                    .dropdown_menu(move |mut menu, _, _| {
                                        for (kind, name) in PICTURES {
                                            let view = view.clone();
                                            menu = menu.item(PopupMenuItem::new(name).on_click(
                                                move |_, _, cx| {
                                                    let _ = view.update(cx, |this, cx| {
                                                        if let Some(editor) = &mut this.metadata
                                                            && !editor.saving
                                                            && let Some(art) = editor
                                                                .document
                                                                .pictures
                                                                .get_mut(index)
                                                        {
                                                            art.picture.set_pic_type(kind);
                                                            editor.dirty = true;
                                                            cx.notify();
                                                        }
                                                    });
                                                },
                                            ));
                                        }
                                        menu
                                    }),
                            ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Description"),
                        )
                        .child(
                            inputs::field(&editor.picture_descriptions[index])
                                .aria_label("Artwork description")
                                .disabled(saving || simple_pictures),
                        ),
                );
            for (label, delta, icon, title) in [
                (
                    "picture-up",
                    -1_isize,
                    IconName::ChevronUp,
                    "Move artwork up",
                ),
                (
                    "picture-down",
                    1,
                    IconName::ChevronDown,
                    "Move artwork down",
                ),
            ] {
                picture = picture.child(
                    Button::new((label, index))
                        .ghost()
                        .icon(Icon::new(icon))
                        .tooltip(title)
                        .accessibility_label(title)
                        .disabled(
                            saving
                                || (delta < 0 && index == 0)
                                || (delta > 0 && index + 1 == editor.document.pictures.len()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(editor) = &mut this.metadata
                                && !editor.saving
                            {
                                let target = index.saturating_add_signed(delta);
                                if target < editor.document.pictures.len() {
                                    editor.document.pictures.swap(index, target);
                                    editor.picture_descriptions.swap(index, target);
                                    editor.dirty = true;
                                    cx.notify();
                                }
                            }
                        })),
                );
            }
            picture = picture.child(
                Button::new(("remove-picture", index))
                    .label("Remove")
                    .disabled(saving)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.metadata
                            && !editor.saving
                            && index < editor.document.pictures.len()
                        {
                            editor.document.pictures.remove(index);
                            editor.picture_descriptions.remove(index);
                            editor.dirty = true;
                            cx.notify();
                        }
                    })),
            );
            pictures = pictures.child(picture);
        }
        let toolbar = div()
            .px_8()
            .pb_4()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                Button::new("save-metadata")
                    .primary()
                    .w(px(132.))
                    .label(if saving { "Saving…" } else { "Save to file" })
                    .disabled(saving || !editor.dirty)
                    .tooltip("Ctrl+S")
                    .on_click(cx.listener(|this, _, _, cx| this.save_metadata(cx))),
            )
            .child(
                Button::new("reload-metadata")
                    .w(px(92.))
                    .label(if editor.dirty { "Revert" } else { "Reload" })
                    .tooltip("Read the file again")
                    .disabled(saving)
                    .on_click(cx.listener(|this, _, _, cx| this.revert_draft(cx))),
            )
            .child(
                div()
                    .pl_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if editor.message.is_empty() {
                        if editor.dirty {
                            "Unsaved changes".to_owned()
                        } else {
                            "Changes are written only when you save.".to_owned()
                        }
                    } else {
                        editor.message.clone()
                    }),
            );
        let palette = self.studio_palette();
        let body = scrolled(page_area("metadata-scroll")
            .child(
                div()
                    .w_full()
                    .max_w(px(1280.))
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .p_6()
                            .rounded_2xl()
                            .bg(palette.card)
                            .border_1()
                            .border_color(palette.hairline)
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(editor.document.path.display().to_string()),
                            )
                            .when(editor.document.has_sidecar_lyrics, |d| {
                                d.child(
                                    div()
                                        .px_3()
                                        .py_2()
                                        .rounded_xl()
                                        .bg(palette.pill)
                                        .text_xs()
                                        .child(
                                            "This track has a lyric file beside it, which is shown instead of the lyrics in the file.",
                                        ),
                                )
                            })
                            .child(form)
                            .child({
                                let no_fields = fields.is_empty();
                                div().flex().child(
                                    Button::new("add-metadata-field")
                                        .icon(Icon::new(IconName::Plus))
                                        .label("Add extended field")
                                        .disabled(saving || no_fields)
                                        .dropdown_menu(move |mut menu, _, _| {
                                            for (index, (_, label)) in fields.iter().enumerate() {
                                                let view = view.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new(label.clone()).on_click(
                                                        move |_, window, cx| {
                                                            let _ = view.update(cx, |this, cx| {
                                                                this.add_metadata_field(
                                                                    index, window, cx,
                                                                )
                                                            });
                                                        },
                                                    ),
                                                );
                                            }
                                            menu
                                        }),
                                )
                            }),
                    )
                    .child(
                        div()
                            .p_6()
                            .rounded_2xl()
                            .bg(palette.card)
                            .border_1()
                            .border_color(palette.hairline)
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Embedded artwork"),
                            )
                            .when(simple_pictures, |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("This format stores cover images without picture roles or descriptions."),
                                )
                            })
                            .child(pictures)
                            .child(
                                div().flex().child(
                                    Button::new("add-metadata-picture")
                                        .icon(Icon::new(IconName::Plus))
                                        .label("Add artwork")
                                        .disabled(saving || self.picking_file)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.pick_file(FileTask::MetadataPicture(id));
                                            cx.notify();
                                        })),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Available fields depend on the file format. Audio properties are read-only. Tags save cleanly without interrupting playback."),
                    ),
            ), &self.page_scroll);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(body)
            .into_any_element()
    }
}
