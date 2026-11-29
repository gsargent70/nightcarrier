//! The Viewdata page: received bytes into a 40×24 page of codes, and the
//! teletext (Level 1) rules that turn a page row into coloured cells.
//! See `docs/viewdata-spec.md`.

use nightcarrier_core::{Attrs, Cell, Screen};

pub const COLS: usize = 40;
pub const ROWS: usize = 24;

// Cell code layout (machine-specific, see `Cell::code`).
/// Always set, so even a space counts as written.
pub const WRITTEN: u32 = 1 << 12;
/// Bits 0–6: the character, 0x20–0x7F.
pub const CHAR_MASK: u32 = 0x7F;
/// The character is a mosaic (block graphic).
pub const MOSAIC: u32 = 1 << 7;
/// Separated mosaic.
pub const SEPARATED: u32 = 1 << 8;
/// Bits 9–10: which part of the glyph is drawn.
pub const PART_SHIFT: u32 = 9;
pub const PART_NORMAL: u32 = 0;
pub const PART_TOP: u32 = 1;
pub const PART_BOTTOM: u32 = 2;
/// Bits 16–22: the page code as received (attributes are 0x00–0x1F).
pub const RAW_SHIFT: u32 = 16;

pub fn part(code: u32) -> u32 {
    (code >> PART_SHIFT) & 3
}

pub fn raw(code: u32) -> u8 {
    ((code >> RAW_SHIFT) & 0x7F) as u8
}

/// The page and the byte-stream state that writes to it.
#[derive(Clone, Debug)]
pub struct Page {
    codes: [[u8; COLS]; ROWS],
    row: usize,
    col: usize,
    esc: bool,
    cursor_on: bool,
    /// Show concealed text (the terminal's Reveal key).
    pub reveal: bool,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            codes: [[b' '; COLS]; ROWS],
            row: 0,
            col: 0,
            esc: false,
            cursor_on: false,
            reveal: false,
        }
    }
}

impl Page {
    pub fn cursor(&self) -> (usize, usize) {
        (self.row, self.col)
    }

    pub fn cursor_on(&self) -> bool {
        self.cursor_on
    }

    pub fn code(&self, row: usize, col: usize) -> u8 {
        self.codes[row][col]
    }

    /// Interpret received bytes, then redraw the page into `screen`.
    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            if b == 0x0C && !self.esc {
                // Clear screen: the old page goes to the scrollback (or is
                // wiped on a fixed screen).
                self.draw(screen);
                screen.clear();
            }
            self.byte(b);
        }
        self.draw(screen);
        // Keeps the history within its limit (and fixed screens tidy).
        screen.end_batch();
    }

    fn byte(&mut self, b: u8) {
        if std::mem::take(&mut self.esc) {
            // ESC + 0x40–0x5F: the display attribute 0x00–0x1F.
            if (0x40..=0x5F).contains(&b) {
                self.write(b - 0x40);
            }
            return;
        }
        match b {
            0x08 => self.left(),
            0x09 => self.right(),
            0x0A => self.row = (self.row + 1) % ROWS,
            0x0B => self.row = (self.row + ROWS - 1) % ROWS,
            0x0C => {
                self.codes = [[b' '; COLS]; ROWS];
                self.row = 0;
                self.col = 0;
            }
            0x0D => self.col = 0,
            0x11 => self.cursor_on = true,
            0x14 => self.cursor_on = false,
            0x1B => self.esc = true,
            0x1E => {
                self.row = 0;
                self.col = 0;
            }
            0x20..=0x7F => self.write(b),
            // 8-bit attributes, as some services send them.
            0x80..=0x9F => self.write(b & 0x1F),
            // Parity bit set: the 7-bit character.
            0xA0..=0xFF => self.write(b & 0x7F),
            _ => {}
        }
    }

    fn write(&mut self, code: u8) {
        self.codes[self.row][self.col] = code;
        self.right();
    }

    fn right(&mut self) {
        self.col += 1;
        if self.col == COLS {
            self.col = 0;
            self.row = (self.row + 1) % ROWS;
        }
    }

    fn left(&mut self) {
        if self.col == 0 {
            self.col = COLS - 1;
            self.row = (self.row + ROWS - 1) % ROWS;
        } else {
            self.col -= 1;
        }
    }

    /// Lay the page out as cells (attributes, mosaics, double height).
    pub fn cells(&self) -> Vec<[Cell; COLS]> {
        let mut out: Vec<[Cell; COLS]> = Vec::with_capacity(ROWS);
        let mut r = 0;
        while r < ROWS {
            let (cells, double) = self.row_cells(r, r + 1 < ROWS);
            out.push(cells);
            if double {
                // The row below shows the bottom halves; its own codes are
                // not displayed.
                let mut below = cells;
                for (c, cell) in below.iter_mut().enumerate() {
                    if part(cell.code) == PART_TOP {
                        cell.code = (cell.code & !(3 << PART_SHIFT)) | (PART_BOTTOM << PART_SHIFT);
                    } else {
                        cell.code = WRITTEN | u32::from(b' ');
                    }
                    cell.code = (cell.code & !(0x7F << RAW_SHIFT))
                        | (u32::from(self.codes[r + 1][c]) << RAW_SHIFT);
                }
                out.push(below);
                r += 2;
            } else {
                r += 1;
            }
        }
        out
    }

    /// One row's cells, and whether it has double-height text (allowed
    /// only when there is a row below).
    fn row_cells(&self, r: usize, may_double: bool) -> ([Cell; COLS], bool) {
        let mut st = RowState::default();
        let mut any_double = false;
        let mut cells = [Cell::EMPTY; COLS];
        for (c, cell) in cells.iter_mut().enumerate() {
            let code = self.codes[r][c];
            let mut glyph = u32::from(b' ');
            if code < 0x20 {
                st.set_at(code);
                if st.hold && st.graphics {
                    glyph = st.held;
                }
            } else if st.graphics && code & 0x20 != 0 {
                glyph = u32::from(code) | MOSAIC | if st.separated { SEPARATED } else { 0 };
                st.held = glyph;
            } else {
                glyph = u32::from(code);
            }
            let double = st.double && may_double;
            any_double |= double;
            if st.conceal && !self.reveal {
                glyph = u32::from(b' ');
            }
            let part = if double { PART_TOP } else { PART_NORMAL };
            let mut attrs = Attrs::NONE;
            attrs.set(Attrs::BLINK, st.flash);
            *cell = Cell {
                code: WRITTEN | glyph | (part << PART_SHIFT) | (u32::from(code) << RAW_SHIFT),
                fg: st.fg,
                bg: st.bg,
                attrs,
            };
            if code < 0x20 {
                st.set_after(code);
            }
        }
        (cells, any_double)
    }

    fn draw(&self, screen: &mut Screen) {
        let top = screen.top();
        for (r, row) in self.cells().iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                *screen.cell_mut(top + r, c) = *cell;
            }
        }
        screen.goto(self.row, self.col);
    }
}

/// Attribute state while laying out a row; every row starts afresh.
#[derive(Clone, Copy, Debug)]
struct RowState {
    fg: u8,
    bg: u8,
    graphics: bool,
    separated: bool,
    hold: bool,
    /// The held mosaic (a cell code), shown by attributes under hold.
    held: u32,
    flash: bool,
    conceal: bool,
    double: bool,
}

impl Default for RowState {
    fn default() -> Self {
        RowState {
            fg: 7,
            bg: 0,
            graphics: false,
            separated: false,
            hold: false,
            held: u32::from(b' '),
            flash: false,
            conceal: false,
            double: false,
        }
    }
}

impl RowState {
    /// "Set-at" attributes act on their own cell.
    fn set_at(&mut self, a: u8) {
        match a {
            0x09 => self.flash = false,
            0x0C => {
                if self.double {
                    self.held = u32::from(b' ');
                }
                self.double = false;
            }
            0x18 => self.conceal = true,
            0x19 => self.separated = false,
            0x1A => self.separated = true,
            0x1C => self.bg = 0,
            0x1D => self.bg = self.fg,
            0x1E => self.hold = true,
            _ => {}
        }
    }

    /// "Set-after" attributes act from the next cell.
    fn set_after(&mut self, a: u8) {
        match a {
            0x01..=0x07 => {
                self.fg = a;
                self.conceal = false;
                if self.graphics {
                    self.held = u32::from(b' ');
                }
                self.graphics = false;
            }
            0x08 => self.flash = true,
            0x0D => {
                if !self.double {
                    self.held = u32::from(b' ');
                }
                self.double = true;
            }
            0x11..=0x17 => {
                self.fg = a - 0x10;
                self.conceal = false;
                if !self.graphics {
                    self.held = u32::from(b' ');
                }
                self.graphics = true;
            }
            0x1F => self.hold = false,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(bytes: &[u8]) -> (Page, Screen) {
        let mut p = Page::default();
        let mut s = Screen::new(COLS, ROWS, true);
        p.feed(bytes, &mut s);
        (p, s)
    }

    fn cell(s: &Screen, r: usize, c: usize) -> Cell {
        s.rows()[r].cells[c]
    }

    fn ch(s: &Screen, r: usize, c: usize) -> u8 {
        (cell(s, r, c).code & CHAR_MASK) as u8
    }

    #[test]
    fn many_pages_keep_the_history_limited() {
        // Found by fuzzing: each clear-screen moves a page into the history,
        // which used to grow without limit.
        let mut page = Page::default();
        let mut s = Screen::new(COLS, ROWS, false);
        let pages = (Screen::MAX_HISTORY + Screen::DROP_STEP) / (ROWS + 1) + 10;
        for _ in 0..pages {
            page.feed(b"\x0cPAGE", &mut s);
        }
        assert!(s.rows().len() <= Screen::MAX_HISTORY + Screen::DROP_STEP + ROWS);
        assert!(s.dropped() > 0);
        assert_eq!(s.rows()[s.top()].cells[0].code & 0x7F, u32::from(b'P'));
    }

    #[test]
    fn cursor_moves_and_wraps_without_scrolling() {
        let (p, _) = page(b"\x08");
        assert_eq!(p.cursor(), (23, 39), "left from home wraps to the end");
        let (p, _) = page(b"\x0b\x0a\x0a");
        assert_eq!(p.cursor(), (1, 0), "up from the top wraps to the bottom");
        let mut bytes = vec![0x1E, 0x0B];
        bytes.extend([b'x'; 41]);
        let (p, s) = page(&bytes);
        assert_eq!(p.cursor(), (0, 1), "row 23 wraps to row 0");
        assert_eq!(ch(&s, 0, 0), b'x');
        let (p, _) = page(b"AB\r\x09\x09\x09");
        assert_eq!(p.cursor(), (0, 3));
    }

    #[test]
    fn escape_and_8_bit_attributes() {
        let (p, s) = page(b"\x1bAred\x83Y\xc1");
        assert_eq!(p.code(0, 0), 0x01);
        assert_eq!(p.code(0, 4), 0x03);
        assert_eq!(p.code(0, 6), b'A', "parity bit stripped");
        assert_eq!(ch(&s, 0, 0), b' ', "attributes show as spaces");
        assert_eq!(
            cell(&s, 0, 0).fg,
            7,
            "set-after: the code's own cell keeps white"
        );
        assert_eq!(cell(&s, 0, 1).fg, 1);
        assert_eq!(cell(&s, 0, 5).fg, 3);
    }

    #[test]
    fn colours_reset_each_row() {
        let (_, s) = page(b"\x1bBgreen\r\nX");
        assert_eq!(cell(&s, 0, 1).fg, 2);
        assert_eq!(cell(&s, 1, 0).fg, 7);
    }

    #[test]
    fn background_and_set_at() {
        // Red, new background (red), then yellow text, then black background.
        let (_, s) = page(b"\x1bA\x1b]\x1bCab\x1b\\c");
        assert_eq!(cell(&s, 0, 1).bg, 1, "new background is set-at");
        assert_eq!((cell(&s, 0, 3).fg, cell(&s, 0, 3).bg), (3, 1));
        assert_eq!(cell(&s, 0, 5).bg, 0, "black background is set-at");
        assert_eq!(cell(&s, 0, 0).bg, 0);
    }

    #[test]
    fn mosaics_and_blast_through() {
        // Graphics white, contiguous 0x7F, blast-through A, separated 0x21.
        let (_, s) = page(b"\x1bW\x7fA\x1bZ!");
        let c = cell(&s, 0, 1).code;
        assert!(c & MOSAIC != 0 && c & SEPARATED == 0);
        assert_eq!(ch(&s, 0, 1), 0x7F);
        assert_eq!(cell(&s, 0, 2).code & MOSAIC, 0, "capitals blast through");
        assert!(cell(&s, 0, 4).code & SEPARATED != 0);
    }

    #[test]
    fn hold_graphics_repeats_the_last_mosaic() {
        // Graphics red, mosaic 0x2C, hold, then a colour change shows 0x2C.
        let (_, s) = page(b"\x1bQ,\x1b^\x1bR");
        assert_eq!(ch(&s, 0, 2), 0x2C, "hold is set-at");
        assert_eq!(ch(&s, 0, 3), 0x2C);
        assert!(cell(&s, 0, 3).code & MOSAIC != 0);
        // Without hold the attribute is a space.
        let (_, s) = page(b"\x1bQ,\x1bR");
        assert_eq!(ch(&s, 0, 2), b' ');
        // Release is set-after: its own cell still holds.
        let (_, s) = page(b"\x1bQ,\x1b^\x1b_\x1bR");
        assert_eq!(ch(&s, 0, 3), 0x2C);
        assert_eq!(ch(&s, 0, 4), b' ');
    }

    #[test]
    fn flash_and_conceal() {
        let (mut p, mut s) = page(b"\x1bHon\x1bIoff\x1bXhid\x1bGseen");
        assert!(cell(&s, 0, 1).attrs.contains(Attrs::BLINK));
        assert!(
            !cell(&s, 0, 4).attrs.contains(Attrs::BLINK),
            "steady is set-at"
        );
        assert_eq!(ch(&s, 0, 8), b' ', "concealed");
        assert_eq!(ch(&s, 0, 12), b's', "a colour code ends conceal");
        p.reveal = true;
        p.feed(b"", &mut s);
        assert_eq!(ch(&s, 0, 8), b'h');
    }

    #[test]
    fn double_height_takes_the_row_below() {
        let (_, s) = page(b"\x1bMBig\r\nhidden");
        assert_eq!(part(cell(&s, 0, 1).code), PART_TOP);
        assert_eq!(part(cell(&s, 1, 1).code), PART_BOTTOM);
        assert_eq!(ch(&s, 1, 1), b'B');
        assert_eq!(ch(&s, 1, 0), b' ', "normal-height cells are blank below");
        assert_eq!(raw(cell(&s, 1, 1).code), b'i', "the hidden codes are kept");
        // Not on the last row.
        let (_, s) = page(b"\x1e\x0b\x1bMX");
        assert_eq!(part(cell(&s, 23, 1).code), PART_NORMAL);
    }

    #[test]
    fn clear_screen() {
        let (p, s) = page(b"junk\x0cA");
        assert_eq!(p.cursor(), (0, 1));
        assert_eq!(ch(&s, 0, 0), b'A');
        assert_eq!(ch(&s, 0, 1), b' ');
        // Scrollback mode keeps the old page as history.
        let mut p = Page::default();
        let mut s = Screen::new(COLS, ROWS, false);
        p.feed(b"one\x0ctwo", &mut s);
        assert!(s.top() > 0);
        assert_eq!(s.rows()[0].cells[0].code & CHAR_MASK, u32::from(b'o'));
    }
}
