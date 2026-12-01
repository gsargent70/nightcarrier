//! The VT52 family's screen codes (`docs/vt52-spec.md`).
//!
//! One interpreter, two flavours so far:
//! - [`Flavour::Dec`]: DEC's VT52. `ESC` + a letter moves the cursor,
//!   erases or enters graphics mode; `ESC Y row col` positions; no wrap at
//!   the right edge (the last column is overwritten).
//! - [`Flavour::Kaypro`]: the ADM-3A codes CP/M programs use (`ESC = row
//!   col`, Ctrl-Z clears, Ctrl-K / Ctrl-L / Ctrl-H move), with the Kaypro's
//!   extras (insert and delete line, erase, attributes); it wraps.

use nightcarrier_core::{Attrs, Cell, Screen};

/// Which terminal's codes to follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavour {
    Dec,
    Kaypro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Ground,
    Esc,
    /// `ESC Y` (VT52) or `ESC =` (ADM-3A): the row byte next.
    Row,
    /// …then the column byte.
    Col(u8),
    /// Kaypro `ESC B` / `ESC C`: the attribute digit next.
    Attr(bool),
    /// Bytes to skip (Kaypro pixel and line-drawing parameters).
    Skip(u8),
}

pub struct Interpreter {
    pub flavour: Flavour,
    pub fg: u8,
    state: State,
    /// VT52 graphics mode (`ESC F` … `ESC G`).
    graphics: bool,
    attrs: Attrs,
    /// Answers owed to the host (VT52 `ESC Z` identify).
    pub reply: Vec<u8>,
    /// The host rang the bell; cleared by the machine's `take_bell`.
    pub bell: bool,
    /// The cursor is shown.
    pub cursor_visible: bool,
    saved: Option<(usize, usize)>,
}

/// The column `n` past the left edge after a TAB: the next multiple of 8.
fn next_tab(col: usize, cols: usize) -> usize {
    ((col / 8 + 1) * 8).min(cols - 1)
}

/// The cursor's viewport row.
fn row_of(s: &Screen) -> usize {
    s.cursor().0 - s.top()
}

/// Erase from `col` to the end of viewport row `row`.
pub fn clear_row_from(s: &mut Screen, row: usize, col: usize) {
    let r = s.top() + row;
    let len = s.row(r).map_or(0, |x| x.cells.len());
    for c in col..len {
        *s.cell_mut(r, c) = Cell::EMPTY;
    }
}

impl Interpreter {
    pub fn new(flavour: Flavour, fg: u8) -> Self {
        Interpreter {
            flavour,
            fg,
            state: State::Ground,
            graphics: false,
            attrs: Attrs::NONE,
            reply: Vec::new(),
            bell: false,
            cursor_visible: true,
            saved: None,
        }
    }

    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            self.byte(b, screen);
        }
        screen.end_batch();
    }

    /// Wrap at the right edge? (VT52: no, the last column is overwritten.)
    fn wraps(&self) -> bool {
        self.flavour == Flavour::Kaypro
    }

    fn put(&mut self, code: u8, s: &mut Screen) {
        let mut attrs = self.attrs;
        attrs.set(
            Attrs::ALT_CHARSET,
            self.graphics && (0x5E..=0x7E).contains(&code),
        );
        let cell = Cell {
            code: u32::from(code),
            fg: self.fg,
            bg: 0,
            attrs,
        };
        let (r, c) = s.cursor();
        if self.wraps() || c + 1 < s.cols() {
            s.put(cell);
        } else {
            *s.cell_mut(r, c) = cell;
        }
    }

    pub fn byte(&mut self, b: u8, s: &mut Screen) {
        match self.state {
            State::Ground => self.ground(b, s),
            State::Esc => {
                self.state = State::Ground;
                match self.flavour {
                    Flavour::Dec => self.dec_escape(b, s),
                    Flavour::Kaypro => self.kaypro_escape(b, s),
                }
            }
            State::Row => self.state = State::Col(b),
            State::Col(row) => {
                self.state = State::Ground;
                let row = usize::from(row.saturating_sub(32));
                let col = usize::from(b.saturating_sub(32));
                // Out of range: VT52 ignores a bad row; both clamp columns.
                if row < s.height() {
                    s.goto(row, col);
                }
            }
            State::Attr(on) => {
                self.state = State::Ground;
                self.kaypro_attr(b, on, s);
            }
            State::Skip(n) => {
                self.state = if n > 1 {
                    State::Skip(n - 1)
                } else {
                    State::Ground
                };
            }
        }
    }

    fn ground(&mut self, b: u8, s: &mut Screen) {
        let (row, col) = (row_of(s), s.cursor().1);
        match (self.flavour, b) {
            (_, 0x1B) => self.state = State::Esc,
            (_, 0x07) => self.bell = true,
            (_, 0x08) => {
                if col > 0 {
                    s.goto(row, col - 1);
                }
            }
            (_, 0x09) => s.goto(row, next_tab(col, s.cols())),
            (_, 0x0A) => s.line_feed(),
            (_, 0x0D) => s.carriage_return(),
            // ADM-3A cursor keys and clearing, as CP/M programs send them.
            (Flavour::Kaypro, 0x0B) => s.cursor_up(),
            (Flavour::Kaypro, 0x0C) => {
                if col + 1 < s.cols() {
                    s.goto(row, col + 1);
                }
            }
            (Flavour::Kaypro, 0x1A) => {
                s.clear();
                s.home();
            }
            (Flavour::Kaypro, 0x1E) => s.home(),
            (Flavour::Kaypro, 0x17) => self.clear_to_end_of_screen(s),
            (Flavour::Kaypro, 0x18) => clear_row_from(s, row, col),
            (_, 0x20..=0x7E) => self.put(b, s),
            _ => {} // other controls, DEL and 8-bit bytes
        }
    }

    fn clear_to_end_of_screen(&mut self, s: &mut Screen) {
        let (row, col) = (row_of(s), s.cursor().1);
        clear_row_from(s, row, col);
        for r in row + 1..s.height() {
            clear_row_from(s, r, 0);
        }
    }

    /// `ESC` + `b` on a VT52.
    fn dec_escape(&mut self, b: u8, s: &mut Screen) {
        let (row, col) = (row_of(s), s.cursor().1);
        match b {
            b'A' => s.cursor_up(),
            b'B' => {
                if row + 1 < s.height() {
                    s.goto(row + 1, col);
                }
            }
            b'C' => {
                if col + 1 < s.cols() {
                    s.goto(row, col + 1);
                }
            }
            b'D' => {
                if col > 0 {
                    s.goto(row, col - 1);
                }
            }
            b'F' => self.graphics = true,
            b'G' => self.graphics = false,
            b'H' => s.home(),
            b'I' => {
                // Reverse line feed: up, scrolling down at the top.
                if row == 0 {
                    s.scroll_region_down(0, s.height() - 1);
                } else {
                    s.cursor_up();
                }
            }
            b'J' => self.clear_to_end_of_screen(s),
            b'K' => clear_row_from(s, row, col),
            b'Y' => self.state = State::Row,
            // Identify: "I'm a VT52 without a copier".
            b'Z' => self.reply.extend_from_slice(b"\x1b/K"),
            // Keypad modes, hold screen, ANSI mode: nothing to draw.
            _ => {}
        }
    }

    /// `ESC` + `b` on a Kaypro (ADM-3A plus extras).
    fn kaypro_escape(&mut self, b: u8, s: &mut Screen) {
        let (row, col) = (row_of(s), s.cursor().1);
        match b {
            b'=' => self.state = State::Row,
            b'E' => s.insert_line(),
            b'R' => s.delete_line(),
            b'T' => clear_row_from(s, row, col),
            b'Y' => self.clear_to_end_of_screen(s),
            b'B' => self.state = State::Attr(true),
            b'C' => self.state = State::Attr(false),
            // Pixel set / clear: two coordinates; line draw: four.
            b'*' | b' ' => self.state = State::Skip(2),
            b'L' | b'D' => self.state = State::Skip(4),
            _ => {}
        }
    }

    fn kaypro_attr(&mut self, b: u8, on: bool, s: &mut Screen) {
        match b {
            b'0' => self.attrs.set(Attrs::REVERSE, on),
            b'2' => self.attrs.set(Attrs::BLINK, on),
            b'3' => self.attrs.set(Attrs::UNDERLINE, on),
            b'4' => self.cursor_visible = on,
            b'6' => {
                let (r, c) = (row_of(s), s.cursor().1);
                self.saved = Some((r, c));
            }
            b'7' => {
                if let Some((r, c)) = self.saved {
                    s.goto(r, c);
                }
            }
            // 1: half intensity; 5: the video mode. Not shown.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(flavour: Flavour, bytes: &[u8]) -> (Screen, Interpreter) {
        let mut s = Screen::new(80, 24, false);
        let mut i = Interpreter::new(flavour, 7);
        i.feed(bytes, &mut s);
        (s, i)
    }

    fn text(s: &Screen, r: usize) -> String {
        s.row(s.top() + r).map_or(String::new(), |row| {
            row.cells
                .iter()
                .map(|c| {
                    if c.is_empty() {
                        ' '
                    } else {
                        c.code as u8 as char
                    }
                })
                .collect::<String>()
                .trim_end()
                .to_string()
        })
    }

    #[test]
    fn vt52_cursor_and_erase() {
        // ESC Y positions (row and column + 32), ESC H homes.
        let (s, _) = run(Flavour::Dec, b"\x1bY\x22\x25X\x1bHA");
        assert_eq!(text(&s, 0), "A");
        assert_eq!(text(&s, 2), "     X");
        // Moves stop at the edges.
        let (s, _) = run(Flavour::Dec, b"\x1bA\x1bD\x1bDa\x1bC\x1bCb");
        assert_eq!(text(&s, 0), "a  b");
        // Erase to end of line and screen.
        let (s, _) = run(Flavour::Dec, b"hello\r\nworld\x1bH\x1bC\x1bC\x1bK");
        assert_eq!((text(&s, 0), text(&s, 1)), ("he".into(), "world".into()));
        let (s, _) = run(Flavour::Dec, b"hello\r\nworld\x1bH\x1bC\x1bJ");
        assert_eq!((text(&s, 0), text(&s, 1)), ("h".into(), "".into()));
        // A row past the bottom is ignored.
        let (s, _) = run(Flavour::Dec, b"\x1bY\x7f\x20Z");
        assert_eq!(text(&s, 0), "Z");
    }

    #[test]
    fn vt52_does_not_wrap() {
        let mut line = vec![b'x'; 79];
        line.extend_from_slice(b"YZ");
        let (s, _) = run(Flavour::Dec, &line);
        assert_eq!(s.cursor(), (0, 79));
        assert_eq!(text(&s, 0).len(), 80);
        assert!(text(&s, 0).ends_with('Z'));
    }

    #[test]
    fn vt52_reverse_line_feed_scrolls_at_the_top() {
        let (s, _) = run(Flavour::Dec, b"first\x1bIsecond");
        assert_eq!(
            (text(&s, 0), text(&s, 1)),
            ("     second".into(), "first".into())
        );
    }

    #[test]
    fn vt52_identify_graphics_and_bell() {
        let (s, i) = run(Flavour::Dec, b"\x1bZ\x07\x1bFa\x1bGa");
        assert_eq!(i.reply, b"\x1b/K");
        assert!(i.bell);
        let cells = &s.rows()[0].cells;
        assert!(cells[0].attrs.contains(Attrs::ALT_CHARSET));
        assert!(!cells[1].attrs.contains(Attrs::ALT_CHARSET));
    }

    #[test]
    fn tabs_go_to_the_next_eighth_column() {
        let (s, _) = run(Flavour::Dec, b"a\tb\tc");
        assert_eq!(text(&s, 0), "a       b       c");
    }

    #[test]
    fn kaypro_adm3a_codes() {
        // ESC = row col; Ctrl-Z clears and homes; Ctrl-^ homes.
        let (s, _) = run(Flavour::Kaypro, b"junk\x1a\x1b=\x21\x23X\x1eA");
        assert_eq!((text(&s, 0), text(&s, 1)), ("A".into(), "   X".into()));
        // Ctrl-K up, Ctrl-L right, Ctrl-H left.
        let (s, _) = run(Flavour::Kaypro, b"\r\n\x0b\x0c\x0cab\x08c");
        assert_eq!(text(&s, 0), "  ac");
        // It wraps.
        let (s, _) = run(Flavour::Kaypro, &[b'x'; 81]);
        assert_eq!(s.cursor(), (1, 1));
    }

    #[test]
    fn kaypro_extras() {
        // Insert and delete line.
        let (s, _) = run(Flavour::Kaypro, b"one\r\ntwo\x1e\x1bE");
        assert_eq!(
            (text(&s, 0), text(&s, 1), text(&s, 2)),
            ("".into(), "one".into(), "two".into())
        );
        let (s, _) = run(Flavour::Kaypro, b"one\r\ntwo\x1e\x1bR");
        assert_eq!(text(&s, 0), "two");
        // Clear to end of line (ESC T, Ctrl-X) and of screen (ESC Y, Ctrl-W).
        let (s, _) = run(Flavour::Kaypro, b"hello\x08\x08\x08\x1bT");
        assert_eq!(text(&s, 0), "he");
        let (s, _) = run(Flavour::Kaypro, b"one\r\ntwo\x1e\x0c\x17");
        assert_eq!((text(&s, 0), text(&s, 1)), ("o".into(), "".into()));
        // Reverse video on and off; the cursor; pixel commands are skipped.
        let (s, i) = run(Flavour::Kaypro, b"\x1bB0r\x1bC0n\x1bC4\x1b*\x40\x40p");
        let cells = &s.rows()[0].cells;
        assert!(cells[0].attrs.contains(Attrs::REVERSE));
        assert!(!cells[1].attrs.contains(Attrs::REVERSE));
        assert_eq!(cells[2].code, u32::from(b'p'));
        assert!(!i.cursor_visible);
        // Save and restore the cursor.
        let (s, _) = run(Flavour::Kaypro, b"ab\x1bB6\r\nxyz\x1bB7Q");
        assert_eq!(text(&s, 0), "abQ");
    }
}
