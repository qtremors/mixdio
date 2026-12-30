// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Which part of a stream is the track.
//!
//! Lossy encoders put a little silence before the music and after it. Files say how much in ways
//! the format readers do not apply. Leaving the silence out is what makes albums play through.

use super::*;
use std::io::{Read, Seek, SeekFrom};

/// From where to where the track goes, in units of the stream's time base.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Span {
    pub(super) start: i64,
    pub(super) end: Option<i64>,
}

impl Span {
    pub(super) fn find(path: &Path, format: &mut dyn FormatReader, track_id: u32) -> Self {
        let Some(track) = format.tracks().iter().find(|track| track.id == track_id) else {
            return Self::default();
        };
        let (starts, delay, frames) = (track.start_ts.get(), track.delay, track.num_frames);
        match format.format_info().short_name {
            // Opus is numbered from the start of the silence. In other Ogg files and MP3 it has
            // negative numbers and is left out already.
            "ogg" if starts == 0 => Self {
                start: delay.map_or(0, i64::from),
                end: frames.and_then(|frames| i64::try_from(frames).ok()),
            },
            "isomp4" => Self::from_edit_list(path)
                .or_else(|| {
                    let metadata = format.metadata();
                    let tags = &metadata.current()?.media.tags;
                    let tag = tags.iter().find(|tag| tag.raw.key.ends_with("iTunSMPB"))?;
                    Self::from_note(&tag.raw.value.to_string())
                })
                .unwrap_or_default(),
            _ => Self::default(),
        }
    }

    pub(super) fn len(self) -> Option<u64> {
        u64::try_from(self.end? - self.start).ok()
    }

    /// The text iTunes writes: zeros, the silence before, the silence after, and the length of the
    /// music, as hexadecimal numbers.
    fn from_note(note: &str) -> Option<Self> {
        let mut numbers = note.split_whitespace().skip(1);
        let mut number = || i64::from_str_radix(numbers.next()?, 16).ok();
        let (start, _, length) = (number()?, number()?, number()?);
        (length > 0).then_some(Self {
            start,
            end: start.checked_add(length),
        })
    }

    fn from_edit_list(path: &Path) -> Option<Self> {
        let mut file = BufReader::new(File::open(path).ok()?);
        let all = file.get_ref().metadata().ok()?.len();
        let movie = find_box(&mut file, 0..all, b"moov")?;
        let movie_header = find_box(&mut file, movie.clone(), b"mvhd")?;
        let movie_scale = time_scale(&mut file, movie_header)?;
        let mut left = movie;
        while let Some(track) = find_box(&mut file, left.clone(), b"trak") {
            left.start = track.end;
            let media = find_box(&mut file, track.clone(), b"mdia")?;
            let handler = find_box(&mut file, media.clone(), b"hdlr")?;
            if handler.start.checked_add(12)? > handler.end {
                continue;
            }
            if bytes::<4>(&mut file, handler.start + 8)? != *b"soun" {
                continue;
            }
            let media_header = find_box(&mut file, media, b"mdhd")?;
            let scale = time_scale(&mut file, media_header)?;
            let edits = find_box(&mut file, track, b"edts")?;
            let list = find_box(&mut file, edits, b"elst")?;
            return single_edit(&mut file, list, scale, movie_scale);
        }
        None
    }
}

/// Whether an MP4 file was written piece by piece, so that its start does not tell its length.
pub(super) fn is_in_pieces(path: &Path) -> bool {
    let search = || {
        let mut file = BufReader::new(File::open(path).ok()?);
        let all = file.get_ref().metadata().ok()?.len();
        let movie = find_box(&mut file, 0..all, b"moov")?;
        find_box(&mut file, movie, b"mvex")
    };
    search().is_some()
}

/// The part of the sound an edit list plays, if it is one piece.
fn single_edit(
    file: &mut (impl Read + Seek),
    list: std::ops::Range<u64>,
    scale: u32,
    movie_scale: u32,
) -> Option<Span> {
    let entries_start = list.start.checked_add(8)?;
    if entries_start > list.end {
        return None;
    }
    let [version, .., a, b, c, d] = bytes::<8>(file, list.start)?;
    if version > 1 {
        return None;
    }
    let entry_size: u64 = if version == 1 { 20 } else { 12 };
    let mut found = None;
    for entry in 0..u64::from(u32::from_be_bytes([a, b, c, d])).min(16) {
        let entry_offset = entries_start.checked_add(entry.checked_mul(entry_size)?)?;
        if entry_offset.checked_add(entry_size)? > list.end {
            return None;
        }
        let (length, start) = if version == 1 {
            let entry = bytes::<16>(file, entry_offset)?;
            let (length, start) = entry.split_at(8);
            (
                u64::from_be_bytes(length.try_into().ok()?),
                i64::from_be_bytes(start.try_into().ok()?),
            )
        } else {
            let [a, b, c, d, start @ ..] = bytes::<8>(file, entry_offset)?;
            (
                u64::from(u32::from_be_bytes([a, b, c, d])),
                i64::from(i32::from_be_bytes(start)),
            )
        };
        // A negative start stands for a pause before the track.
        if start < 0 {
            continue;
        }
        if found.is_some() {
            return None;
        }
        let length = u128::from(length) * u128::from(scale) / u128::from(movie_scale.max(1));
        let length = i64::try_from(length).ok()?;
        found = Some(Span {
            start,
            end: (length > 0).then(|| start.checked_add(length)).flatten(),
        });
    }
    found
}

/// Units per second, from the header of a movie or of its media.
fn time_scale(file: &mut (impl Read + Seek), header: std::ops::Range<u64>) -> Option<u32> {
    if header.start >= header.end {
        return None;
    }
    let [version] = bytes::<1>(file, header.start)?;
    let dates = if version == 1 { 16 } else { 8 };
    let offset = header.start.checked_add(4 + dates)?;
    if offset.checked_add(4)? > header.end {
        return None;
    }
    bytes::<4>(file, offset).map(u32::from_be_bytes)
}

/// Where the contents of the first box of a kind are.
fn find_box(
    file: &mut (impl Read + Seek),
    within: std::ops::Range<u64>,
    kind: &[u8; 4],
) -> Option<std::ops::Range<u64>> {
    let mut at = within.start;
    while within.end.saturating_sub(at) >= 8 {
        let [a, b, c, d, name @ ..] = bytes::<8>(file, at)?;
        let (header, size) = match u32::from_be_bytes([a, b, c, d]) {
            0 => (8, within.end - at),
            1 => {
                if within.end.saturating_sub(at) < 16 {
                    return None;
                }
                (16, u64::from_be_bytes(bytes(file, at + 8)?))
            }
            size => (8, u64::from(size)),
        };
        if size < header {
            return None;
        }
        let end = at.checked_add(size)?.min(within.end);
        let body_start = at.checked_add(header)?;
        if body_start > end {
            return None;
        }
        if name == *kind {
            return Some(body_start..end);
        }
        at = end;
    }
    None
}

fn bytes<const N: usize>(file: &mut (impl Read + Seek), at: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_note_from_itunes() {
        let note = " 00000000 00000840 000001CA 00000000003F31F6 00000000 00000000";
        let span = Span::from_note(note).unwrap();
        assert_eq!(span.start, 0x840);
        assert_eq!(span.len(), Some(0x3f31f6));
        assert_eq!(Span::from_note("00000000 nonsense"), None);
    }

    #[test]
    fn reads_the_edit_list_of_a_file() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone-aac.m4a");
        let span = Span::from_edit_list(&path).unwrap();
        assert_eq!(span.start, 1024);
        assert!(span.len().is_some_and(|length| length > 0));
    }

    #[test]
    fn boxes_that_make_no_sense_end_the_search() {
        let mut file = std::io::Cursor::new([0, 0, 0, 3, b'f', b'r', b'e', b'e', 0, 0, 0, 0]);
        assert_eq!(find_box(&mut file, 0..12, b"moov"), None);
    }

    #[test]
    fn truncated_edit_list_does_not_read_past_box_end() {
        // An elst box claiming 1 entry (needs 8 + 12 = 20 bytes), truncated to 12 bytes,
        // followed by valid-looking bytes in a neighboring box.
        let mut data = vec![
            0, 0, 0, 0, // version 0 + flags
            0, 0, 0, 1, // entry_count = 1
            0, 0, 1, 0, // truncated entry (4 bytes inside elst)
        ];
        // Neighboring box bytes right after list.end (12) that must NOT be read as elst entry.
        data.extend_from_slice(&[0, 0, 4, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        let mut cursor = std::io::Cursor::new(data);
        assert_eq!(single_edit(&mut cursor, 0..12, 48_000, 1_000), None);
        // Header shorter than 8 bytes is also rejected.
        assert_eq!(single_edit(&mut cursor, 0..4, 48_000, 1_000), None);
    }
}
