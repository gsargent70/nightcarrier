//! Selection export and the no-font fallback characters.

use nightcarrier_core::{Attrs, Cell, Row};

use crate::firmware::MOUSETEXT;

/// MouseText `$40`–`$5F` in Unicode (Unicode 13's Symbols for Legacy
/// Computing; the closed Apple is Apple's private-use U+F8FF). The IIe and
/// IIc forms: `$46`/`$47` are the running man.
pub const MOUSETEXT_CHARS: [char; 32] = [
    '\u{F8FF}',
    '⌘',
    '\u{1FBB0}',
    '⌛',
    '✓',
    '\u{1FBB1}',
    '\u{1FBB2}',
    '\u{1FBB3}', //
    '←',
    '…',
    '↓',
    '↑',
    '▔',
    '↲',
    '▉',
    '\u{1FBB5}', //
    '\u{1FBB6}',
    '\u{1FBB7}',
    '\u{1FBB8}',
    '─',
    '\u{1FB7C}',
    '→',
    '▒',
    '\u{1FB90}', //
    '\u{1FBB9}',
    '\u{1FBBA}',
    '▕',
    '◆',
    '\u{1FB80}',
    '\u{1FBBB}',
    '\u{1FBBC}',
    '▏',
];

pub fn fallback_char(cell: &Cell) -> char {
    match cell.code {
        0 => ' ',
        c if c >= MOUSETEXT => MOUSETEXT_CHARS[(c - MOUSETEXT) as usize & 0x1F],
        0x7F => '░',
        c => char::from(c as u8 & 0x7F),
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

/// The firmware's byte stream: text with Ctrl-O / Ctrl-N around inverse
/// video and ESC / Ctrl-X around MouseText. Rows end with CR, except
/// full-width rows (the cursor has already wrapped) and the last row.
pub fn to_stream(rows: &[Row], cols: usize) -> Vec<u8> {
    let used = rows
        .iter()
        .rposition(|r| r.cells.iter().any(|c| !c.is_empty()))
        .map_or(0, |i| i + 1);
    let mut out = Vec::new();
    let mut modes = Modes::default();
    for (i, row) in rows[..used].iter().enumerate() {
        let len = row
            .cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |i| i + 1);
        for cell in &row.cells[..len] {
            match cell.code {
                0 => {
                    modes.set(&mut out, false, modes.mousetext);
                    out.push(b' ');
                }
                c if c >= MOUSETEXT => {
                    modes.set(&mut out, true, true);
                    out.push(0x40 | ((c - MOUSETEXT) as u8 & 0x1F));
                }
                c => {
                    let b = c as u8 & 0x7F;
                    let inv = cell.attrs.contains(Attrs::REVERSE);
                    // Inverse `@`–`_` would come out as MouseText.
                    let mt = modes.mousetext && !(inv && (0x40..=0x5F).contains(&b));
                    modes.set(&mut out, inv, mt);
                    out.push(b);
                }
            }
        }
        if i + 1 < used && len < cols {
            out.push(0x0D);
        }
    }
    modes.set(&mut out, false, false);
    out
}

#[derive(Default)]
struct Modes {
    inverse: bool,
    mousetext: bool,
}

impl Modes {
    /// Switch inverse video and MouseText, sending the codes that change.
    fn set(&mut self, out: &mut Vec<u8>, inverse: bool, mousetext: bool) {
        if mousetext != self.mousetext {
            out.push(if mousetext { 0x1B } else { 0x18 });
            self.mousetext = mousetext;
        }
        if inverse != self.inverse {
            out.push(if inverse { 0x0F } else { 0x0E });
            self.inverse = inverse;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firmware::Interpreter;
    use nightcarrier_core::Screen;

    #[test]
    fn stream_reproduces_the_screen() {
        let input = b"Hello \x0fworld\x0e!\r\x0f\x1b@ABC\x18\x0e plain\r\r\x0f\x1b_\x0eX\x0fZ";
        let mut a = Screen::new(40, 24, true);
        Interpreter::new(1).feed(input, &mut a);
        let mut long = vec![b'x'; 40];
        long.extend_from_slice(b"y");
        Interpreter::new(1).feed(&long, &mut a);
        let rows = a.viewport_rows();
        let stream = to_stream(&rows, 40);
        let mut b = Screen::new(40, 24, true);
        Interpreter::new(1).feed(b"\x0c", &mut b);
        Interpreter::new(1).feed(&stream, &mut b);
        assert_eq!(b.viewport_rows(), rows);
        assert!(stream.ends_with(b"y\x18"), "MouseText off at the end");
    }

    #[test]
    fn text() {
        let mut s = Screen::new(40, 24, true);
        Interpreter::new(1).feed(b"Hi \x0f\x1bD\x18\x0e\x7f\rok", &mut s);
        assert_eq!(to_text(&s.viewport_rows()[..2]), "Hi ✓░\nok\n");
    }
}
