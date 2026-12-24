//! Codes typed as digits — barcodes, item codes, phone numbers.
//!
//! A spreadsheet reads a run of digits as a number, and for a code that loses data: `0042`
//! becomes 42, a 13-digit barcode is shown as `7.29E+12`, and anything past 15 digits has its
//! tail rounded away (`12345678901234567890` is stored as `12345678901234567000`). A person who
//! types such a run means the characters, not a quantity, so it is kept as text, exactly as
//! typed.
//!
//! The rule is deliberately narrow, so that every ordinary number still is a number: only
//! digits, and either a leading zero or more digits than a number can show in full.

/// The most digits a whole number shows in full under the General format; a longer one is
/// displayed in scientific notation.
pub const LONGEST_PLAIN_NUMBER: usize = 11;

/// Whether `input`, as typed into a cell, is a code and not a quantity: nothing but ASCII
/// digits, and either a leading zero (`0042`, `007`) or more digits than a number shows in full
/// (`7290002278429`). A lone `0`, `42`, `0.5`, `-007` and `1e5` are numbers as before.
pub fn is_typed_code(input: &str) -> bool {
    let digits = input.as_bytes();
    digits.len() > 1
        && digits.iter().all(u8::is_ascii_digit)
        && (digits[0] == b'0' || digits.len() > LONGEST_PLAIN_NUMBER)
}

/// `input` as the engine is told to take it literally: behind an apostrophe, the spreadsheet
/// way of saying "this is text". The cell then holds and shows `input` itself.
pub fn as_literal(input: &str) -> String {
    let mut literal = String::with_capacity(input.len() + 1);
    literal.push('\'');
    literal.push_str(input);
    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_with_a_leading_zero_or_too_long_to_show_are_codes() {
        for code in [
            "0042",
            "007",
            "00",
            "00688381",
            "123456789012",
            "7290002278429",
            "12345678901234567890",
        ] {
            assert!(is_typed_code(code), "{code}");
        }
    }

    #[test]
    fn ordinary_numbers_and_other_text_are_left_alone() {
        for other in [
            "",
            "0",
            "7",
            "42",
            "12345678901", // eleven digits still show in full
            "0.5",
            "00.5",
            "-007",
            "+007",
            "1e5",
            "0042 ",
            " 0042",
            "0042a",
            "'0042",
            "=0042",
            "٠٠٤٢", // digits of another script are not what a scanner or a keypad sends
        ] {
            assert!(!is_typed_code(other), "{other:?}");
        }
    }

    #[test]
    fn a_literal_is_the_input_behind_an_apostrophe() {
        assert_eq!(as_literal("0042"), "'0042");
    }
}
