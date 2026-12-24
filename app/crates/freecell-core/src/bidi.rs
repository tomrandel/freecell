//! Reading direction of cell text — the "context" rule spreadsheets use: a text reads right to
//! left when its first strong directional character is a right-to-left letter (Hebrew, Arabic,
//! …), and left to right otherwise (Unicode bidirectional algorithm, rules P2–P3). Digits,
//! punctuation and spaces are not strong, so `"500 סבון"` reads right to left and `"abc שלום"`
//! left to right.
//!
//! Two things follow from the direction, both GPUI-free so they are decided (and tested) here:
//! the default alignment of a text cell ([`default_align`]: right-to-left text sits at the right
//! edge of its cell), and the order of the pieces of a mixed text ([`for_display`]: a leading
//! number or a trailing full stop goes where a right-to-left reader expects it).

use std::borrow::Cow;

use crate::publication::CellKind;
use crate::style::Align;

/// RIGHT-TO-LEFT EMBEDDING: what follows, up to [`PDF`], is laid out as right-to-left text.
const RLE: char = '\u{202B}';
/// POP DIRECTIONAL FORMATTING: ends the embedding opened by [`RLE`].
const PDF: char = '\u{202C}';

/// Whether `text` reads right to left: its first strong directional character is a
/// right-to-left letter. A text with no letters at all (a number, an empty cell) does not.
pub fn reads_right_to_left(text: &str) -> bool {
    for ch in text.chars() {
        if ch.is_numeric() {
            continue; // digits of any script are weak: they never set the direction
        }
        if is_right_to_left_letter(ch) {
            return true;
        }
        if ch.is_alphabetic() {
            return false;
        }
    }
    false
}

/// Whether `ch` belongs to a right-to-left script: Hebrew, Arabic, Syriac, Thaana, N'Ko,
/// Samaritan, Mandaic (U+0590–U+08FF), their presentation forms (U+FB1D–U+FDFF,
/// U+FE70–U+FEFF), and the right-to-left scripts of the supplementary planes.
fn is_right_to_left_letter(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF
    )
}

/// The default horizontal alignment of a cell that carries none of its own: the type-aware
/// default ([`CellKind::default_align`]), except that **text that reads right to left** sits at
/// the right edge of its cell, where its first word starts.
pub fn default_align(kind: CellKind, text: &str) -> Align {
    if kind == CellKind::Text && reads_right_to_left(text) {
        Align::Right
    } else {
        kind.default_align()
    }
}

/// `text` as it is handed to the text shaper. The shaper lays every line out as a left-to-right
/// paragraph, which puts the weak pieces at the edges of a right-to-left text on the wrong side
/// (`"3 מבצע"` would show its number at the left). Such a text is wrapped in a right-to-left
/// embedding, so the whole of it is ordered as a right-to-left reader expects; any other text is
/// returned as it is.
pub fn for_display(text: &str) -> Cow<'_, str> {
    if reads_right_to_left(text) {
        let mut wrapped = String::with_capacity(text.len() + 6);
        wrapped.push(RLE);
        wrapped.push_str(text);
        wrapped.push(PDF);
        Cow::Owned(wrapped)
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_strong_character_decides() {
        for text in ["שלום", "סבון 500 מל", "500 סבון", "3 מבצע", " - (12) אבג abc", "مرحبا", "٣ مرحبا"] {
            assert!(reads_right_to_left(text), "{text}");
        }
        for text in ["", "500", "7290002278429", "abc", "abc שלום", "IT_CODE", "12.5%", " - ", "Ünï 3 שלום"] {
            assert!(!reads_right_to_left(text), "{text}");
        }
    }

    #[test]
    fn right_to_left_text_aligns_right_by_default() {
        assert_eq!(default_align(CellKind::Text, "סבון 500 מל"), Align::Right);
        assert_eq!(default_align(CellKind::Text, "500 סבון"), Align::Right);
        assert_eq!(default_align(CellKind::Text, "soap"), Align::Left);
        assert_eq!(default_align(CellKind::Text, "0006"), Align::Left);
        // Only text follows its reading direction: the other kinds keep their own default.
        assert_eq!(default_align(CellKind::Number, "500"), Align::Right);
        assert_eq!(default_align(CellKind::Bool, "שלום"), Align::Center);
        assert_eq!(default_align(CellKind::Error, "#N/A"), Align::Center);
    }

    #[test]
    fn only_right_to_left_text_is_wrapped_for_display() {
        assert_eq!(for_display("500 סבון"), "\u{202B}500 סבון\u{202C}");
        assert!(matches!(for_display("500 סבון"), Cow::Owned(_)));
        for text in ["", "0006", "soap 500", "abc שלום"] {
            assert!(matches!(for_display(text), Cow::Borrowed(same) if same == text));
        }
    }
}
