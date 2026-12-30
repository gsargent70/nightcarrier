//! What the CoCo's screen does with the bytes a board sends
//! (`docs/coco-spec.md`).

use nightcarrier_core::{Attrs, Cell, DEFAULT_BG, Screen};

/// Longest escape sequence skipped; anything longer is text again.
const MAX_SEQUENCE: u8 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Text,
    Escape,
    /// Inside `ESC [ …`, this many bytes in.
    Sequence(u8),
}

#[derive(Clone, Debug)]
pub struct Interpreter {
    /// The host rang the bell (TERM-12); cleared by `take_bell`.
    pub bell: bool,
    /// Text colour (a palette index).
    pub fg: u8,
    state: State,
}

impl Interpreter {
    pub fn new(fg: u8) -> Self {
        Interpreter {
            bell: false,
            fg,
            state: State::Text,
        }
    }

    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            self.byte(b, screen);
        }
        screen.end_batch();
    }

    fn byte(&mut self, b: u8, s: &mut Screen) {
        // Boards test for ANSI with sequences the CoCo doesn't have; they
        // are skipped whole rather than shown as litter.
        match (std::mem::replace(&mut self.state, State::Text), b) {
            (State::Escape, b'[') => {
                self.state = State::Sequence(0);
                return;
            }
            (State::Sequence(_), 0x40..=0x7E) => return,
            (State::Sequence(n), 0x20..=0x3F) if n < MAX_SEQUENCE => {
                self.state = State::Sequence(n + 1);
                return;
            }
            _ => {}
        }
        match b {
            0x07 => self.bell = true,
            0x08 => {
                let (row, col) = s.cursor();
                if row > s.top() || col > 0 {
                    s.cursor_left();
                }
            }
            0x09 => {
                let (row, col) = s.cursor();
                s.goto(row - s.top(), (col / 8 + 1) * 8);
            }
            0x0A => s.line_feed(),
            0x0C => s.clear(),
            0x0D => s.carriage_return(),
            0x1B => self.state = State::Escape,
            0x20..=0x7E => s.put(Cell {
                code: u32::from(b),
                fg: self.fg,
                bg: DEFAULT_BG,
                attrs: Attrs::NONE,
            }),
            // Block graphics: three bits of colour, four of quarters, on
            // black.
            0x80..=0xFF => s.put(Cell {
                code: u32::from(b),
                fg: 1 + (b >> 4 & 7),
                bg: 0,
                attrs: Attrs::NONE,
            }),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{COLS, ROWS};

    fn run(bytes: &[u8]) -> Screen {
        let mut s = Screen::new(COLS, ROWS, true);
        Interpreter::new(9).feed(bytes, &mut s);
        s
    }

    fn text(s: &Screen) -> String {
        crate::export::to_text(&s.viewport_rows())
            .trim_end()
            .to_string()
    }

    #[test]
    fn control_codes() {
        assert_eq!(text(&run(b"AB\x08C\r\nD\tE")), "AC\nD       E");
        assert_eq!(text(&run(b"junk\x0cNEW\rX")), "XEW");
        assert_eq!(text(&run(b"A\x00\x01\x0e\x7fB")), "AB");
        // Tab stops at the last column.
        assert_eq!(run(&[0x09; 9]).cursor(), (0, 31));
    }

    #[test]
    fn backspace_goes_back_over_a_wrap_but_not_past_the_top() {
        let mut long = vec![b'X'; COLS];
        assert_eq!(run(&long).cursor(), (1, 0));
        long.extend_from_slice(b"\x08 \x08");
        assert_eq!(run(&long).cursor(), (0, 31));
        assert_eq!(run(b"\x08").cursor(), (0, 0));
    }

    #[test]
    fn escape_sequences_are_skipped() {
        // Synchronet's test for ANSI, as COCONet sends it.
        let s = run(b"\x1b[s\x1b[0c\x1b[255B\x1b[30;40m\x08_\x1b[6n\x1b[u\x1b[!_\x0cHI");
        assert_eq!(text(&s), "HI");
        // Cut short by a control code, which still works.
        assert_eq!(text(&run(b"A\x1b[12\r\nB")), "A\nB");
        assert_eq!(text(&run(b"A\x1bB\x1b\x1b[mC")), "ABC");
        // One that never ends gives up.
        let mut endless = b"\x1b[".to_vec();
        endless.extend_from_slice(&[b'1'; 40]);
        assert_eq!(text(&run(&endless)), "1".repeat(40 - 32));
    }

    #[test]
    fn block_graphics() {
        let s = run(&[0x80, 0x8F, 0x9A, 0xBF, 0xFF, b'A']);
        let cells = &s.rows()[0].cells;
        let looks: Vec<_> = cells.iter().map(|c| (c.code, c.fg, c.bg)).collect();
        assert_eq!(
            looks,
            [
                (0x80, 1, 0),
                (0x8F, 1, 0),
                (0x9A, 2, 0),
                (0xBF, 4, 0),
                (0xFF, 8, 0),
                (0x41, 9, DEFAULT_BG),
            ]
        );
    }
}
