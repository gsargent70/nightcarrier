//! ATASCII stream interpreter: the Atari OS screen editor (E:) in
//! graphics mode 0, as seen by a terminal (see docs/atari-atascii-spec.md).
//!
//! The editor groups up to three physical rows into one *logical line*.
//! Wrapping, scrolling, delete line, backspace, insert/delete character and
//! tab stops all follow logical lines; `starts` records which viewport rows
//! begin one. Every rule here was checked against the real Atari OS in
//! atari800 (tools/atari-test).

use nightcarrier_core::{Attrs, Cell, DEFAULT_BG, Screen};

/// Cell codes carry this bit so ATASCII `$00` (a heart) isn't an empty cell.
pub const WRITTEN: u32 = 0x100;

pub const EOL: u8 = 0x9B;

/// Physical rows in one logical line, at most.
const MAX_LINE_ROWS: usize = 3;
/// Tab positions in a logical line (3 × 40).
const TAB_POSITIONS: usize = 120;

#[derive(Clone, Debug)]
pub struct Interpreter {
    /// The host rang the bell (TERM-12); cleared by the machine's
    /// `take_bell`.
    pub bell: bool,
    /// Text colour (an Atari colour byte).
    pub fg: u8,
    /// The next byte is displayed, not obeyed (after ESC).
    escape: bool,
    /// Tab stops by position within a logical line.
    tabs: [bool; TAB_POSITIONS],
    /// Per viewport row: does a logical line start here?
    starts: Vec<bool>,
}

impl Interpreter {
    pub fn new(fg: u8) -> Self {
        Interpreter {
            bell: false,
            fg,
            escape: false,
            tabs: std::array::from_fn(|p| p % 8 == 7),
            starts: Vec::new(),
        }
    }

    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            self.byte(b, screen);
        }
        screen.end_batch();
    }

    pub fn byte(&mut self, b: u8, s: &mut Screen) {
        if self.starts.len() != s.height() {
            self.starts = vec![true; s.height()];
        }
        // ESC makes the next byte display, except EOL, which always acts.
        if std::mem::take(&mut self.escape) && b != EOL {
            self.put(b, s);
            return;
        }
        let (row, col) = viewport_cursor(s);
        let (h, w) = (s.height(), s.cols());
        match b {
            0x1B => self.escape = true,
            // Cursor keys wrap round the screen; they never scroll.
            0x1C => s.goto((row + h - 1) % h, col),
            0x1D => s.goto((row + 1) % h, col),
            0x1E => s.goto(row, (col + w - 1) % w),
            0x1F => s.goto(row, (col + 1) % w),
            0x7D => {
                s.clear();
                self.starts.fill(true);
            }
            0x7E => self.backspace(s, row, col),
            0x7F => self.tab(s, row, col),
            EOL => self.next_row(s, row),
            0x9C => self.delete_line(s, row),
            0x9D => {
                s.insert_line();
                self.starts.insert(row, true);
                self.starts.pop();
            }
            0x9E | 0x9F => {
                let pos = self.position(row, col);
                if pos < TAB_POSITIONS {
                    self.tabs[pos] = b == 0x9F;
                }
            }
            0xFD => self.bell = true,
            0xFE => self.delete_char(s, row, col),
            0xFF => self.insert_char(s, row, col),
            _ => self.put(b, s),
        }
    }

    fn put(&mut self, b: u8, s: &mut Screen) {
        let mut attrs = Attrs::NONE;
        attrs.set(Attrs::REVERSE, b & 0x80 != 0);
        let cell = Cell {
            code: WRITTEN | u32::from(b & 0x7F),
            fg: self.fg,
            bg: DEFAULT_BG,
            attrs,
        };
        let (row, col) = viewport_cursor(s);
        *s.cell_mut(s.top() + row, col) = cell;
        if col + 1 < s.cols() {
            s.goto(row, col + 1);
        } else {
            self.wrap(s, row);
        }
    }

    // ------------------------------------------------------ logical lines

    fn line_start(&self, mut r: usize) -> usize {
        while r > 0 && !self.starts[r] {
            r -= 1;
        }
        r
    }

    fn line_end(&self, mut r: usize) -> usize {
        while r + 1 < self.starts.len() && !self.starts[r + 1] {
            r += 1;
        }
        r
    }

    /// Position of a cell within its logical line.
    fn position(&self, row: usize, col: usize) -> usize {
        (row - self.line_start(row)) * 40 + col
    }

    /// Scroll up by the whole top logical line. Returns how many rows moved.
    fn scroll(&mut self, s: &mut Screen) -> usize {
        let n = self.line_end(0) + 1;
        let h = s.height();
        s.goto(h - 1, 0);
        for _ in 0..n {
            s.line_feed();
        }
        self.starts.drain(..n);
        self.starts.resize(h, true);
        n
    }

    /// Move to column 0 of the next physical row (EOL), scrolling at the
    /// bottom. Logical lines are unchanged.
    fn next_row(&mut self, s: &mut Screen, mut row: usize) {
        if row + 1 >= s.height() {
            row -= self.scroll(s);
        }
        s.goto(row + 1, 0);
    }

    /// The cursor ran off the right edge of `row`. A logical line under
    /// three rows grows by inserting a blank row below it (even if that row
    /// was blank, so the bottom row is lost); a full one ends, and the next
    /// row starts a new line.
    fn wrap(&mut self, s: &mut Screen, mut row: usize) {
        let h = s.height();
        if row + 1 < h && !self.starts[row + 1] {
            s.goto(row + 1, 0);
            return;
        }
        if row + 1 - self.line_start(row) >= MAX_LINE_ROWS {
            self.next_row(s, row);
            return;
        }
        if row + 1 >= h {
            row -= self.scroll(s);
        }
        s.goto(row + 1, 0);
        s.insert_line();
        self.starts.insert(row + 1, false);
        self.starts.pop();
        s.goto(row + 1, 0);
    }

    fn delete_line(&mut self, s: &mut Screen, row: usize) {
        let (start, end) = (self.line_start(row), self.line_end(row));
        s.goto(start, 0);
        for _ in start..=end {
            s.delete_line();
        }
        self.starts.drain(start..=end);
        self.starts.resize(s.height(), true);
        s.goto(start, 0);
    }

    /// Step left (into the previous row of the same logical line) and blank
    /// the cell; stops at the start of the logical line.
    fn backspace(&mut self, s: &mut Screen, row: usize, col: usize) {
        let (r, c) = if col > 0 {
            (row, col - 1)
        } else if !self.starts[row] {
            (row - 1, s.cols() - 1)
        } else {
            return;
        };
        s.goto(r, c);
        *s.cell_mut(s.top() + r, c) = Cell::EMPTY;
    }

    fn tab(&mut self, s: &mut Screen, row: usize, col: usize) {
        let start = self.line_start(row);
        let end = self.line_end(row);
        let limit = ((end - start + 1) * 40).min(TAB_POSITIONS);
        let pos = self.position(row, col);
        match (pos + 1..limit).find(|&p| self.tabs[p]) {
            Some(p) => s.goto(start + p / 40, p % 40),
            None => self.next_row(s, end),
        }
    }

    /// Cells of the logical line from (`row`, `col`) to its end, in order.
    fn line_cells(&self, s: &Screen, row: usize, col: usize) -> Vec<(usize, usize)> {
        let end = self.line_end(row);
        let w = s.cols();
        (row..=end)
            .flat_map(|r| (if r == row { col } else { 0 }..w).map(move |c| (r, c)))
            .collect()
    }

    fn delete_char(&mut self, s: &mut Screen, row: usize, col: usize) {
        let cells = self.line_cells(s, row, col);
        for i in 0..cells.len() {
            let next = cells
                .get(i + 1)
                .map_or(Cell::EMPTY, |&(r, c)| read(s, r, c));
            let (r, c) = cells[i];
            *s.cell_mut(s.top() + r, c) = next;
        }
        s.goto(row, col);
    }

    fn insert_char(&mut self, s: &mut Screen, row: usize, col: usize) {
        let cells = self.line_cells(s, row, col);
        let last = cells.last().map(|&(r, c)| read(s, r, c));
        for i in (1..cells.len()).rev() {
            let prev = read(s, cells[i - 1].0, cells[i - 1].1);
            *s.cell_mut(s.top() + cells[i].0, cells[i].1) = prev;
        }
        *s.cell_mut(s.top() + row, col) = Cell::EMPTY;
        // A character pushed off the end of a short line extends it.
        if let Some(spilled) = last.filter(|c| !c.is_empty()) {
            let end = self.line_end(row);
            if end + 1 - self.line_start(row) < MAX_LINE_ROWS {
                self.wrap(s, end);
                let (r, _) = viewport_cursor(s);
                *s.cell_mut(s.top() + r, 0) = spilled;
            }
        }
        s.goto(row, col);
    }
}

fn read(s: &Screen, row: usize, col: usize) -> Cell {
    s.row(s.top() + row)
        .and_then(|r| r.cells.get(col))
        .copied()
        .unwrap_or(Cell::EMPTY)
}

/// The ATASCII byte a cell shows (with the inverse bit).
pub fn cell_byte(cell: &Cell) -> u8 {
    let b = (cell.code & 0x7F) as u8;
    if cell.attrs.contains(Attrs::REVERSE) {
        b | 0x80
    } else {
        b
    }
}

fn viewport_cursor(s: &Screen) -> (usize, usize) {
    let (r, c) = s.cursor();
    (r - s.top(), c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(bytes: &[u8]) -> Screen {
        let mut i = Interpreter::new(0x0E);
        let mut s = Screen::new(40, 24, false);
        i.feed(bytes, &mut s);
        s
    }

    /// A row's bytes, ignoring blank cells at the end.
    fn text(s: &Screen, r: usize) -> Vec<u8> {
        let cells = s.rows().get(r).map_or(&[][..], |row| &row.cells[..]);
        let len = cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |i| i + 1);
        cells[..len].iter().map(cell_byte).collect()
    }

    #[test]
    fn printable_and_inverse() {
        let s = run(b"HI\xc1\x00");
        assert_eq!(text(&s, 0), b"HI\xc1\x00");
        assert!(s.rows()[0].cells[2].attrs.contains(Attrs::REVERSE));
        assert!(!s.rows()[0].cells[3].is_empty(), "heart is a real glyph");
    }

    #[test]
    fn eol_starts_a_new_line() {
        let s = run(b"AB\x9bC");
        assert_eq!(text(&s, 1), b"C");
        assert_eq!(s.cursor(), (1, 1));
    }

    #[test]
    fn cursor_keys_wrap_instead_of_scrolling() {
        let s = run(b"\x1c");
        assert_eq!(
            s.cursor(),
            (23, 0),
            "up from the top row goes to the bottom"
        );
        let s = run(b"\x1e");
        assert_eq!(s.cursor(), (0, 39), "left from column 0 stays on the row");
        let s = run(b"\x1c\x1d\x1f");
        assert_eq!(s.cursor(), (0, 1));
    }

    #[test]
    fn escape_prints_control_codes_but_not_eol() {
        let s = run(b"\x1b\x1c\x1b\x7d\x1b\x9bX");
        assert_eq!(text(&s, 0), b"\x1c\x7d");
        assert_eq!(text(&s, 1), b"X", "ESC + EOL still ends the line");
    }

    #[test]
    fn wrapping_grows_a_logical_line_by_inserting_a_row() {
        // TWO is on the row below ONE; typing past column 39 of ONE's row
        // inserts a row instead of overwriting TWO.
        let mut src = b"ONE\x9bTWO\x1c".to_vec();
        src.extend_from_slice(&[0x1F; 36]);
        src.extend_from_slice(b"XYZW");
        let s = run(&src);
        assert_eq!(text(&s, 1), b"YZW");
        assert_eq!(text(&s, 2), b"TWO");
    }

    #[test]
    fn delete_line_removes_the_whole_logical_line() {
        let mut src = vec![b'A'; 50];
        src.extend_from_slice(b"\x9bNEXT\x1c\x9c");
        let s = run(&src);
        assert_eq!(text(&s, 0), b"NEXT");
        assert_eq!(s.cursor(), (0, 0));
    }

    #[test]
    fn backspace_crosses_into_the_previous_row_of_the_line() {
        let mut src = vec![b'F'; 45];
        src.extend_from_slice(&[0x1E; 5]);
        src.extend_from_slice(&[0x7E; 3]);
        let s = run(&src);
        assert_eq!(text(&s, 0), vec![b'F'; 37]);
        assert_eq!(s.cursor(), (0, 37));
    }

    #[test]
    fn scrolling_removes_the_whole_top_logical_line() {
        let mut src = vec![b'I'; 90];
        src.push(EOL);
        for i in 0..21 {
            src.extend_from_slice(format!("R{i:02}").as_bytes());
            src.push(EOL);
        }
        let mut i = Interpreter::new(0x0E);
        let mut s = Screen::new(40, 24, true);
        i.feed(&src, &mut s);
        assert_eq!(text(&s, 0), b"R00");
        assert_eq!(s.cursor(), (21, 0));
    }

    #[test]
    fn tab_stops_belong_to_logical_positions() {
        // A stop set at column 3 of a line doesn't apply to its second row.
        let mut src = b"\x1f\x1f\x1f\x9f\x9b".to_vec();
        src.extend_from_slice(&[b'T'; 40]);
        src.push(0x7F);
        let s = run(&src);
        assert_eq!(s.cursor(), (2, 7));
    }

    #[test]
    fn backspace_blanks_without_shifting() {
        let s = run(b"ABC\x1e\x1e\x7e");
        assert!(s.rows()[0].cells[0].is_empty());
        assert_eq!(cell_byte(&s.rows()[0].cells[1]), b'B');
        assert_eq!(s.cursor(), (0, 0));
        let s = run(b"\x7e");
        assert_eq!(s.cursor(), (0, 0), "no wrap to the previous row");
    }

    #[test]
    fn tabs_default_every_eight_and_can_be_changed() {
        let s = run(b"\x7f");
        assert_eq!(s.cursor(), (0, 7));
        let s = run(b"\x7f\x7f\x7f\x7f\x7f\x7f");
        assert_eq!(s.cursor(), (1, 0), "no stop left: next line");
        let s = run(b"\x1f\x1f\x9f\x1e\x1e\x7f\x7f");
        assert_eq!(s.cursor(), (0, 7), "stop set at 2, then 7");
        let s = run(b"\x7f\x9e\x1e\x1e\x1e\x1e\x1e\x1e\x1e\x7f");
        assert_eq!(s.cursor(), (0, 15), "stop at 7 cleared");
    }

    #[test]
    fn line_and_char_editing() {
        let s = run(b"ONE\x9bTWO\x9bTHREE\x1c\x9c");
        assert_eq!(text(&s, 1), b"THREE");
        let s = run(b"ABC\x1e\x1e\xfe");
        assert_eq!(text(&s, 0), b"AC");
        let s = run(b"ABC\x1e\x1e\xffX");
        assert_eq!(text(&s, 0), b"AXBC");
        let s = run(b"ONE\x9bTWO\x1c\x9d");
        assert_eq!(
            (text(&s, 0), text(&s, 1), text(&s, 2)),
            (b"".to_vec(), b"ONE".to_vec(), b"TWO".to_vec())
        );
    }

    #[test]
    fn clear_screen() {
        let s = run(b"OLD\x7dNEW");
        assert!(s.rows()[1].separator);
        assert_eq!(text(&s, 2), b"NEW");
    }
}
