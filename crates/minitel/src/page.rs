//! The Minitel's page: 25 rows of 40, and the byte stream that writes it
//! (`docs/minitel-spec.md`).
//!
//! Colour, flashing, size and inversion belong to each character. The
//! background, underlining and concealing belong to a *zone*: they start
//! at a delimiter (the first space after the code that asked for them)
//! and run to the next one, or to the end of the row. The page keeps
//! what was written and works the zones out each time it's drawn, as the
//! terminal's display chip does.

use nightcarrier_core::{Attrs, Cell, Screen};

use crate::font::slot_of;
use crate::protocol::{Link, Protocol};

pub const COLS: usize = 40;
/// Row 0 is the service row; pages use rows 1 to 24.
pub const ROWS: usize = 25;
const LAST: usize = ROWS - 1;

// Cell code layout (machine-specific, see `Cell::code`).
/// Bits 0–7: the character's slot in the font, or the mosaic (0–63).
pub const SLOT_MASK: u32 = 0xFF;
pub const MOSAIC: u32 = 1 << 8;
/// Separated mosaic.
pub const SEPARATED: u32 = 1 << 9;
/// Bits 10–13: which piece of an enlarged character this is.
const PART_SHIFT: u32 = 10;
/// A space that starts a zone.
pub const DELIMITER: u32 = 1 << 14;
/// Ink and paper are swapped (already done in the cell's colours).
pub const INVERSE: u32 = 1 << 15;
/// In an underlined zone.
pub const ZONE_LINE: u32 = 1 << 16;
/// In a concealed zone.
pub const CONCEALED: u32 = 1 << 17;
/// Concealed, and not shown now.
pub const HIDDEN: u32 = 1 << 18;
/// A character the zone's underline applies to.
pub const UNDERLINES: u32 = 1 << 19;
/// Always set, so even a space counts as written.
pub const WRITTEN: u32 = 1 << 20;

pub fn part(code: u32) -> usize {
    ((code >> PART_SHIFT) & 15) as usize
}

/// Attributes of a zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Zone {
    pub bg: u8,
    pub line: bool,
    pub conceal: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A character, by font slot.
    Char(u8),
    /// A space that starts a zone.
    Delimiter(Zone),
    /// A mosaic has its own background, which the text after it takes.
    Mosaic { bits: u8, separated: bool, bg: u8 },
}

/// One place on the page, as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    kind: Kind,
    part: u8,
    fg: u8,
    flash: bool,
    inverse: bool,
}

/// What clearing leaves: a black mosaic space.
const BLANK: Place = Place {
    kind: Kind::Mosaic {
        bits: 0,
        separated: false,
        bg: 0,
    },
    part: 0,
    fg: 7,
    flash: false,
    inverse: false,
};

/// The attributes the next character gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pen {
    fg: u8,
    flash: bool,
    inverse: bool,
    tall: bool,
    wide: bool,
    /// Writing mosaics (G1, after SO).
    mosaic: bool,
    separated: bool,
    /// The zone attributes asked for; they wait for a delimiter.
    zone: Zone,
    /// A background was asked for since the last delimiter or mosaic.
    bg_waits: bool,
    /// Underlining or concealing was, since the last delimiter.
    zone_waits: bool,
}

impl Default for Pen {
    fn default() -> Self {
        Pen {
            fg: 7,
            flash: false,
            inverse: false,
            tall: false,
            wide: false,
            mosaic: false,
            separated: false,
            zone: Zone::default(),
            bg_waits: false,
            zone_waits: false,
        }
    }
}

/// The last thing shown, for REP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Char(u8),
    Mosaic(u8),
}

/// Where the byte stream is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Ground,
    /// After ESC, with the bytes so far (at most three).
    Escape(Vec<u8>),
    /// After CSI, with its parameters.
    Csi(Vec<u8>),
    /// After US, with the row.
    Us(Option<u8>),
    /// After SS2, with the accent if one came.
    G2(Option<u8>),
    Rep,
    /// SEP or SS3: one byte to ignore.
    Skip,
    /// Ignoring everything until ESC % @ or ESC / ?.
    Transparent(Vec<u8>),
}

/// The page and the byte-stream state that writes to it.
#[derive(Clone, Debug)]
pub struct Page {
    places: [[Place; COLS]; ROWS],
    row: usize,
    col: usize,
    pen: Pen,
    state: State,
    shown: Option<Shown>,
    cursor_on: bool,
    insert: bool,
    /// Concealed zones are hidden (as after switching on).
    mask: bool,
    /// Where the cursor was before it went to row 0, and its pen.
    before_row0: Option<(usize, usize, Pen)>,
    pub protocol: Protocol,
    pub bell: bool,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            places: [[BLANK; COLS]; ROWS],
            row: 1,
            col: 0,
            pen: Pen::default(),
            state: State::Ground,
            shown: None,
            cursor_on: false,
            insert: false,
            mask: true,
            before_row0: None,
            protocol: Protocol::default(),
            bell: false,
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

    /// Interpret received bytes, then redraw the page into `screen`.
    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            // The line is 7 bits and parity, which some services leave on.
            let b = b & 0x7F;
            let clears = b == 0x0C && !matches!(self.state, State::Transparent(_));
            if clears && self.has_text() {
                // The old page goes to the scrollback (or is wiped on a
                // fixed screen). Services often clear twice; an empty
                // page isn't worth keeping.
                self.draw(screen);
                screen.clear();
            }
            self.byte(b);
        }
        self.draw(screen);
        screen.end_batch();
    }

    /// Whether anything but row 0 has been written since the last clear.
    fn has_text(&self) -> bool {
        self.places[1..].iter().flatten().any(|p| *p != BLANK)
    }

    fn byte(&mut self, b: u8) {
        if let State::Transparent(tail) = &mut self.state {
            tail.push(b);
            if tail.ends_with(b"\x1b%@") || tail.ends_with(b"\x1b/?") {
                self.state = State::Ground;
            } else if tail.len() > 2 {
                tail.remove(0);
            }
            return;
        }
        if self.protocol.skip(b) {
            return;
        }
        if b == 0 {
            return; // padding, even inside a sequence
        }
        // How many bytes to let past can be any number, so any code.
        if self.state == State::Escape(b":f".to_vec()) {
            self.state = State::Ground;
            self.protocol.command(&[b'f', b]);
            return;
        }
        if b < 0x20 {
            // A control code ends any unfinished sequence, and works.
            self.state = State::Ground;
            self.control(b);
            return;
        }
        match std::mem::replace(&mut self.state, State::Ground) {
            State::Ground => self.printable(b),
            State::Escape(seq) => self.escape(seq, b),
            State::Csi(params) => self.csi(params, b),
            State::Us(None) => self.state = State::Us(Some(b)),
            State::Us(Some(row)) => self.address(row, b),
            State::G2(accent) => self.g2(accent, b),
            State::Rep => {
                if b >= 0x40
                    && let Some(shown) = self.shown
                {
                    for _ in 0..b & 0x3F {
                        self.show(shown);
                    }
                }
            }
            State::Skip => {}
            State::Transparent(_) => unreachable!("handled above"),
        }
    }

    fn control(&mut self, b: u8) {
        match b {
            0x07 => self.bell = true,
            0x08 => self.left(),
            0x09 => self.right(),
            0x0A => self.line_feed(),
            0x0B => match self.row {
                0 => {}
                1 if self.protocol.roll => self.scroll_down(1),
                1 => self.row = LAST,
                _ => self.row -= 1,
            },
            0x0C => {
                self.places[1..].fill([BLANK; COLS]);
                self.home();
            }
            0x0D => self.col = 0,
            0x0E => {
                // Size, inversion and underlining don't outlive the
                // switch to mosaics.
                self.pen.mosaic = true;
                self.pen.tall = false;
                self.pen.wide = false;
                self.pen.inverse = false;
                self.pen.zone.line = false;
            }
            0x0F => {
                self.pen.mosaic = false;
                self.pen.separated = false;
            }
            0x11 => self.cursor_on = true,
            0x12 => self.state = State::Rep,
            0x13 | 0x1D => self.state = State::Skip,
            0x14 => self.cursor_on = false,
            // $16 is an older code for the same thing, still sent.
            0x16 | 0x19 if !self.pen.mosaic => self.state = State::G2(None),
            0x18 => self.fill_row(),
            0x1A => self.show_slot(0x5F),
            0x1B => self.state = State::Escape(Vec::new()),
            0x1E => self.home(),
            0x1F => self.state = State::Us(None),
            _ => {}
        }
    }

    fn printable(&mut self, b: u8) {
        let shown = if !self.pen.mosaic {
            Shown::Char(b - 0x20)
        } else {
            // Columns 4 and 5 repeat 6 and 7; services send either.
            Shown::Mosaic(b & 0x1F | (b & 0x40) >> 1)
        };
        self.shown = Some(shown);
        self.show(shown);
    }

    fn show_slot(&mut self, slot: u8) {
        self.shown = Some(Shown::Char(slot));
        self.show(Shown::Char(slot));
    }

    /// Write a character at the cursor with the pen, and move on.
    fn show(&mut self, what: Shown) {
        let pen = &mut self.pen;
        let kind = match what {
            Shown::Char(0) if pen.bg_waits || pen.zone_waits => {
                pen.bg_waits = false;
                pen.zone_waits = false;
                Kind::Delimiter(pen.zone)
            }
            Shown::Mosaic(0) if pen.zone_waits => {
                pen.bg_waits = false;
                pen.zone_waits = false;
                Kind::Delimiter(pen.zone)
            }
            Shown::Char(slot) => Kind::Char(slot),
            Shown::Mosaic(bits) => {
                pen.bg_waits = false;
                Kind::Mosaic {
                    bits,
                    separated: pen.separated,
                    bg: pen.zone.bg,
                }
            }
        };
        let pen = self.pen;
        let sized = matches!(what, Shown::Char(_));
        // No room: the bottom row of a tall character is never row 0 or
        // 1, and a wide one doesn't start in the last column.
        let tall = sized && pen.tall && self.row > 1;
        let wide = sized && pen.wide && self.col + 1 < COLS;
        let (w, h) = (1 + usize::from(wide), 1 + usize::from(tall));
        for dy in 0..h {
            let row = self.row - dy;
            if self.insert {
                self.places[row][self.col..].rotate_right(w);
            }
            for dx in 0..w {
                let (left, bottom) = (dx == 0, dy == 0);
                let part = match (tall, wide) {
                    (false, false) => 0,
                    (true, false) => 1 + u8::from(bottom),
                    (false, true) => 3 + u8::from(!left),
                    (true, true) => 5 + u8::from(!left) + 2 * u8::from(bottom),
                };
                self.places[row][self.col + dx] = Place {
                    kind,
                    part,
                    fg: pen.fg,
                    flash: pen.flash,
                    inverse: pen.inverse,
                };
            }
        }
        self.col += w;
        if self.col >= COLS {
            self.wrap();
        }
    }

    /// Past column 40: the next row, or the one after for tall text. Row
    /// 0 keeps the cursor at its end.
    fn wrap(&mut self) {
        if self.row == 0 {
            self.col = COLS - 1;
            return;
        }
        self.col = 0;
        let step = 1 + usize::from(self.pen.tall);
        self.row += step;
        if self.row > LAST {
            if self.protocol.roll {
                let over = self.row - LAST;
                self.scroll_up(over);
                self.row = LAST;
            } else {
                self.row = step;
            }
        }
    }

    fn right(&mut self) {
        if self.col + 1 < COLS {
            self.col += 1;
        } else if self.row != 0 {
            self.col = 0;
            self.row = if self.row == LAST { 1 } else { self.row + 1 };
        }
    }

    fn left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row != 0 {
            self.col = COLS - 1;
            self.row = if self.row == 1 { LAST } else { self.row - 1 };
        }
    }

    fn line_feed(&mut self) {
        match self.row {
            0 => {
                let (row, col, pen) = self.before_row0.take().unwrap_or((1, 0, Pen::default()));
                (self.row, self.col, self.pen) = (row, col, pen);
            }
            LAST if self.protocol.roll => self.scroll_up(1),
            LAST => self.row = 1,
            _ => self.row += 1,
        }
    }

    fn scroll_up(&mut self, n: usize) {
        self.places[1..].rotate_left(n);
        self.places[ROWS - n..].fill([BLANK; COLS]);
    }

    fn scroll_down(&mut self, n: usize) {
        self.places[1..].rotate_right(n);
        self.places[1..=n].fill([BLANK; COLS]);
    }

    /// Row 1, column 1, with everything back to normal.
    fn home(&mut self) {
        self.goto(1, 0);
    }

    /// Start of a new part of the page: move, with a fresh pen.
    fn goto(&mut self, row: usize, col: usize) {
        if row == 0 {
            if self.row != 0 {
                self.before_row0 = Some((self.row, self.col, self.pen));
            }
        } else {
            self.before_row0 = None;
        }
        self.row = row;
        self.col = col;
        self.pen = Pen::default();
    }

    fn address(&mut self, row: u8, col: u8) {
        if row >= 0x40 && col >= 0x40 {
            let (row, col) = (usize::from(row & 0x3F), usize::from(col & 0x3F));
            if row < ROWS && (1..=COLS).contains(&col) {
                self.goto(row, col - 1);
            }
        } else if row.is_ascii_digit() && col.is_ascii_digit() {
            // The older form: the row alone, as two digits.
            let row = usize::from(row - b'0') * 10 + usize::from(col - b'0');
            if (1..ROWS).contains(&row) {
                self.goto(row, 0);
            }
        }
    }

    /// CAN: spaces from the cursor to the end of the row, with the pen as
    /// it is. The cursor stays, and zones asked for keep waiting.
    fn fill_row(&mut self) {
        let (row, col, pen) = (self.row, self.col, self.pen);
        let kind = if pen.mosaic {
            Kind::Mosaic {
                bits: 0,
                separated: pen.separated,
                bg: pen.zone.bg,
            }
        } else {
            Kind::Char(0)
        };
        let tall = pen.tall && row > 1;
        for dy in 0..=usize::from(tall) {
            let part = if tall { 2 - dy as u8 } else { 0 };
            self.places[row - dy][col..].fill(Place {
                kind,
                part,
                fg: pen.fg,
                flash: pen.flash,
                inverse: pen.inverse,
            });
        }
    }

    fn g2(&mut self, accent: Option<u8>, b: u8) {
        if let Some(accent) = accent {
            let ch = accented(accent, b).and_then(slot_of);
            // An accent this letter can't have is left off.
            self.show_slot(ch.unwrap_or(b - 0x20));
            return;
        }
        let ch = match b {
            0x41 | 0x42 | 0x43 | 0x48 | 0x4B => {
                self.state = State::G2(Some(b));
                return;
            }
            0x23 => '£',
            0x24 => '$',
            0x26 => '#',
            0x27 => '§',
            0x2C => '←',
            0x2D => '↑',
            0x2E => '→',
            0x2F => '↓',
            0x30 => '°',
            0x31 => '±',
            0x38 => '÷',
            0x3C => '¼',
            0x3D => '½',
            0x3E => '¾',
            0x6A => 'Œ',
            0x7A => 'œ',
            0x7B => 'ß',
            // A low bar: "I can't show this character".
            _ => '_',
        };
        self.show_slot(slot_of(ch).unwrap_or(0));
    }

    fn escape(&mut self, mut seq: Vec<u8>, b: u8) {
        seq.push(b);
        match (seq[0], seq.len()) {
            (0x25, _) => self.state = State::Transparent(b"\x1b%".to_vec()),
            // ISO 2022: any number of $2x, then the last byte. Only the
            // full-screen mask means anything here.
            (0x20..=0x2F, _) => {
                if b < 0x30 {
                    seq.truncate(3);
                    self.state = State::Escape(seq);
                } else if seq == b"# X" {
                    self.mask = true;
                } else if seq == b"# _" {
                    self.mask = false;
                }
            }
            (0x35..=0x37, 1) => self.state = State::Escape(seq),
            (0x39..=0x3B, n) if n < usize::from(seq[0] - 0x37) => {
                self.state = State::Escape(seq);
            }
            (0x39..=0x3B, _) => {
                if self.protocol.command(&seq[1..]) {
                    self.reset();
                }
            }
            (0x5B, _) => self.state = State::Csi(Vec::new()),
            (0x40..=0x5F, _) => self.attribute(b),
            (0x61, _) => {
                let at = [0x1F, 0x40 + self.row as u8, 0x41 + self.col as u8];
                self.protocol.reply.extend(at);
            }
            _ => {}
        }
    }

    /// The reset command: standard settings, but the page stays.
    fn reset(&mut self) {
        self.pen = Pen::default();
        self.cursor_on = false;
        self.insert = false;
    }

    fn attribute(&mut self, b: u8) {
        let pen = &mut self.pen;
        match b {
            0x40..=0x47 => pen.fg = b & 7,
            0x48 => pen.flash = true,
            0x49 => pen.flash = false,
            0x4C..=0x4F if !pen.mosaic => {
                let tall = b & 1 != 0;
                if tall && self.row < 2 {
                    return; // no row above for the top half
                }
                pen.tall = tall;
                pen.wide = b & 2 != 0;
            }
            0x50..=0x57 => {
                pen.zone.bg = b & 7;
                pen.bg_waits = true;
            }
            0x58 | 0x5F => {
                pen.zone.conceal = b == 0x58;
                pen.zone_waits = true;
            }
            0x59 | 0x5A if pen.mosaic => pen.separated = b == 0x5A,
            0x59 | 0x5A => {
                pen.zone.line = b == 0x5A;
                pen.zone_waits = true;
            }
            0x5C | 0x5D if !pen.mosaic => pen.inverse = b == 0x5D,
            _ => {}
        }
    }

    fn csi(&mut self, mut params: Vec<u8>, b: u8) {
        if b < 0x40 {
            // Longer than any real one: keep reading, but not keeping.
            if params.len() < 16 {
                params.push(b);
            }
            self.state = State::Csi(params);
            return;
        }
        // CSI isn't available on row 0, and unknown forms are ignored.
        if self.row == 0 || params.iter().any(|p| !matches!(p, b'0'..=b'9' | b';')) {
            return;
        }
        let mut numbers = params.split(|&p| p == b';').map(|digits| {
            digits
                .iter()
                .fold(0usize, |n, d| (n * 10 + usize::from(d - b'0')).min(999))
        });
        let n = numbers.next().unwrap_or(0);
        let second = numbers.next().unwrap_or(0);
        let count = n.max(1);
        let (row, col) = (self.row, self.col);
        match b {
            b'A' => self.row = row.saturating_sub(count).max(1),
            b'B' => self.row = (row + count).min(LAST),
            b'C' => self.col = (col + count).min(COLS - 1),
            b'D' => self.col = col.saturating_sub(count),
            b'H' => {
                self.row = count.min(LAST);
                self.col = second.clamp(1, COLS) - 1;
            }
            b'J' => {
                let (from, to) = match n {
                    0 => (row * COLS + col, ROWS * COLS),
                    1 => (COLS, row * COLS + col + 1),
                    2 => (COLS, ROWS * COLS),
                    _ => return,
                };
                self.places.as_flattened_mut()[from..to].fill(BLANK);
            }
            b'K' => {
                let range = match n {
                    0 => col..COLS,
                    1 => 0..col + 1,
                    2 => 0..COLS,
                    _ => return,
                };
                self.places[row][range].fill(BLANK);
            }
            b'P' => {
                let count = count.min(COLS - col);
                self.places[row][col..].rotate_left(count);
                self.places[row][COLS - count..].fill(BLANK);
            }
            b'@' => {
                let count = count.min(COLS - col);
                self.places[row][col..].rotate_right(count);
                self.places[row][col..col + count].fill(BLANK);
            }
            b'M' => {
                let count = count.min(ROWS - row);
                self.places[row..].rotate_left(count);
                self.places[ROWS - count..].fill([BLANK; COLS]);
            }
            b'L' => {
                let count = count.min(ROWS - row);
                self.places[row..].rotate_right(count);
                self.places[row..row + count].fill([BLANK; COLS]);
            }
            b'h' if n == 4 => self.insert = true,
            b'l' if n == 4 => self.insert = false,
            _ => {}
        }
    }

    /// One row as cells: the zones worked out from left to right.
    fn row_cells(&self, r: usize) -> [Cell; COLS] {
        let mut zone = Zone::default();
        self.places[r].map(|p| {
            let mut bg = zone.bg;
            let mut code = WRITTEN | u32::from(p.part) << PART_SHIFT;
            match p.kind {
                Kind::Char(slot) => code |= u32::from(slot) | UNDERLINES,
                Kind::Delimiter(z) => {
                    zone = z;
                    bg = z.bg;
                    code |= DELIMITER;
                }
                Kind::Mosaic {
                    bits,
                    separated,
                    bg: own,
                } => {
                    zone.bg = own;
                    zone.line = false;
                    bg = own;
                    code |= u32::from(bits) | MOSAIC;
                    if separated {
                        code |= SEPARATED;
                    }
                }
            }
            if zone.line {
                code |= ZONE_LINE;
            }
            if zone.conceal {
                code |= CONCEALED;
                if self.mask {
                    code |= HIDDEN;
                }
            }
            let (mut ink, mut paper) = (p.fg, bg);
            if p.inverse {
                code |= INVERSE;
                std::mem::swap(&mut ink, &mut paper);
            }
            let mut attrs = Attrs::NONE;
            attrs.set(Attrs::BLINK, p.flash);
            Cell {
                code,
                fg: ink,
                bg: paper,
                attrs,
            }
        })
    }

    fn draw(&self, screen: &mut Screen) {
        let top = screen.top();
        for r in 0..ROWS {
            for (c, cell) in self.row_cells(r).into_iter().enumerate() {
                *screen.cell_mut(top + r, c) = cell;
            }
        }
        screen.goto(self.row, self.col);
    }

    /// Whether what's typed also shows here (local echo).
    pub fn echoes(&self) -> bool {
        self.protocol.linked(Link::KeyboardToScreen)
    }
}

/// The letter with an accent, for the ones the Minitel has.
fn accented(accent: u8, letter: u8) -> Option<char> {
    let (from, to) = match accent {
        0x41 => ("aeu", "àèù"),
        0x42 => ("e", "é"),
        0x43 => ("aeiou", "âêîôû"),
        0x48 => ("aeiou", "äëïöü"),
        _ => ("c", "ç"),
    };
    let i = from.find(char::from(letter))?;
    to.chars().nth(i)
}
