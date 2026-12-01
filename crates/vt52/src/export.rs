//! Text and native copies of VT52-family screens.

use nightcarrier_core::{Attrs, Cell, Row};

/// VT52 graphics mode characters `^` … `~` as Unicode (approximate: the
/// VT52's scan-line characters become box lines, its fraction `1/` a slash).
const GRAPHICS: [char; 33] = [
    ' ', ' ', ' ', '█', '⅟', '³', '⁵', '⁷', '°', '±', '→', '…', '÷', '↓', '⎺', '⎺', '⎻', '⎻', '─',
    '─', '⎼', '⎼', '⎽', '⎽', '₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '¶',
];

/// A cell's character for a plain-text copy.
pub fn fallback_char(cell: &Cell) -> char {
    let code = cell.code as u8;
    if cell.attrs.contains(Attrs::ALT_CHARSET) && (0x5E..=0x7E).contains(&code) {
        return GRAPHICS[usize::from(code - 0x5E)];
    }
    match code {
        0x20..=0x7E => code as char,
        _ => ' ',
    }
}

/// The CP437 glyph a VT52 graphics character is drawn with (the PC font
/// has no scan lines or subscripts, so these are the nearest shapes).
pub fn graphics_glyph(code: u8) -> u8 {
    match code {
        0x61 => 0xDB,                        // solid block
        0x66 => 0xF8,                        // degree
        0x67 => 0xF1,                        // plus or minus
        0x68 => 0x1A,                        // right arrow
        0x6A => 0xF6,                        // division
        0x6B => 0x19,                        // down arrow
        0x6C..=0x72 => 0xC4,                 // scan lines
        0x73..=0x7C => b'0' + (code - 0x73), // subscript digits
        0x7D | 0x7E => 0x14,                 // paragraph
        0x5E..=0x60 => b' ',
        other => other,
    }
}

/// An Atari ST cell's character for a plain-text copy.
pub fn st_char(cell: &Cell) -> char {
    if cell.is_empty() {
        ' '
    } else {
        crate::st::TABLE[usize::from(cell.code as u8)]
    }
}

/// Atari ST rows as text.
pub fn st_text(rows: &[Row]) -> String {
    let mut out = String::new();
    for row in rows {
        let line: String = row.cells.iter().map(st_char).collect();
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// Atari ST rows as the bytes that draw them: colours (`ESC b` / `ESC c`
/// with `'0'` + the colour) as they change, CR LF between rows. Reverse
/// video is already in the cells' colours. It starts from the entry's
/// colours; a cell on the screen's background goes back to `bg`.
pub fn st_stream(rows: &[Row], fg: u8, bg: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut cur_fg, mut cur_bg) = (fg, bg);
    for (i, row) in rows.iter().enumerate() {
        let end = row
            .cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |p| p + 1);
        for cell in &row.cells[..end] {
            if cell.is_empty() {
                out.push(b' ');
                continue;
            }
            if cell.fg != cur_fg {
                out.extend_from_slice(&[0x1B, b'b', b'0' + cell.fg]);
                cur_fg = cell.fg;
            }
            let want_bg = if cell.bg == nightcarrier_core::DEFAULT_BG {
                bg
            } else {
                cell.bg
            };
            if want_bg != cur_bg {
                out.extend_from_slice(&[0x1B, b'c', b'0' + want_bg]);
                cur_bg = want_bg;
            }
            out.push(cell.code as u8);
        }
        if i + 1 < rows.len() {
            out.extend_from_slice(b"\r\n");
        }
    }
    out
}

/// An MSX cell's character for a plain-text copy.
pub fn msx_char(cell: &Cell) -> char {
    if cell.is_empty() {
        ' '
    } else {
        crate::msx::TABLE[usize::from(cell.code as u8)]
    }
}

/// MSX rows as text.
pub fn msx_text(rows: &[Row]) -> String {
    let mut out = String::new();
    for row in rows {
        let line: String = row.cells.iter().map(msx_char).collect();
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// MSX rows as the bytes that draw them: graphic characters as `$01` +
/// `$40`–`$5F`, CR LF between rows.
pub fn msx_stream(rows: &[Row]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let end = row
            .cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |p| p + 1);
        for cell in &row.cells[..end] {
            match cell.code as u8 {
                0 => out.push(b' '),
                c @ 0x01..=0x1F => out.extend_from_slice(&[0x01, c + 0x40]),
                c => out.push(c),
            }
        }
        if i + 1 < rows.len() {
            out.extend_from_slice(b"\r\n");
        }
    }
    out
}

/// The rows as text, one line each.
pub fn to_text(rows: &[Row]) -> String {
    let mut out = String::new();
    for row in rows {
        let line: String = row.cells.iter().map(fallback_char).collect();
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// The rows as bytes the terminal would draw them from: text with CR LF
/// line ends (graphics characters inside `ESC F` … `ESC G` on a VT52).
pub fn to_stream(rows: &[Row], vt52: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut graphics = false;
    for (i, row) in rows.iter().enumerate() {
        let end = row
            .cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |p| p + 1);
        for cell in &row.cells[..end] {
            let g = vt52 && cell.attrs.contains(Attrs::ALT_CHARSET);
            if g != graphics {
                out.extend_from_slice(if g { b"\x1bF" } else { b"\x1bG" });
                graphics = g;
            }
            out.push(if cell.is_empty() {
                b' '
            } else {
                cell.code as u8
            });
        }
        if i + 1 < rows.len() {
            out.extend_from_slice(b"\r\n");
        }
    }
    if graphics {
        out.extend_from_slice(b"\x1bG");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interp::{Flavour, Interpreter};
    use nightcarrier_core::Screen;

    #[test]
    fn round_trip() {
        let mut s = Screen::new(80, 24, false);
        let mut i = Interpreter::new(Flavour::Dec, 7);
        i.feed(b"hello\r\n\x1bFa\x1bG there", &mut s);
        let rows = s.viewport_rows();
        assert_eq!(to_text(&rows[..2]), "hello\n█ there\n");
        let stream = to_stream(&rows[..2], true);
        assert_eq!(stream, b"hello\r\n\x1bFa\x1bG there");
        let mut again = Screen::new(80, 24, false);
        Interpreter::new(Flavour::Dec, 7).feed(&stream, &mut again);
        assert_eq!(again.viewport_rows()[..2], rows[..2]);
    }
}
