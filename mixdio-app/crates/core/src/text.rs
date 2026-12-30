// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Text ordering and matching shared by library browsing and smart mixes.

/// Read text files saved by any program: UTF-8, UTF-16 with a byte order mark, and otherwise the
/// Western European encoding older Windows programs use.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |unit: fn([u8; 2]) -> u16| {
        let units = bytes[2..].as_chunks::<2>().0.iter().map(|pair| unit(*pair));
        char::decode_utf16(units)
            .map(|ch| ch.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    if bytes.starts_with(b"\xff\xfe") {
        return utf16(u16::from_le_bytes);
    }
    if bytes.starts_with(b"\xfe\xff") {
        return utf16(u16::from_be_bytes);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes
            .iter()
            .map(|&byte| match byte {
                0x80..=0x9f => WINDOWS_1252[usize::from(byte - 0x80)],
                _ => char::from(byte),
            })
            .collect(),
    }
}

/// What Windows-1252 has in place of control characters.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// The plain letter for each character from U+00C0, or a dot where there is none.
const LATIN: &[u8] =
    b"aaaaaa.ceeeeiiiidnooooo.ouuuuy..aaaaaa.ceeeeiiiidnooooo.ouuuuy.yaaaaaaccccccccdd\
    ddeeeeeeeeeegggggggghhhhiiiiiiiiii..jjkkkllllll..llnnnnnn.nnoooooo..rrrrrrssssss\
    ssttttttuuuuuuuuuuuuwwyyyzzzzzzs.................ff.............oo.............u\
    u............................aaiioouuuuuuuuuu.aaaa....ggkkoooo..j...gg..nnaa..oo\
    aaaaeeeeiiiioooorrrruuuusstt..hh......aaeeooooooooyy............................";
/// The same from U+1E00, which holds mostly Vietnamese letters.
const LATIN_ADDITIONAL: &[u8] =
    b"aabbbbbbccddddddddddeeeeeeeeeeffgghhhhhhhhhhiiiikkkkkkllllllllmmmmmmnnnnnnnnoooo\
    oooopppprrrrrrrrssssssssssttttttttuuuuuuuuuuvvvvwwwwwwwwwwxxxxyyzzzzzzhtwy......\
    aaaaaaaaaaaaaaaaaaaaaaaaeeeeeeeeeeeeeeeeiiiioooooooooooooooooooooooouuuuuuuuuuuu\
    uuyyyyyyyy......";

/// Text as people type it when they look for something: in lowercase, without accents, and with
/// straight quotes. `Björk` and `bjork` become the same, however the accent is stored.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut folded = String::with_capacity(text.len());
    for ch in text.chars() {
        fold_char(ch, &mut folded);
    }
    folded
}

fn fold_char(ch: char, folded: &mut String) {
    let plain = |table: &[u8], first: u32| {
        table
            .get((u32::from(ch) - first) as usize)
            .filter(|letter| **letter != b'.')
            .map(|letter| char::from(*letter))
    };
    let letter = match ch {
        '\0'..='\x7f' => Some(ch.to_ascii_lowercase()),
        // Marks that belong to the letter before them.
        '\u{300}'..='\u{36f}' => return,
        'Æ' | 'æ' | 'Ǣ' | 'ǣ' | 'Ǽ' | 'ǽ' => return folded.push_str("ae"),
        'Œ' | 'œ' => return folded.push_str("oe"),
        'ß' | 'ẞ' => return folded.push_str("ss"),
        'Þ' | 'þ' => return folded.push_str("th"),
        '\u{c0}'..='\u{24f}' => plain(LATIN, 0xc0),
        '\u{1e00}'..='\u{1eff}' => plain(LATIN_ADDITIONAL, 0x1e00),
        'Ё' | 'ё' => Some('е'),
        'Й' | 'й' => Some('и'),
        'Ά' | 'ά' => Some('α'),
        'Έ' | 'έ' => Some('ε'),
        'Ή' | 'ή' => Some('η'),
        'Ί' | 'ί' | 'ϊ' | 'ΐ' | 'Ϊ' => Some('ι'),
        'Ό' | 'ό' => Some('ο'),
        'Ύ' | 'ύ' | 'ϋ' | 'ΰ' | 'Ϋ' => Some('υ'),
        'Ώ' | 'ώ' => Some('ω'),
        'ς' => Some('σ'),
        '‘' | '’' | 'ʼ' => Some('\''),
        '“' | '”' => Some('"'),
        '‐' | '‑' | '–' | '—' => Some('-'),
        '\u{a0}' => Some(' '),
        // Wide forms used beside Chinese and Japanese.
        '\u{ff01}'..='\u{ff5e}' => {
            char::from_u32(u32::from(ch) - 0xfee0).map(|ch| ch.to_ascii_lowercase())
        }
        _ => None,
    };
    match letter {
        Some(letter) => folded.push(letter),
        None => folded.extend(ch.to_lowercase()),
    }
}

/// Sort key that ignores case and accents and orders embedded numbers by value, so `Track 2`
/// precedes `Track 10`. Each number is prefixed with its digit count, which sorts before its digits.
pub fn natural_key(text: &str) -> String {
    let mut key = String::with_capacity(text.len() + 4);
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if ch.is_ascii_digit() {
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            let digits = rest[..end].trim_start_matches('0');
            let length = digits.len().min(usize::from(b'~' - b'0')) as u8;
            key.push(char::from(b'0' + length));
            key.push_str(digits);
            rest = &rest[end..];
        } else {
            fold_char(ch, &mut key);
            rest = &rest[ch.len_utf8()..];
        }
    }
    key
}

/// Whether `text` contains `needle`, which must already be folded, ignoring case and accents.
pub fn contains_folded(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if !text.is_ascii() {
        return fold(text).contains(needle);
    }
    // Folded ASCII text cannot contain anything else.
    if !needle.is_ascii() || needle.len() > text.len() {
        return false;
    }
    let needle = needle.as_bytes();
    let (first, rest) = (needle[0], &needle[1..]);
    text.as_bytes().windows(needle.len()).any(|window| {
        window[0].to_ascii_lowercase() == first && window[1..].eq_ignore_ascii_case(rest)
    })
}

/// Words that must all appear in a track's descriptive text.
#[derive(Clone, Debug, Default)]
pub struct Words(Vec<String>);

impl Words {
    pub fn new(query: &str) -> Self {
        Self(fold(query).split_whitespace().map(str::to_owned).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn matches(&self, fields: &[&str]) -> bool {
        self.0
            .iter()
            .all(|word| fields.iter().any(|field| contains_folded(field, word)))
    }
}

/// Deterministic 64-bit hasher (FNV-1a with SplitMix64 finalization) for persisted cache names
/// and stamps whose values must remain stable across Rust releases.
#[derive(Clone, Debug)]
pub(crate) struct StableHasher(u64);

impl StableHasher {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl std::hash::Hasher for StableHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_in_the_encodings_found_in_music_folders() {
        assert_eq!(decode("Björk".as_bytes()), "Björk");
        assert_eq!(decode(b"\xef\xbb\xbfBOM"), "BOM");
        assert_eq!(decode(b"Bj\xf6rk \x96 J\xf3ga\x85"), "Björk – Jóga…");
        assert_eq!(decode(b"\xff\xfeJ\0\xf3\0"), "Jó");
        assert_eq!(decode(b"\xfe\xff\0J\0\xf3"), "Jó");
        assert_eq!(decode(b""), "");
    }

    #[test]
    fn numbers_sort_by_value_and_letters_ignore_case() {
        let mut names = vec![
            "Track 10",
            "track 9",
            "Track 100",
            "Track 2 b",
            "Track 02 a",
            "Abba",
            "abba 1",
            "Zebra",
            "1999",
            "50 Cent",
        ];
        names.sort_by_key(|name| natural_key(name));
        assert_eq!(
            names,
            [
                "50 Cent",
                "1999",
                "Abba",
                "abba 1",
                "Track 02 a",
                "Track 2 b",
                "track 9",
                "Track 10",
                "Track 100",
                "Zebra"
            ]
        );
    }

    #[test]
    fn accents_are_optional() {
        assert_eq!(fold("Björk"), "bjork");
        assert_eq!(fold("Bjo\u{308}rk"), "bjork");
        assert_eq!(
            fold("Sigur Rós – Ágætis Byrjun"),
            "sigur ros - agaetis byrjun"
        );
        assert_eq!(fold("Đặng Thái Sơn"), "dang thai son");
        assert_eq!(fold("Łódź Straße Dvořák"), "lodz strasse dvorak");
        assert_eq!(fold("ЁЛКА Μουσική"), "елка μουσικη");
        assert_eq!(fold("Don’t ＡＢＣ 東京"), "don't abc 東京");
        assert!(Words::new("beyonce").matches(&["Beyoncé"]));
        assert!(Words::new("Beyoncé").matches(&["Beyonce"]));
        assert!(natural_key("Édith") < natural_key("Eels"));
        assert_eq!((LATIN.len(), LATIN_ADDITIONAL.len()), (0x250 - 0xc0, 0x100));
    }

    #[test]
    fn matching_ignores_case_in_any_script() {
        assert!(contains_folded("Kind of BLUE", "of blue"));
        assert!(contains_folded("Björk ÅNGEST", "angest"));
        assert!(contains_folded("anything", ""));
        assert!(!contains_folded("plain", "é"));
        assert!(!contains_folded("ab", "abc"));
        let words = Words::new("  Blue davis ");
        assert!(words.matches(&["Kind of Blue", "Miles Davis"]));
        assert!(!words.matches(&["Kind of Blue", "Coltrane"]));
        assert!(Words::new(" ").matches(&[]));
    }
}
