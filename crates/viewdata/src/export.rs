//! Selection export: plain text and the Viewdata byte stream.

use nightcarrier_core::{Cell, Row};

use crate::font::mosaic_bits;
use crate::page::{self, CHAR_MASK, COLS, MOSAIC, PART_BOTTOM};

/// The UK teletext character for code `c` (0x20–0x7F).
pub fn uk_char(c: u8) -> char {
    match c {
        0x23 => '£',
        0x5B => '←',
        0x5C => '½',
        0x5D => '→',
        0x5E => '↑',
        0x5F => '#',
        0x60 => '—',
        0x7B => '¼',
        0x7C => '‖',
        0x7D => '¾',
        0x7E => '÷',
        0x7F => '■',
        c => char::from(c),
    }
}

/// A mosaic as a Unicode sextant ("Symbols for Legacy Computing").
pub fn sextant(m: usize) -> char {
    match m {
        0 => ' ',
        21 => '▌',
        42 => '▐',
        63 => '█',
        _ => {
            let skip = usize::from(m > 21) + usize::from(m > 42);
            char::from_u32(0x1FB00 + (m - 1 - skip) as u32).unwrap_or(' ')
        }
    }
}

/// What a cell shows, as Unicode.
pub fn fallback_char(cell: &Cell) -> char {
    if cell.is_empty() {
        return ' ';
    }
    let ch = (cell.code & CHAR_MASK) as u8;
    if cell.code & MOSAIC != 0 {
        sextant(mosaic_bits(ch))
    } else {
        uk_char(ch)
    }
}

/// Plain text: one line per row, trailing blanks trimmed. The lower row
/// of double-height text is left blank so words appear once.
pub fn to_text(rows: &[Row]) -> String {
    let mut s = String::new();
    for row in rows.iter().filter(|r| !r.separator) {
        let line: String = row
            .cells
            .iter()
            .map(|c| {
                if page::part(c.code) == PART_BOTTOM {
                    ' '
                } else {
                    fallback_char(c)
                }
            })
            .collect();
        s.push_str(line.trim_end());
        s.push('\n');
    }
    s
}

/// The page codes as received, 40 per row (rows wrap on their own), with
/// attributes sent as ESC + 0x40–0x5F. Feeding this back redraws the rows.
pub fn to_viewdata(rows: &[Row]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows.iter().filter(|r| !r.separator) {
        for c in 0..COLS {
            let code = row.cells.get(c).map_or(b' ', |cell| {
                if cell.is_empty() {
                    b' '
                } else {
                    page::raw(cell.code)
                }
            });
            if code < 0x20 {
                out.extend([0x1B, code + 0x40]);
            } else {
                out.push(code);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::Page;
    use nightcarrier_core::Screen;

    #[test]
    fn sextants() {
        assert_eq!(sextant(1), '\u{1FB00}');
        assert_eq!(sextant(20), '\u{1FB13}');
        assert_eq!(sextant(22), '\u{1FB14}');
        assert_eq!(sextant(62), '\u{1FB3B}');
        assert_eq!(sextant(21), '▌');
    }

    #[test]
    fn text_and_round_trip() {
        let mut p = Page::default();
        let mut s = Screen::new(40, 24, true);
        p.feed(b"\x1bA#1 \x1bW\x7f\r\n\x1bMBig\r\nlost", &mut s);
        let text = to_text(&s.viewport_rows());
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], " £1  █");
        assert_eq!(lines[1], " Big");
        assert_eq!(lines[2], "", "double height's lower row");
        let bytes = to_viewdata(&s.viewport_rows());
        let mut again = Page::default();
        let mut s2 = Screen::new(40, 24, true);
        again.feed(&bytes, &mut s2);
        assert_eq!(s.viewport_rows(), s2.viewport_rows());
    }
}
