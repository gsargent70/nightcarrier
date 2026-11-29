//! Selection / screenshot export.

use nightcarrier_core::{Attrs, Cell, Row};

use crate::colors::code_for_colour;
use crate::model::Model;

/// A cell that prints as nothing visible on its own: unwritten, or a plain
/// (non-reverse) space.
fn is_blank(cell: &Cell) -> bool {
    cell.is_empty()
        || (matches!(cell.code as u8, 0x20 | 0xA0) && !cell.attrs.contains(Attrs::REVERSE))
}

/// Serialise rows to a PETSCII stream that reproduces them when fed back
/// through the interpreter.
///
/// Per cell, charset / reverse / colour codes are emitted only when they
/// change. Rows are separated by RETURN, with three refinements over the
/// original so a full screen round-trips exactly:
/// - trailing blank cells are trimmed;
/// - a full-width row gets no RETURN (the cursor already wrapped; a
///   RETURN would add a blank line, as on a real C64);
/// - no RETURN after the last row (it would scroll a full screen).
///
/// Reverse state is re-asserted after each RETURN, which turns reverse off on
/// the receiver.
pub fn to_petscii(rows: &[Row], model: Model) -> Vec<u8> {
    let cols = model.size().0;
    let mut out = Vec::new();
    let mut lower: Option<bool> = None;
    let mut reverse: Option<bool> = None;
    let mut flash: Option<bool> = None;
    let mut underline: Option<bool> = None;
    let mut colour: Option<u8> = None;
    // Drop trailing rows with nothing visible.
    let used = rows
        .iter()
        .rposition(|r| r.cells.iter().any(|c| !is_blank(c)))
        .map_or(0, |i| i + 1);
    for (i, row) in rows[..used].iter().enumerate() {
        let len = row
            .cells
            .iter()
            .rposition(|c| !is_blank(c))
            .map_or(0, |i| i + 1);
        for cell in &row.cells[..len] {
            let (code, rev) = if cell.is_empty() {
                (0x20, false)
            } else {
                (cell.code as u8, cell.attrs.contains(Attrs::REVERSE))
            };
            let alt = cell.attrs.contains(Attrs::ALT_CHARSET);
            if lower != Some(alt) {
                out.push(if alt { 0x0E } else { 0x8E });
                lower = Some(alt);
            }
            if reverse != Some(rev) {
                out.push(if rev { 0x12 } else { 0x92 });
                reverse = Some(rev);
            }
            if let Some((flash_on, flash_off)) = model.flash_codes() {
                let on = cell.attrs.contains(Attrs::BLINK);
                if flash != Some(on) {
                    out.push(if on { flash_on } else { flash_off });
                    flash = Some(on);
                }
            }
            if model.has_underline() {
                let on = cell.attrs.contains(Attrs::UNDERLINE);
                if underline != Some(on) {
                    out.push(if on { 0x02 } else { 0x82 });
                    underline = Some(on);
                }
            }
            if !cell.is_empty()
                && colour != Some(cell.fg)
                && let Some(code) = model.code_for_palette(cell.fg)
            {
                out.push(code_for_colour(code));
                colour = Some(cell.fg);
            }
            out.push(code);
        }
        let last = i + 1 == used;
        if !last && len < cols {
            out.push(0x0D);
            reverse = Some(false);
            flash = flash.map(|_| false);
            underline = underline.map(|_| false);
        }
    }
    out
}

/// ASCII approximation of one cell.
pub fn cell_to_ascii(cell: &Cell) -> char {
    if cell.is_empty() {
        return ' ';
    }
    let b = cell.code as u8;
    let lower = cell.attrs.contains(Attrs::ALT_CHARSET);
    match b {
        0xA0 | 0xE0 => ' ',
        0x20..=0x40 | 0x5B | 0x5D => b as char,
        0x41..=0x5A => {
            if lower {
                (b + 0x20) as char
            } else {
                b as char
            }
        }
        0xC1..=0xDA if lower => (b - 0x80) as char,
        0x61..=0x7A if lower => (b - 0x20) as char,
        _ => '?',
    }
}

/// Plain text export: one line per row, trailing spaces trimmed.
pub fn to_text(rows: &[Row]) -> String {
    let mut s = String::new();
    for row in rows {
        let line: String = row.cells.iter().map(cell_to_ascii).collect();
        s.push_str(line.trim_end());
        s.push('\n');
    }
    s
}

/// Unicode approximation used for on-screen display when no character ROM
/// is available.
pub fn fallback_char(cell: &Cell) -> char {
    if cell.is_empty() {
        return ' ';
    }
    match cell.code as u8 {
        0x5C => '£',
        0x5E => '↑',
        0x5F => '←',
        0x60 | 0xC0 => '─',
        0x7D | 0xDD => '│',
        0x7B | 0xDB => '┼',
        0x7E | 0xDE | 0xA6 => '▒',
        0xA1 => '▌',
        0xA2 => '▄',
        0xA3 | 0xB7 => '▔',
        0xA4 | 0xAF => '▁',
        0xA5 | 0xB4 => '▏',
        0xA7 | 0xAA => '▕',
        0xA8 => '▒',
        0xA9 => '◤',
        0xAB => '├',
        0xAC => '▗',
        0xAD => '└',
        0xAE => '┐',
        0xB0 => '┌',
        0xB1 => '┴',
        0xB2 => '┬',
        0xB3 => '┤',
        0xBA => '▖',
        0xBB => '▝',
        0xBC => '▘',
        0xBD => '┘',
        0xBE => '▝',
        0xBF => '▚',
        0xFF | 0x7F => 'π',
        _ => match cell_to_ascii(cell) {
            '?' if cell.code as u8 != b'?' => '·',
            c => c,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::petscii::Interpreter;
    use nightcarrier_core::Screen;

    fn parse(bytes: &[u8]) -> Screen {
        let mut i = Interpreter::new(15);
        let mut s = Screen::new(40, 25, false);
        i.feed(bytes, &mut s);
        s
    }

    #[test]
    fn petscii_round_trip() {
        let src = b"\x05HELLO \x12\x1cRED\x92\r\x0e\x9eLower Case\r";
        let a = parse(src);
        let rows = a.viewport_rows();
        let used: Vec<Row> = rows.into_iter().take(2).collect();
        let b = parse(&to_petscii(&used, Model::C64));
        for r in 0..2 {
            let strip = |row: &Row| -> Vec<(u32, u8, u8)> {
                row.cells
                    .iter()
                    .map(|c| (c.code, c.fg, c.attrs.bits()))
                    .collect()
            };
            assert_eq!(strip(&a.rows()[r]), strip(&b.rows()[r]), "row {r}");
        }
    }

    /// A full 40×25 screen with full-width reverse bars must survive
    /// screenshot → PETSCII → fixed screen without shifting or scrolling.
    #[test]
    fn full_screen_round_trip() {
        let mut src = Vec::new();
        src.extend_from_slice(b"\x93\x12");
        src.extend_from_slice(&[b' '; 40]); // row 0: full-width reverse bar
        src.extend_from_slice(b"\x92\x9eTITLE LINE\r");
        for i in 2..24 {
            src.extend_from_slice(format!("\x05LINE {i}\r").as_bytes());
        }
        src.extend_from_slice(b"\x1cLAST ROW"); // row 24, no trailing RETURN
        let mut i = Interpreter::new(15);
        let mut a = Screen::new(40, 25, true);
        i.feed(&src, &mut a);
        let rows = a.viewport_rows();
        let mut j = Interpreter::new(15);
        let mut b = Screen::new(40, 25, true);
        j.feed(&to_petscii(&rows, Model::C64), &mut b);
        let visible = |s: &Screen| -> Vec<Vec<(u32, u8, u8)>> {
            s.viewport_rows()
                .iter()
                .map(|r| {
                    let mut v: Vec<_> = r
                        .cells
                        .iter()
                        .map(|c| {
                            (
                                if c.is_empty() { 0x20 } else { c.code },
                                c.fg,
                                c.attrs.bits(),
                            )
                        })
                        .collect();
                    while v.last().is_some_and(|c| c.0 == 0x20 && c.2 & 1 == 0) {
                        v.pop();
                    }
                    v
                })
                .collect()
        };
        assert_eq!(visible(&b), visible(&a));
        assert_eq!(b.rows()[0].cells.len(), 40, "reverse bar kept");
        assert_eq!(
            b.rows()[24].cells[0].code,
            b'L' as u32,
            "nothing scrolled off"
        );
    }

    #[test]
    fn ascii_follows_charset() {
        let s = parse(b"HI\r\x0eHI\xc8I");
        let t = to_text(&s.rows()[..2]);
        assert_eq!(t, "hi\nhiHi\n");
    }
}
