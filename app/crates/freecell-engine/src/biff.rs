//! Reads the cells of an old binary Excel sheet (`.xls`) that is a bare BIFF record stream.
//!
//! Programs that export a table "to Excel" without Excel often write this: no OLE container
//! around it, only a `BOF` record, one record per cell, and `EOF`. Omega POS's export of the
//! item list is one of them (BIFF5 layout: `LABEL` records for the codes, descriptions and
//! barcodes, `NUMBER` records for the prices).
//!
//! Only the values are read: text, numbers, booleans, and the last calculated result of a formula.
//! Formats, column widths and formulas are not. The cells go into a fresh workbook, as a CSV's do
//! ([`crate::document::WorkbookDocument::import_csv`]).
//!
//! An `.xls` that Excel itself saved is an OLE compound file (it starts `D0 CF 11 E0`) and is not
//! read here.

/// The value of one cell of the sheet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BiffValue {
    /// A text, already decoded. A code or barcode is a text in these files, and stays one.
    Text(String),
    Number(f64),
    Bool(bool),
}

/// One cell with a value, at its 0-based row and column.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BiffCell {
    pub row: u32,
    pub col: u32,
    pub value: BiffValue,
}

/// The code page of the texts when the file does not name one. These files come from tills in
/// Israel, written by programs that put the bytes of the Windows Hebrew code page in the file
/// and say nothing; read as anything else, every description is unreadable.
const DEFAULT_CODEPAGE: u16 = 1255;

const BOF_BIFF2: u16 = 0x0009;
const BOF_BIFF3: u16 = 0x0209;
const BOF_BIFF4: u16 = 0x0409;
const BOF_BIFF5: u16 = 0x0809;
const EOF: u16 = 0x000A;
const CODEPAGE: u16 = 0x0042;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *data.get(at)?,
        *data.get(at + 1)?,
        *data.get(at + 2)?,
        *data.get(at + 3)?,
    ]))
}

fn f64_at(data: &[u8], at: usize) -> Option<f64> {
    let bytes: [u8; 8] = data.get(at..at + 8)?.try_into().ok()?;
    Some(f64::from_le_bytes(bytes))
}

/// Whether `bytes` begin as a bare BIFF stream does: with a `BOF` record of a plausible length.
/// No text file does (the second byte would be a control character).
pub(crate) fn is_biff_stream(bytes: &[u8]) -> bool {
    let (Some(id), Some(len)) = (u16_at(bytes, 0), u16_at(bytes, 2)) else {
        return false;
    };
    matches!(id, BOF_BIFF2 | BOF_BIFF3 | BOF_BIFF4 | BOF_BIFF5)
        && (4..=16).contains(&len)
        && bytes.len() >= 4 + len as usize
}

/// The number an `RK` value stands for: a 30-bit integer or the upper 30 bits of a double,
/// either of them possibly to be divided by 100.
fn rk_number(rk: u32) -> f64 {
    let value = if rk & 2 != 0 {
        f64::from((rk as i32) >> 2)
    } else {
        f64::from_bits(u64::from(rk & 0xFFFF_FFFC) << 32)
    };
    if rk & 1 != 0 {
        value / 100.0
    } else {
        value
    }
}

/// The character of byte `byte` (0x80 and up) in Windows code page 1255 (Hebrew).
fn cp1255_high(byte: u8) -> char {
    const PUNCTUATION: [u16; 32] = [
        0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0xFFFD,
        0x2039, 0xFFFD, 0xFFFD, 0xFFFD, 0xFFFD, 0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
        0x2013, 0x2014, 0x02DC, 0x2122, 0xFFFD, 0x203A, 0xFFFD, 0xFFFD, 0xFFFD, 0xFFFD,
    ];
    let code: u32 = match byte {
        0x80..=0x9F => u32::from(PUNCTUATION[(byte - 0x80) as usize]),
        0xA4 => 0x20AA, // new shekel sign
        0xAA => 0x00D7, // multiplication sign
        0xBA => 0x00F7, // division sign
        0xA0..=0xBF => u32::from(byte),
        // points: sheva … holam, then qubuts … sof pasuq
        0xC0..=0xC9 => 0x05B0 + u32::from(byte - 0xC0),
        0xCB..=0xD3 => 0x05BB + u32::from(byte - 0xCB),
        // Yiddish ligatures, geresh, gershayim
        0xD4..=0xD8 => 0x05F0 + u32::from(byte - 0xD4),
        // alef … tav
        0xE0..=0xFA => 0x05D0 + u32::from(byte - 0xE0),
        0xFD => 0x200E,
        0xFE => 0x200F,
        _ => 0xFFFD,
    };
    char::from_u32(code).unwrap_or('\u{FFFD}')
}

/// The character of byte `byte` (0x80 and up) in Windows code page 1252 (Western).
fn cp1252_high(byte: u8) -> char {
    const UPPER: [u16; 32] = [
        0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160,
        0x2039, 0x0152, 0xFFFD, 0x017D, 0xFFFD, 0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
        0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0xFFFD, 0x017E, 0x0178,
    ];
    let code: u32 = match byte {
        0x80..=0x9F => u32::from(UPPER[(byte - 0x80) as usize]),
        _ => u32::from(byte),
    };
    char::from_u32(code).unwrap_or('\u{FFFD}')
}

/// `bytes` of a text in code page `codepage`, as a string. Hebrew (1255) and Western (1252) are
/// known; the bytes of any other code page are read as Hebrew, the kind of file this is for.
fn decode(bytes: &[u8], codepage: u16) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(if byte < 0x80 {
            char::from(byte)
        } else if codepage == 1252 {
            cp1252_high(byte)
        } else {
            cp1255_high(byte)
        });
    }
    text
}

/// A text of `count` characters at `data[at..]`: bytes of `codepage`, or, in a BIFF8 record
/// (`wide_flag`), a flag byte and then bytes or UTF-16 as the flag says.
fn text_at(data: &[u8], at: usize, count: usize, codepage: u16, wide_flag: bool) -> Option<String> {
    if !wide_flag {
        return Some(decode(data.get(at..at + count)?, codepage));
    }
    let flags = *data.get(at)?;
    let at = at + 1;
    if flags & 1 == 0 {
        // one byte a character: the low bytes of UTF-16, which is Latin-1
        return Some(data.get(at..at + count)?.iter().map(|&b| char::from(b)).collect());
    }
    let units: Vec<u16> = data
        .get(at..at + count * 2)?
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// The cells with a value of the first sheet of the BIFF stream `bytes`, in file order.
///
/// A record cut off by the end of the file ends the reading without an error: what came before
/// it is the sheet. An error is returned only when the stream does not begin with `BOF`.
pub(crate) fn read_cells(bytes: &[u8]) -> Result<Vec<BiffCell>, String> {
    if !is_biff_stream(bytes) {
        return Err("the file does not begin as an Excel sheet does".to_string());
    }
    let mut cells: Vec<BiffCell> = Vec::new();
    let mut codepage = DEFAULT_CODEPAGE;
    // The layout of the cell records: BIFF2 has three attribute bytes where the later ones have
    // a two-byte format index, and one-byte text lengths.
    let mut biff2 = false;
    // BIFF8 texts carry a flag byte and may be UTF-16.
    let mut biff8 = false;
    // The cell of a formula whose result is a text: the text is in the `STRING` record after it.
    let mut text_result_of: Option<(u32, u32)> = None;

    let mut pos = 0usize;
    while let (Some(id), Some(len)) = (u16_at(bytes, pos), u16_at(bytes, pos + 2)) {
        let Some(data) = bytes.get(pos + 4..pos + 4 + len as usize) else {
            break;
        };
        pos += 4 + len as usize;

        // Where the value starts in a cell record, after row, column and attributes.
        let head = if biff2 { 7 } else { 6 };
        let place = |data: &[u8]| -> Option<(u32, u32)> {
            Some((u32::from(u16_at(data, 0)?), u32::from(u16_at(data, 2)?)))
        };
        let mut cell: Option<BiffCell> = None;
        let mut put = |at: Option<(u32, u32)>, value: Option<BiffValue>| {
            if let (Some((row, col)), Some(value)) = (at, value) {
                cell = Some(BiffCell { row, col, value });
            }
        };

        match id {
            BOF_BIFF2 | BOF_BIFF3 | BOF_BIFF4 | BOF_BIFF5 => {
                biff2 = id == BOF_BIFF2;
                biff8 = id == BOF_BIFF5 && u16_at(data, 0) == Some(0x0600);
            }
            // The end of a part of the stream. The first part can be the workbook's globals, with
            // no cells; the sheet is then the next one. After a part with cells, stop: a second
            // sheet would be laid over the first.
            EOF => {
                if !cells.is_empty() {
                    break;
                }
            }
            CODEPAGE => {
                if let Some(named) = u16_at(data, 0) {
                    codepage = named;
                }
            }
            // INTEGER (BIFF2 only)
            0x0002 if biff2 => put(
                place(data),
                u16_at(data, head).map(|v| BiffValue::Number(f64::from(v))),
            ),
            // NUMBER
            0x0003 | 0x0203 => put(place(data), f64_at(data, head).map(BiffValue::Number)),
            // LABEL, and RSTRING (a label followed by formatting runs)
            0x0004 | 0x0204 | 0x00D6 => {
                let text = if biff2 {
                    data.get(head)
                        .and_then(|&count| text_at(data, head + 1, count as usize, codepage, false))
                } else {
                    u16_at(data, head).and_then(|count| {
                        text_at(data, head + 2, count as usize, codepage, biff8)
                    })
                };
                put(place(data), text.map(BiffValue::Text));
            }
            // BOOLERR: a boolean, or an error value, which is left out
            0x0005 | 0x0205 => {
                if data.get(head + 1) == Some(&0) {
                    put(
                        place(data),
                        data.get(head).map(|&value| BiffValue::Bool(value != 0)),
                    );
                }
            }
            // RK
            0x027E => put(
                place(data),
                u32_at(data, head).map(|rk| BiffValue::Number(rk_number(rk))),
            ),
            // MULRK: a row, a first column, then a format index and an RK value per column
            0x00BD => {
                if let Some((row, first_col)) = place(data) {
                    let values = data.len().saturating_sub(6) / 6;
                    for i in 0..values {
                        if let Some(rk) = u32_at(data, 4 + i * 6 + 2) {
                            cells.push(BiffCell {
                                row,
                                col: first_col + i as u32,
                                value: BiffValue::Number(rk_number(rk)),
                            });
                        }
                    }
                }
            }
            // FORMULA: only its last calculated result is taken
            0x0006 | 0x0206 | 0x0406 => {
                text_result_of = None;
                if let Some(result) = data.get(head..head + 8) {
                    if result[6] == 0xFF && result[7] == 0xFF {
                        match result[0] {
                            0 => text_result_of = place(data),
                            1 => put(place(data), Some(BiffValue::Bool(result[2] != 0))),
                            _ => {}
                        }
                    } else {
                        put(place(data), f64_at(data, head).map(BiffValue::Number));
                    }
                }
            }
            // STRING: the text result of the formula before it
            0x0007 | 0x0207 => {
                let text = if id == 0x0007 {
                    data.first()
                        .and_then(|&count| text_at(data, 1, count as usize, codepage, false))
                } else {
                    u16_at(data, 0)
                        .and_then(|count| text_at(data, 2, count as usize, codepage, biff8))
                };
                put(text_result_of.take(), text.map(BiffValue::Text));
            }
            _ => {}
        }
        if let Some(cell) = cell {
            cells.push(cell);
        }
    }
    // A number that is not one (NaN, infinite) is not a value a cell can hold.
    cells.retain(|cell| !matches!(cell.value, BiffValue::Number(n) if !n.is_finite()));
    Ok(cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u16, data: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_le_bytes().to_vec();
        bytes.extend_from_slice(&(data.len() as u16).to_le_bytes());
        bytes.extend_from_slice(data);
        bytes
    }

    fn cell_head(row: u16, col: u16) -> Vec<u8> {
        let mut bytes = row.to_le_bytes().to_vec();
        bytes.extend_from_slice(&col.to_le_bytes());
        bytes.extend_from_slice(&[0, 0]); // format index
        bytes
    }

    fn label(row: u16, col: u16, text: &[u8]) -> Vec<u8> {
        let mut data = cell_head(row, col);
        data.extend_from_slice(&(text.len() as u16).to_le_bytes());
        data.extend_from_slice(text);
        record(0x0204, &data)
    }

    fn number(row: u16, col: u16, value: f64) -> Vec<u8> {
        let mut data = cell_head(row, col);
        data.extend_from_slice(&value.to_le_bytes());
        record(0x0203, &data)
    }

    /// The `BOF` the export of the till writes: version 0, a worksheet.
    fn bof() -> Vec<u8> {
        record(BOF_BIFF5, &[0, 0, 0x10, 0, 0, 0, 0, 0])
    }

    fn text(row: u32, col: u32, value: &str) -> BiffCell {
        BiffCell {
            row,
            col,
            value: BiffValue::Text(value.to_string()),
        }
    }

    #[test]
    fn reads_labels_and_numbers_of_an_item_list() {
        let mut bytes = bof();
        bytes.extend(label(0, 0, b"IT_CODE"));
        bytes.extend(label(0, 1, b"IT_DESC"));
        bytes.extend(label(1, 0, b"0042"));
        // "חלב 3%" in the Hebrew code page
        bytes.extend(label(1, 1, &[0xE7, 0xEC, 0xE1, b' ', b'3', b'%']));
        bytes.extend(label(1, 2, b"7290004828165"));
        bytes.extend(number(1, 3, 18.1));
        bytes.extend(record(EOF, &[]));

        assert!(is_biff_stream(&bytes));
        assert_eq!(
            read_cells(&bytes).unwrap(),
            vec![
                text(0, 0, "IT_CODE"),
                text(0, 1, "IT_DESC"),
                text(1, 0, "0042"),
                text(1, 1, "חלב 3%"),
                text(1, 2, "7290004828165"),
                BiffCell {
                    row: 1,
                    col: 3,
                    value: BiffValue::Number(18.1)
                },
            ]
        );
    }

    #[test]
    fn a_file_cut_off_gives_the_cells_before_the_cut() {
        let mut bytes = bof();
        bytes.extend(label(0, 0, b"whole"));
        let mut cut = label(1, 0, b"cut off here");
        cut.truncate(cut.len() - 4);
        bytes.extend(cut);
        assert_eq!(read_cells(&bytes).unwrap(), vec![text(0, 0, "whole")]);
        // and with no `EOF` record at all
        let mut bytes = bof();
        bytes.extend(label(0, 0, b"only"));
        bytes.extend_from_slice(&[0x0A, 0x00]);
        assert_eq!(read_cells(&bytes).unwrap(), vec![text(0, 0, "only")]);
    }

    #[test]
    fn reads_rk_numbers_booleans_and_formula_results() {
        let mut bytes = bof();
        // RK: the integer 1234 (shifted two bits, integer flag)
        let mut rk = cell_head(0, 0);
        rk.extend_from_slice(&((1234u32 << 2) | 2).to_le_bytes());
        bytes.extend(record(0x027E, &rk));
        // RK: 12.34 as the integer 1234 to be divided by 100
        let mut rk = cell_head(0, 1);
        rk.extend_from_slice(&((1234u32 << 2) | 3).to_le_bytes());
        bytes.extend(record(0x027E, &rk));
        // BOOLERR: TRUE, then an error value, which is left out
        let mut boolean = cell_head(1, 0);
        boolean.extend_from_slice(&[1, 0]);
        bytes.extend(record(0x0205, &boolean));
        let mut error = cell_head(1, 1);
        error.extend_from_slice(&[7, 1]);
        bytes.extend(record(0x0205, &error));
        // FORMULA with the number 2.5 as its result
        let mut formula = cell_head(2, 0);
        formula.extend_from_slice(&2.5f64.to_le_bytes());
        formula.extend_from_slice(&[0; 6]);
        bytes.extend(record(0x0006, &formula));
        // FORMULA with a text result, in the STRING record after it
        let mut formula = cell_head(2, 1);
        formula.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0xFF, 0xFF]);
        formula.extend_from_slice(&[0; 6]);
        bytes.extend(record(0x0006, &formula));
        bytes.extend(record(0x0207, &[2, 0, b'o', b'k']));
        bytes.extend(record(EOF, &[]));

        let number = |row, col, value| BiffCell {
            row,
            col,
            value: BiffValue::Number(value),
        };
        assert_eq!(
            read_cells(&bytes).unwrap(),
            vec![
                number(0, 0, 1234.0),
                number(0, 1, 12.34),
                BiffCell {
                    row: 1,
                    col: 0,
                    value: BiffValue::Bool(true)
                },
                number(2, 0, 2.5),
                text(2, 1, "ok"),
            ]
        );
    }

    #[test]
    fn the_code_page_named_by_the_file_is_used() {
        let mut bytes = bof();
        bytes.extend(record(CODEPAGE, &1252u16.to_le_bytes()));
        bytes.extend(label(0, 0, &[b'c', b'a', b'f', 0xE9]));
        assert_eq!(read_cells(&bytes).unwrap(), vec![text(0, 0, "café")]);
    }

    #[test]
    fn other_files_are_not_taken_for_a_sheet() {
        assert!(!is_biff_stream(b""));
        assert!(!is_biff_stream(b"a,b,c\r\n1,2,3\r\n"));
        assert!(!is_biff_stream(b"\tname\tprice\r\n"));
        assert!(!is_biff_stream(b"PK\x03\x04"));
        assert!(!is_biff_stream(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]));
        assert!(read_cells(b"a,b,c").is_err());
    }
}
