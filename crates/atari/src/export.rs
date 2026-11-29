//! Selection export and the no-font fallback glyphs.

use nightcarrier_core::{Cell, Row};

use crate::atascii::{EOL, cell_byte};

/// Unicode stand-ins for ATASCII `$00`–`$1F` (the control-key graphics).
const GRAPHICS: [char; 32] = [
    '♥', '┣', '┃', '┛', '┫', '┓', '╱', '╲', '◢', '▗', '◣', '▝', '▘', '▔', '▁', '▖', //
    '♣', '┏', '━', '╋', '●', '▄', '▎', '┳', '┻', '▌', '┗', '␛', '↑', '↓', '←', '→',
];

/// Unicode approximation of an ATASCII byte (inverse bit ignored).
pub fn atascii_char(b: u8) -> char {
    match b & 0x7F {
        a @ 0x00..=0x1F => GRAPHICS[a as usize],
        0x60 => '◆',
        0x7B => '♠',
        0x7D => '↰',
        0x7E => '◀',
        0x7F => '▶',
        a => a as char,
    }
}

/// The ATASCII byte for a Unicode character, if it has one.
pub fn char_atascii(ch: char) -> Option<u8> {
    match ch {
        ' '..='_' | 'a'..='z' | '|' => Some(ch as u8),
        '◆' => Some(0x60),
        '♠' => Some(0x7B),
        '↰' => Some(0x7D),
        '◀' => Some(0x7E),
        '▶' => Some(0x7F),
        _ => GRAPHICS.iter().position(|&g| g == ch).map(|i| i as u8),
    }
}

pub fn fallback_char(cell: &Cell) -> char {
    if cell.is_empty() {
        ' '
    } else {
        atascii_char(cell_byte(cell))
    }
}

/// Plain text: one line per row, trailing blanks trimmed.
pub fn to_text(rows: &[Row]) -> String {
    let mut s = String::new();
    for row in rows {
        let line: String = row.cells.iter().map(fallback_char).collect();
        s.push_str(line.trim_end());
        s.push('\n');
    }
    s
}

/// ATASCII: rows end with EOL except full-width rows (the cursor has
/// already wrapped) and the last row. Control codes print via ESC so the
/// stream reproduces the cells.
pub fn to_atascii(rows: &[Row], cols: usize) -> Vec<u8> {
    let used = rows
        .iter()
        .rposition(|r| r.cells.iter().any(|c| !c.is_empty()))
        .map_or(0, |i| i + 1);
    let mut out = Vec::new();
    for (i, row) in rows[..used].iter().enumerate() {
        let len = row
            .cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |i| i + 1);
        for cell in &row.cells[..len] {
            let b = if cell.is_empty() {
                b' '
            } else {
                cell_byte(cell)
            };
            if is_control(b) {
                out.push(0x1B);
            }
            out.push(b);
        }
        if i + 1 < used && len < cols {
            out.push(EOL);
        }
    }
    out
}

/// Bytes the screen editor obeys instead of printing.
pub const fn is_control(b: u8) -> bool {
    matches!(b, 0x1B..=0x1F | 0x7D..=0x7F | 0x9B..=0x9F | 0xFD..=0xFF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atascii::Interpreter;
    use nightcarrier_core::Screen;

    fn parse(bytes: &[u8]) -> Screen {
        let mut i = Interpreter::new(0x0E);
        let mut s = Screen::new(40, 24, true);
        i.feed(bytes, &mut s);
        s
    }

    #[test]
    fn atascii_round_trip_with_controls_and_full_rows() {
        let mut src = b"\x00\x1b\x1cHi \xc8\xe9\x9b".to_vec();
        src.extend_from_slice(&[b'='; 40]);
        src.extend_from_slice(b"\x1b\x7dEND");
        let a = parse(&src);
        let out = to_atascii(&a.viewport_rows(), 40);
        let b = parse(&out);
        assert_eq!(a.rows(), b.rows());
    }

    #[test]
    fn text_uses_unicode_graphics() {
        let s = parse(b"\x00\x12\x60 ok");
        assert_eq!(to_text(&s.viewport_rows()[..1]), "♥━◆ ok\n");
    }

    #[test]
    fn char_mapping_round_trips() {
        for b in 0u8..0x80 {
            assert_eq!(char_atascii(atascii_char(b)), Some(b), "byte {b:#x}");
        }
    }
}
