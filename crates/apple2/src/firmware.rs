//! The Apple IIe / IIc 80-column firmware's text output, as seen by a
//! terminal (see docs/apple2-spec.md).
//!
//! Bit 7 is ignored. Control codes `$00`–`$1F` either do what the
//! firmware's `COUT` does with them or nothing; everything else prints.

use nightcarrier_core::{Attrs, Cell, DEFAULT_BG, Screen};

/// Cell codes of MouseText characters: this plus 0–31 (`$40`–`$5F`).
pub const MOUSETEXT: u32 = 0x100;

#[derive(Clone, Debug)]
pub struct Interpreter {
    /// The host rang the bell (TERM-12); cleared by the machine's
    /// `take_bell`.
    pub bell: bool,
    /// Text colour (a palette index).
    pub fg: u8,
    /// Ctrl-O: print in inverse video (Ctrl-N ends it).
    inverse: bool,
    /// ESC: inverse `@`–`_` print as MouseText (Ctrl-X ends it).
    mousetext: bool,
    /// The last byte was a CR, which already moved down a line.
    after_cr: bool,
}

impl Interpreter {
    pub fn new(fg: u8) -> Self {
        Interpreter {
            bell: false,
            fg,
            inverse: false,
            mousetext: false,
            after_cr: false,
        }
    }

    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            self.byte(b, screen);
        }
        screen.end_batch();
    }

    pub fn byte(&mut self, b: u8, s: &mut Screen) {
        let b = b & 0x7F;
        let after_cr = std::mem::take(&mut self.after_cr);
        match b {
            0x08 => backspace(s),
            // CR already moved down; a following LF (CR LF) doesn't again.
            0x0A if after_cr => {}
            0x0A => s.line_feed(),
            0x0B => clear_to_end_of_screen(s),
            0x0C => s.clear(),
            0x0D => {
                s.carriage_return();
                s.line_feed();
                self.after_cr = true;
            }
            0x0E => self.inverse = false,
            0x0F => self.inverse = true,
            0x16 => s.scroll_region_down(0, s.height() - 1),
            0x17 => s.scroll_region_up(0, s.height() - 1),
            0x18 => self.mousetext = false,
            0x1B => self.mousetext = true,
            0x19 => s.home(),
            0x1A => {
                let (row, _) = s.cursor();
                clear_row_from(s, row, 0);
            }
            0x1C => s.cursor_right(),
            0x1D => {
                let (row, col) = s.cursor();
                clear_row_from(s, row, col);
            }
            0x1F => s.cursor_up(),
            0x07 => self.bell = true,
            // 40/80 columns, quit and the unused codes.
            0x00..=0x1F => {}
            _ => s.put(self.cell(b)),
        }
    }

    fn cell(&self, b: u8) -> Cell {
        let (code, attrs) = if self.inverse && self.mousetext && (0x40..=0x5F).contains(&b) {
            (MOUSETEXT + u32::from(b - 0x40), Attrs::NONE)
        } else if self.inverse {
            (u32::from(b), Attrs::REVERSE)
        } else {
            (u32::from(b), Attrs::NONE)
        };
        Cell {
            code,
            fg: self.fg,
            bg: DEFAULT_BG,
            attrs,
        }
    }
}

/// Step left; from column 0 to the end of the row above. Nothing is erased.
fn backspace(s: &mut Screen) {
    let (row, col) = s.cursor();
    if col > 0 {
        s.goto(row - s.top(), col - 1);
    } else if row > s.top() {
        s.goto(row - s.top() - 1, s.cols() - 1);
    }
}

/// Blank row `row` (absolute) from column `col` on.
fn clear_row_from(s: &mut Screen, row: usize, col: usize) {
    let len = s.row(row).map_or(0, |r| r.cells.len());
    for c in col..len {
        *s.cell_mut(row, c) = Cell::EMPTY;
    }
}

fn clear_to_end_of_screen(s: &mut Screen) {
    let (row, col) = s.cursor();
    clear_row_from(s, row, col);
    for r in row + 1..s.top() + s.height() {
        clear_row_from(s, r, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(bytes: &[u8]) -> Screen {
        let mut s = Screen::new(40, 24, true);
        Interpreter::new(1).feed(bytes, &mut s);
        s
    }

    fn text(s: &Screen, row: usize) -> String {
        s.row(row).map_or(String::new(), |r| {
            r.cells
                .iter()
                .map(|c| match c.code {
                    0 => ' ',
                    c if c >= MOUSETEXT => '#',
                    c => char::from(c as u8),
                })
                .collect::<String>()
                .trim_end()
                .to_string()
        })
    }

    #[test]
    fn high_bit_is_ignored() {
        let s = run(b"\xC8\xC9 there");
        assert_eq!(text(&s, 0), "HI there");
        assert!(s.rows()[0].cells.iter().all(|c| c.attrs == Attrs::NONE));
    }

    #[test]
    fn cr_is_a_new_line_and_crlf_is_one_too() {
        let s = run(b"one\rtwo\r\nthree\n\rfour");
        assert_eq!(
            (0..5).map(|r| text(&s, r)).collect::<Vec<_>>(),
            ["one", "two", "three", "", "four"]
        );
        assert_eq!(s.cursor(), (4, 4));
    }

    #[test]
    fn a_full_row_wraps_at_once() {
        let s = run(&[b'x'; 40]);
        assert_eq!(s.cursor(), (1, 0));
    }

    #[test]
    fn inverse_and_mousetext() {
        let s = run(b"\x0fAB\x1bAB\x18A\x0eA\x1bA");
        let cells = &s.rows()[0].cells;
        let got: Vec<_> = cells.iter().map(|c| (c.code, c.attrs)).collect();
        assert_eq!(
            got,
            [
                (0x41, Attrs::REVERSE),
                (0x42, Attrs::REVERSE),
                (MOUSETEXT + 1, Attrs::NONE),
                (MOUSETEXT + 2, Attrs::NONE),
                (0x41, Attrs::REVERSE),
                (0x41, Attrs::NONE),
                (0x41, Attrs::NONE),
            ]
        );
        // Only `@`–`_` have MouseText forms.
        let s = run(b"\x0f\x1ba1");
        assert_eq!(s.rows()[0].cells[0].attrs, Attrs::REVERSE);
        assert_eq!(s.rows()[0].cells[1].code, 0x31);
    }

    #[test]
    fn cursor_and_clearing() {
        // Home, forward space, clear to end of line.
        let s = run(b"abcdef\x19\x1c\x1c\x1d");
        assert_eq!(text(&s, 0), "ab");
        // Backspace moves without erasing and wraps to the row above.
        let s = run(b"ab\rc\x08Z");
        assert_eq!((text(&s, 0), text(&s, 1)), ("ab".into(), "Z".into()));
        assert_eq!(s.cursor(), (1, 1));
        let s = run(b"ab\r\x08Z");
        assert_eq!(text(&s, 0).len(), 40, "Z in the last column");
        // Clear line keeps the cursor where it is.
        let s = run(b"hello\x1aX");
        assert_eq!(text(&s, 0), "     X");
        // Clear to end of screen.
        let s = run(b"aaaa\rbbbb\rcccc\x19\x1c\x0b");
        assert_eq!(
            (0..3).map(|r| text(&s, r)).collect::<Vec<_>>(),
            ["a", "", ""]
        );
        // Cursor up stops at the top; clear screen homes.
        let s = run(b"a\x1f\x1fb\x0cc");
        assert_eq!((text(&s, 0), s.cursor()), ("c".into(), (0, 1)));
    }

    #[test]
    fn scrolling() {
        let s = run(b"top\rnext\x16");
        assert_eq!(
            (text(&s, 0), text(&s, 1), text(&s, 2)),
            ("".into(), "top".into(), "next".into())
        );
        let s = run(b"top\rnext\x17");
        assert_eq!(text(&s, 0), "next");
        let mut lines = Vec::new();
        for i in 0..30 {
            lines.extend_from_slice(format!("line {i}\r").as_bytes());
        }
        let s = run(&lines);
        assert_eq!(text(&s, 0), "line 7");
        assert_eq!(s.cursor(), (23, 0));
    }

    #[test]
    fn ignored_codes_print_nothing() {
        let s = run(b"a\x00\x07\x09\x11\x12\x15\x1eb");
        assert_eq!(text(&s, 0), "ab");
    }
}
