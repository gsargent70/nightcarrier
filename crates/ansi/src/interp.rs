//! ANSI-BBS stream interpreter: CP437 text plus the ECMA-48 / ANSI.SYS
//! control sequences BBSes use (see docs/ansi-bbs-spec.md).

use nightcarrier_core::{Attrs, Cell, DEFAULT_BG, Screen};

/// Cell codes carry this bit so CP437 `$00` isn't an empty cell.
pub const WRITTEN: u32 = 0x100;

const MAX_PARAMS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Ground,
    Esc,
    Csi,
}

#[derive(Clone, Debug)]
pub struct Interpreter {
    /// The host rang the bell (TERM-12); cleared by the machine's
    /// `take_bell`.
    pub bell: bool,
    state: State,
    params: Vec<u16>,
    private: Option<u8>,
    /// The intermediate byte of the sequence (e.g. the space in Amiga
    /// `CSI 0 SPACE p`), if any.
    intermediate: Option<u8>,
    /// Amiga console rules instead of ANSI.SYS: Latin-1 text, C1 controls
    /// (`$9B` = CSI), FF clears, SGR 1/3/4 are bold/italic/underline.
    amiga: bool,
    /// Amiga with IBM PC characters: `$80`–`$FF` print as CP437 and there
    /// are no C1 controls.
    pub pc_charset: bool,
    italic: bool,
    underline: bool,
    conceal: bool,
    /// Amiga `CSI 20 h`: LF also returns the carriage.
    newline_mode: bool,
    /// Current colours (palette indices 0–15) and attributes.
    fg: u8,
    bg: u8,
    bold: bool,
    blink: bool,
    reverse: bool,
    /// Colours SGR 0 / 39 / 49 return to (the address-book entry's).
    pub default_fg: u8,
    pub default_bg: u8,
    /// The cursor sits past the last column; the next character wraps first.
    wrap_pending: bool,
    autowrap: bool,
    /// iCE colours: blink selects a bright background instead.
    ice: bool,
    pub cursor_visible: bool,
    saved: Option<(usize, usize)>,
    reply: Vec<u8>,
    /// Scroll region (`DECSTBM`), viewport rows `top..=bottom`; `None` is
    /// the whole screen, which scrolls into the history as usual.
    margins: Option<(usize, usize)>,
    /// Origin mode (`DECOM`): row positions count from the region's top.
    origin: bool,
}

impl Interpreter {
    pub fn new(default_fg: u8, default_bg: u8) -> Self {
        Interpreter {
            bell: false,
            state: State::Ground,
            params: Vec::new(),
            private: None,
            intermediate: None,
            amiga: false,
            pc_charset: false,
            italic: false,
            underline: false,
            conceal: false,
            newline_mode: false,
            fg: default_fg,
            bg: default_bg,
            bold: false,
            blink: false,
            reverse: false,
            default_fg,
            default_bg,
            wrap_pending: false,
            autowrap: true,
            ice: false,
            cursor_visible: true,
            saved: None,
            reply: Vec::new(),
            margins: None,
            origin: false,
        }
    }

    /// An interpreter following the Amiga console's rules.
    pub fn new_amiga(default_fg: u8, default_bg: u8) -> Self {
        Interpreter {
            amiga: true,
            ..Interpreter::new(default_fg, default_bg)
        }
    }

    pub fn is_amiga(&self) -> bool {
        self.amiga
    }

    fn start_csi(&mut self) {
        self.params.clear();
        self.private = None;
        self.intermediate = None;
        self.state = State::Csi;
    }

    /// The scroll region as `(top, bottom)`, the whole screen if none.
    fn region(&self, s: &Screen) -> (usize, usize) {
        self.margins.unwrap_or((0, s.height() - 1))
    }

    /// Down a row, scrolling at the bottom of the scroll region. Without a
    /// region the screen scrolls into the history; with one, only the
    /// region scrolls, and a cursor below it stops at the last row.
    fn line_feed(&mut self, s: &mut Screen) {
        self.wrap_pending = false;
        let Some((top, bottom)) = self.margins else {
            s.line_feed();
            return;
        };
        let (row, col) = cursor(s);
        if row == bottom {
            s.scroll_region_up(top, bottom);
        } else if row + 1 < s.height() {
            s.goto(row + 1, col);
        }
    }

    /// Up a row, scrolling the region down at its top (`ESC M`).
    fn reverse_index(&mut self, s: &mut Screen) {
        self.wrap_pending = false;
        let (top, bottom) = self.region(s);
        let (row, col) = cursor(s);
        if row == top {
            s.scroll_region_down(top, bottom);
            s.goto(row, col);
        } else if row > 0 {
            s.goto(row - 1, col);
        }
    }

    /// Rows a vertical move may reach: inside the region if the cursor is
    /// in it, else the whole screen.
    fn vertical_limits(&self, s: &Screen, row: usize) -> (usize, usize) {
        let (top, bottom) = self.region(s);
        let h = s.height();
        (
            if row >= top { top } else { 0 },
            if row <= bottom { bottom } else { h - 1 },
        )
    }

    /// Row for an absolute position (1-based `n`), honouring origin mode.
    fn row_from(&self, s: &Screen, n: usize) -> usize {
        if self.origin {
            let (top, bottom) = self.region(s);
            (top + n - 1).min(bottom)
        } else {
            n - 1
        }
    }

    /// Text colour for the cursor.
    pub fn fg(&self) -> u8 {
        self.fg
    }

    pub fn take_reply(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.reply)
    }

    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            self.byte(b, screen);
        }
        screen.end_batch();
    }

    pub fn byte(&mut self, b: u8, s: &mut Screen) {
        match self.state {
            State::Ground => self.ground(b, s),
            State::Esc => self.escape(b, s),
            State::Csi => self.csi(b, s),
        }
    }

    fn ground(&mut self, b: u8, s: &mut Screen) {
        if self.amiga && !matches!(b, 0x08..=0x0A | 0x0D | 0x1B) {
            return self.amiga_ground(b, s);
        }
        match b {
            0x00 => {} // NUL padding
            0x07 => self.bell = true,
            0x08 => {
                self.wrap_pending = false;
                let (r, c) = cursor(s);
                s.goto(r, c.saturating_sub(1));
            }
            0x09 => {
                self.wrap_pending = false;
                let (r, c) = cursor(s);
                s.goto(r, ((c / 8 + 1) * 8).min(s.cols() - 1));
            }
            0x0A => {
                if self.newline_mode {
                    s.carriage_return();
                }
                self.line_feed(s);
            }
            0x0D => {
                self.wrap_pending = false;
                s.carriage_return();
            }
            0x1B => self.state = State::Esc,
            _ => self.put(b, s),
        }
    }

    /// Amiga console bytes other than BS, HT, LF, CR and ESC: Latin-1
    /// graphics print; the C0/C1 controls it knows are obeyed; other
    /// control bytes are ignored.
    fn amiga_ground(&mut self, b: u8, s: &mut Screen) {
        match b {
            0x07 => self.bell = true,
            0x0B => {
                // VT: up a line.
                self.wrap_pending = false;
                let (r, c) = cursor(s);
                s.goto(r.saturating_sub(1), c);
            }
            0x0C => {
                // FF: clear the window.
                self.wrap_pending = false;
                self.erase_display(s, 2);
            }
            0x80..=0xFF if self.pc_charset => self.put(b, s),
            0x84 => self.line_feed(s),
            0x85 => {
                s.carriage_return();
                self.line_feed(s);
            }
            0x8D => self.reverse_index(s),
            0x9B => self.start_csi(),
            _ if crate::amiga::is_printable(b) => self.put(b, s),
            _ => {}
        }
    }

    fn escape(&mut self, b: u8, s: &mut Screen) {
        self.state = State::Ground;
        match b {
            b'[' => self.start_csi(),
            b'7' => self.saved = Some(cursor(s)),
            b'8' => self.restore(s),
            b'c' => {
                let (amiga, pc) = (self.amiga, self.pc_charset);
                *self = Interpreter::new(self.default_fg, self.default_bg);
                self.amiga = amiga;
                self.pc_charset = pc;
                s.clear();
            }
            b'D' => self.line_feed(s),
            b'E' => {
                s.carriage_return();
                self.line_feed(s);
            }
            b'M' => self.reverse_index(s),
            _ => {}
        }
    }

    fn csi(&mut self, b: u8, s: &mut Screen) {
        match b {
            b'0'..=b'9' => {
                if self.params.is_empty() {
                    self.params.push(0);
                }
                let last = self.params.last_mut().expect("param");
                *last = last.saturating_mul(10).saturating_add(u16::from(b - b'0'));
            }
            b';' => {
                if self.params.is_empty() {
                    self.params.push(0);
                }
                if self.params.len() < MAX_PARAMS {
                    self.params.push(0);
                }
            }
            b'<'..=b'?' if self.params.is_empty() => self.private = Some(b),
            0x20..=0x2F => self.intermediate = Some(b),
            0x40..=0x7E => {
                self.state = State::Ground;
                match self.intermediate {
                    None => self.dispatch(b, s),
                    Some(i) if self.amiga => self.amiga_intermediate(i, b, s),
                    Some(_) => {}
                }
            }
            // A control byte inside a sequence aborts it (and is obeyed).
            0x00..=0x1F => {
                self.state = State::Ground;
                self.ground(b, s);
            }
            _ => {}
        }
    }

    /// Amiga sequences with an intermediate space: cursor on/off
    /// (`CSI SPACE p` / `CSI 0 SPACE p`) and the window status request
    /// (`CSI 0 SPACE q`), answered with the window bounds report.
    fn amiga_intermediate(&mut self, i: u8, f: u8, s: &Screen) {
        match (i, f) {
            (b' ', b'p') => {
                self.cursor_visible = self.params.first().is_none_or(|&p| p != 0);
            }
            (b' ', b'q') => {
                let (rows, cols) = (s.height(), s.cols());
                self.reply
                    .extend_from_slice(format!("\x1b[1;1;{rows};{cols} r").as_bytes());
            }
            _ => {}
        }
    }

    /// Parameter `i`, with 0 or missing meaning `default`.
    fn param(&self, i: usize, default: u16) -> u16 {
        match self.params.get(i).copied() {
            Some(0) | None => default,
            Some(v) => v,
        }
    }

    fn dispatch(&mut self, f: u8, s: &mut Screen) {
        let (row, col) = cursor(s);
        let (h, w) = (s.height(), s.cols());
        let n = usize::from(self.param(0, 1));
        if f != b'm' {
            self.wrap_pending = false;
        }
        let (min_row, max_row) = self.vertical_limits(s, row);
        let (top, bottom) = self.region(s);
        let in_region = (top..=bottom).contains(&row);
        match (self.private, f) {
            (None, b'A') => s.goto(row.saturating_sub(n).max(min_row), col),
            (None, b'B') => s.goto((row + n).min(max_row), col),
            (None, b'C') => s.goto(row, (col + n).min(w - 1)),
            (None, b'D') => s.goto(row, col.saturating_sub(n)),
            (None, b'E') => s.goto((row + n).min(max_row), 0),
            (None, b'F') => s.goto(row.saturating_sub(n).max(min_row), 0),
            (None, b'G') => s.goto(row, n - 1),
            (None, b'd') => s.goto(self.row_from(s, n), col),
            (None, b'H' | b'f') => {
                let r = self.row_from(s, usize::from(self.param(0, 1)));
                let c = usize::from(self.param(1, 1)) - 1;
                s.goto(r, c);
            }
            (None, b'r') => {
                // DECSTBM: set the scroll region (1-based, inclusive).
                let t = usize::from(self.param(0, 1)) - 1;
                let b = usize::from(self.param(1, h as u16)).min(h) - 1;
                if t < b {
                    self.margins = (t > 0 || b < h - 1).then_some((t, b));
                }
                s.goto(if self.origin { self.region(s).0 } else { 0 }, 0);
            }
            (None, b'J') => self.erase_display(s, self.params.first().copied().unwrap_or(0)),
            (None, b'K') => self.erase_line(s, self.params.first().copied().unwrap_or(0)),
            // Insert / delete lines: only inside the scroll region, moving
            // the rows from the cursor to the region's bottom.
            (None, b'L') if in_region => {
                for _ in 0..n.min(bottom - row + 1) {
                    s.scroll_region_down(row, bottom);
                }
                s.goto(row, col);
            }
            (None, b'M') if in_region => {
                for _ in 0..n.min(bottom - row + 1) {
                    s.scroll_region_up(row, bottom);
                }
                s.goto(row, col);
            }
            (None, b'P') => {
                for _ in 0..n.min(w) {
                    s.delete_char();
                }
            }
            (None, b'@') => {
                for _ in 0..n.min(w) {
                    s.insert_blank();
                }
            }
            (None, b'X') => {
                let blank = self.blank();
                for c in col..(col + n).min(w) {
                    set(s, row, c, blank);
                }
            }
            (None, b'S') => {
                for _ in 0..n.min(bottom - top + 1) {
                    s.scroll_region_up(top, bottom);
                }
            }
            (None, b'T') => {
                for _ in 0..n.min(bottom - top + 1) {
                    s.scroll_region_down(top, bottom);
                }
            }
            (None, b'm') => self.sgr(),
            (None, b's') => self.saved = Some((row, col)),
            // Amiga: CSI n u sets the line length (and CSI n t the page
            // length); a window this size needs neither.
            (None, b'u') if self.amiga && !self.params.is_empty() => {}
            (None, b'u') => self.restore(s),
            (None, b'h' | b'l') if self.params.first() == Some(&20) => {
                self.newline_mode = f == b'h';
            }
            (None, b'n') => match self.params.first().copied().unwrap_or(0) {
                5 => self.reply.extend_from_slice(b"\x1b[0n"),
                6 => {
                    let r = if self.origin {
                        row.saturating_sub(top)
                    } else {
                        row
                    };
                    self.reply
                        .extend_from_slice(format!("\x1b[{};{}R", r + 1, col + 1).as_bytes());
                }
                // SyncTERM's screen-size query.
                255 => self
                    .reply
                    .extend_from_slice(format!("\x1b[{h};{w}R").as_bytes()),
                _ => {}
            },
            (Some(b'?'), b'h' | b'l') => {
                let on = f == b'h';
                for &p in &self.params {
                    match p {
                        6 => {
                            // DECOM: also homes the cursor.
                            self.origin = on;
                            s.goto(if on { top } else { 0 }, 0);
                        }
                        7 => self.autowrap = on,
                        25 => self.cursor_visible = on,
                        33 => self.ice = on,
                        _ => {}
                    }
                }
            }
            // Device attributes, 24-bit colour and other extensions are
            // accepted and ignored.
            _ => {}
        }
    }

    fn sgr(&mut self) {
        if self.params.is_empty() {
            self.params.push(0);
        }
        let mut i = 0;
        while i < self.params.len() {
            match self.params[i] {
                0 => {
                    self.fg = self.default_fg;
                    self.bg = self.default_bg;
                    self.bold = false;
                    self.blink = false;
                    self.reverse = false;
                    self.italic = false;
                    self.underline = false;
                    self.conceal = false;
                }
                3 if self.amiga => self.italic = true,
                23 if self.amiga => self.italic = false,
                4 if self.amiga => self.underline = true,
                24 if self.amiga => self.underline = false,
                8 if self.amiga => self.conceal = true,
                28 if self.amiga => self.conceal = false,
                // 8 pens: bright colours fold onto the normal ones.
                p @ 90..=97 if self.amiga => self.fg = (p - 90) as u8,
                p @ 100..=107 if self.amiga => self.bg = (p - 100) as u8,
                1 => self.bold = true,
                2 | 22 => self.bold = false,
                5 | 6 => self.blink = true,
                25 => self.blink = false,
                7 => self.reverse = true,
                27 => self.reverse = false,
                p @ 30..=37 => self.fg = (p - 30) as u8,
                39 => self.fg = self.default_fg,
                p @ 40..=47 => self.bg = (p - 40) as u8,
                49 => self.bg = self.default_bg,
                p @ 90..=97 => self.fg = (p - 90) as u8 + 8,
                p @ 100..=107 => self.bg = (p - 100) as u8 + 8,
                // Extended colours: 256-colour indices below 16 map
                // directly; other forms are skipped.
                38 | 48 => {
                    let target = self.params[i];
                    match self.params.get(i + 1) {
                        Some(5) => {
                            if let Some(&v) = self.params.get(i + 2)
                                && v < if self.amiga { 8 } else { 16 }
                            {
                                if target == 38 {
                                    self.fg = v as u8;
                                } else {
                                    self.bg = v as u8;
                                }
                            }
                            i += 2;
                        }
                        Some(2) => i += 4,
                        _ => {}
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    /// The colours a written cell gets: bold brightens the text, blink
    /// brightens the background in iCE mode, reverse swaps them.
    fn colours(&self) -> (u8, u8, bool) {
        // Amiga bold is a heavier font, not a brighter pen.
        let fg = if self.bold && self.fg < 8 && !self.amiga {
            self.fg + 8
        } else {
            self.fg
        };
        let mut blink = self.blink;
        let bg = if self.ice && self.blink && self.bg < 8 && !self.amiga {
            blink = false;
            self.bg + 8
        } else {
            self.bg
        };
        if self.reverse {
            (bg, fg, blink)
        } else {
            (fg, bg, blink)
        }
    }

    fn cell(&self, code: u8) -> Cell {
        let (fg, bg, blink) = self.colours();
        let mut attrs = Attrs::NONE;
        attrs.set(Attrs::BLINK, blink);
        if self.amiga {
            // Boards sending PC characters are drawn for PC ANSI, where bold
            // only brightens; the Amiga pens are already bright, so PC text
            // stays at normal weight rather than the smeared Amiga bold.
            attrs.set(Attrs::BOLD, self.bold && !self.pc_charset);
            attrs.set(Attrs::ITALIC, self.italic);
            attrs.set(Attrs::UNDERLINE, self.underline);
        }
        // Concealed text: drawn in the background colour.
        let fg = if self.conceal { bg } else { fg };
        Cell {
            code: WRITTEN | u32::from(code),
            fg,
            bg: if bg == self.default_bg {
                DEFAULT_BG
            } else {
                bg
            },
            attrs,
        }
    }

    /// What erasing leaves: nothing, or spaces in a non-default background.
    fn blank(&self) -> Cell {
        let cell = self.cell(b' ');
        if cell.bg == DEFAULT_BG {
            Cell::EMPTY
        } else {
            cell
        }
    }

    fn put(&mut self, b: u8, s: &mut Screen) {
        if self.wrap_pending {
            self.wrap_pending = false;
            if self.autowrap {
                s.carriage_return();
                self.line_feed(s);
            }
        }
        let (row, col) = cursor(s);
        set(s, row, col, self.cell(b));
        if col + 1 < s.cols() {
            s.goto(row, col + 1);
        } else {
            self.wrap_pending = true;
        }
    }

    fn restore(&mut self, s: &mut Screen) {
        if let Some((r, c)) = self.saved {
            self.wrap_pending = false;
            s.goto(r, c);
        }
    }

    fn erase_display(&mut self, s: &mut Screen, mode: u16) {
        let (row, col) = cursor(s);
        let (h, w) = (s.height(), s.cols());
        let blank = self.blank();
        match mode {
            0 => {
                self.erase_line(s, 0);
                for r in row + 1..h {
                    clear_row(s, r, 0, w, blank);
                }
            }
            1 => {
                for r in 0..row {
                    clear_row(s, r, 0, w, blank);
                }
                clear_row(s, row, 0, col + 1, blank);
            }
            _ => {
                // ANSI.SYS homes the cursor; BBSes rely on it.
                s.clear();
                if !blank.is_empty() {
                    for r in 0..h {
                        clear_row(s, r, 0, w, blank);
                    }
                }
                s.goto(0, 0);
            }
        }
    }

    fn erase_line(&mut self, s: &mut Screen, mode: u16) {
        let (row, col) = cursor(s);
        let w = s.cols();
        let blank = self.blank();
        match mode {
            0 => clear_row(s, row, col, w, blank),
            1 => clear_row(s, row, 0, col + 1, blank),
            _ => clear_row(s, row, 0, w, blank),
        }
    }
}

/// Viewport-relative cursor.
fn cursor(s: &Screen) -> (usize, usize) {
    let (r, c) = s.cursor();
    (r - s.top(), c)
}

/// Write a cell at a viewport position without moving the cursor. Blank
/// cells past the end of a row aren't materialised.
fn set(s: &mut Screen, row: usize, col: usize, cell: Cell) {
    let abs = s.top() + row;
    if cell.is_empty() && s.row(abs).is_none_or(|r| col >= r.cells.len()) {
        return;
    }
    *s.cell_mut(abs, col) = cell;
}

fn clear_row(s: &mut Screen, row: usize, from: usize, to: usize, blank: Cell) {
    for c in from..to {
        set(s, row, c, blank);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::DEFAULT_FG;

    fn run(bytes: &[u8]) -> (Interpreter, Screen) {
        let mut i = Interpreter::new(DEFAULT_FG, 0);
        let mut s = Screen::new(80, 25, true);
        i.feed(bytes, &mut s);
        (i, s)
    }

    fn text(s: &Screen, r: usize) -> String {
        s.rows().get(r).map_or(String::new(), |row| {
            row.cells
                .iter()
                .map(|c| {
                    if c.is_empty() {
                        ' '
                    } else {
                        crate::cp437::TABLE[c.code as usize & 0xFF]
                    }
                })
                .collect::<String>()
                .trim_end()
                .to_string()
        })
    }

    fn cell(s: &Screen, r: usize, c: usize) -> Cell {
        s.rows()[r].cells[c]
    }

    #[test]
    fn cursor_movement_and_positioning() {
        let (_, s) = run(b"\x1b[5;10HX\x1b[2AY\x1b[3DZ\x1b[HA");
        assert_eq!(text(&s, 0), "A");
        assert_eq!(text(&s, 2), "        Z Y");
        assert_eq!(text(&s, 4), "         X");
    }

    #[test]
    fn sgr_colours_bold_and_reverse() {
        let (_, s) = run(b"\x1b[1;31;44mA\x1b[0mB\x1b[7;32mC\x1b[0;93;101mD");
        assert_eq!((cell(&s, 0, 0).fg, cell(&s, 0, 0).bg), (9, 4));
        assert_eq!((cell(&s, 0, 1).fg, cell(&s, 0, 1).bg), (7, DEFAULT_BG));
        assert_eq!((cell(&s, 0, 2).fg, cell(&s, 0, 2).bg), (0, 2), "reverse");
        assert_eq!((cell(&s, 0, 3).fg, cell(&s, 0, 3).bg), (11, 9));
    }

    #[test]
    fn blink_or_ice_colours() {
        let (_, s) = run(b"\x1b[5;44mA\x1b[?33hB");
        assert!(cell(&s, 0, 0).attrs.contains(Attrs::BLINK));
        assert_eq!(cell(&s, 0, 0).bg, 4);
        assert!(!cell(&s, 0, 1).attrs.contains(Attrs::BLINK));
        assert_eq!(cell(&s, 0, 1).bg, 12, "iCE: bright background");
    }

    #[test]
    fn eighty_columns_wrap_late_so_crlf_does_not_double_space() {
        let mut src = vec![b'#'; 80];
        src.extend_from_slice(b"\r\nNEXT");
        let (_, s) = run(&src);
        assert_eq!(text(&s, 1), "NEXT");
        let mut src = vec![b'#'; 81];
        src.extend_from_slice(b"X");
        let (_, s) = run(&src);
        assert_eq!(text(&s, 1), "#X");
    }

    #[test]
    fn erase_in_line_and_display() {
        let (_, s) = run(b"ABCDEF\x1b[1;3H\x1b[K\r\nGHI\x1b[1J");
        assert_eq!(text(&s, 0), "");
        assert_eq!(text(&s, 1), "");
        let (_, s) = run(b"ABC\x1b[44m\x1b[2J");
        assert_eq!(s.cursor(), (0, 0));
        assert_eq!(cell(&s, 24, 79).bg, 4, "clear fills with the background");
    }

    #[test]
    fn line_and_character_editing() {
        let (_, s) = run(b"ONE\r\nTWO\r\nTHREE\x1b[2;1H\x1b[M");
        assert_eq!((text(&s, 1), text(&s, 2)), ("THREE".into(), "".into()));
        let (_, s) = run(b"ABCDE\x1b[1;2H\x1b[2P");
        assert_eq!(text(&s, 0), "ADE");
        let (_, s) = run(b"ABC\x1b[1;2H\x1b[2@");
        assert_eq!(text(&s, 0), "A  BC");
        let (_, s) = run(b"ABCDE\x1b[1;2H\x1b[2X");
        assert_eq!(text(&s, 0), "A  DE");
    }

    #[test]
    fn cursor_reports_and_save_restore() {
        let (mut i, s) = run(b"\x1b[3;7H\x1b[6n\x1b[s\x1b[HX\x1b[uY");
        assert_eq!(i.take_reply(), b"\x1b[3;7R");
        assert_eq!(text(&s, 2), "      Y");
        let (mut i, _) = run(b"\x1b[255n");
        assert_eq!(i.take_reply(), b"\x1b[25;80R");
    }

    /// Rows labelled L01..L25.
    fn filled(rest: &[u8]) -> Vec<u8> {
        let mut v: Vec<u8> = (1..=25)
            .map(|r| format!("L{r:02}"))
            .collect::<Vec<_>>()
            .join("\r\n")
            .into_bytes();
        v.extend_from_slice(rest);
        v
    }

    #[test]
    fn scroll_region_scrolls_only_inside() {
        let (_, s) = run(&filled(b"\x1b[5;10r\x1b[10;1HX\nA\nB"));
        assert_eq!(text(&s, 3), "L04");
        assert_eq!(text(&s, 4), "L07", "two rows scrolled out of the region");
        assert_eq!(
            (text(&s, 7), text(&s, 8), text(&s, 9)),
            ("X10".into(), " A".into(), "  B".into())
        );
        assert_eq!(text(&s, 10), "L11", "below the region untouched");
        // Reverse index at the top margin scrolls the region down.
        let (_, s) = run(&filled(b"\x1b[4;8r\x1b[4;1H\x1bMR"));
        assert_eq!(
            (text(&s, 3), text(&s, 4), text(&s, 8)),
            ("R".into(), "L04".into(), "L09".into())
        );
    }

    #[test]
    fn scroll_region_limits_editing_and_movement() {
        // IL inside the region pushes rows off its bottom, not the screen's.
        let (_, s) = run(&filled(b"\x1b[5;12r\x1b[7;1H\x1b[3L"));
        assert_eq!(
            (text(&s, 6), text(&s, 9), text(&s, 11), text(&s, 12)),
            ("".into(), "L07".into(), "L09".into(), "L13".into())
        );
        // IL outside the region is ignored (VT100).
        let (_, s) = run(&filled(b"\x1b[5;12r\x1b[20;1H\x1b[2L"));
        assert_eq!(text(&s, 19), "L20");
        // CUU/CUD stop at the margins; origin mode counts from the top one.
        let (_, s) = run(&filled(b"\x1b[5;15r\x1b[10;1H\x1b[20AU\x1b[?6h\x1b[2;3HO"));
        assert_eq!((text(&s, 4), text(&s, 5)), ("U05".into(), "L0O".into()));
        // The region doesn't send lines into the scrollback.
        let mut i = Interpreter::new(DEFAULT_FG, 0);
        let mut s = Screen::new(80, 25, false);
        i.feed(&filled(b"\x1b[1;24r\x1b[24;1H\n\n\n"), &mut s);
        assert_eq!(s.top(), 0);
    }

    fn run_amiga(bytes: &[u8]) -> (Interpreter, Screen) {
        let mut i = Interpreter::new_amiga(DEFAULT_FG, 0);
        let mut s = Screen::new(80, 25, true);
        i.feed(bytes, &mut s);
        (i, s)
    }

    #[test]
    fn amiga_latin1_and_c1_controls() {
        // $9B is CSI; Latin-1 prints; other controls are ignored.
        let (_, s) = run_amiga(b"\x9b3;5H\xe9t\xe9\x03\x7f\x81!");
        assert_eq!(s.rows()[2].cells[4].code & 0xFF, 0xE9);
        let codes: Vec<u32> = s.rows()[2].cells[4..8]
            .iter()
            .map(|c| c.code & 0xFF)
            .collect();
        assert_eq!(codes, [0xE9, 0x74, 0xE9, 0x21]);
        // FF clears and homes; VT goes up; NEL/IND/RI.
        let (_, s) = run_amiga(b"AB\x0cC\r\n\n\x0bD\x85E\x8dF");
        assert_eq!(s.cursor(), (1, 2));
        assert_eq!(s.rows()[0].cells[0].code & 0xFF, u32::from(b'C'));
        assert_eq!(s.rows()[1].cells[0].code & 0xFF, u32::from(b'D'));
        assert_eq!(s.rows()[2].cells[0].code & 0xFF, u32::from(b'E'));
        assert_eq!(s.rows()[1].cells[1].code & 0xFF, u32::from(b'F'));
    }

    #[test]
    fn amiga_with_pc_charset_prints_cp437_bytes() {
        let mut i = Interpreter::new_amiga(DEFAULT_FG, 0);
        i.pc_charset = true;
        let mut s = Screen::new(80, 25, true);
        // Box drawing and C1-range letters print; $9B is a character too.
        i.feed(b"\xc9\xcd\xbb\x80\x9b\x1b[1mB\x0cX", &mut s);
        assert_eq!(text(&s, 0), "X", "FF still clears");
        let mut s = Screen::new(80, 25, true);
        i.feed(b"\xc9\xcd\xbb\x80\x9b", &mut s);
        assert_eq!(text(&s, 0), "╔═╗Ç¢");
        // Bold doesn't smear the PC font; italic and underline still apply.
        i.feed(b"\x1b[1;4mB", &mut s);
        let b = cell(&s, 0, 5);
        assert!(!b.attrs.contains(Attrs::BOLD));
        assert!(b.attrs.contains(Attrs::UNDERLINE));
    }

    #[test]
    fn amiga_styles_and_pens() {
        let (_, s) = run_amiga(b"\x1b[1;3;4;31mA\x1b[0;93;104mB\x1b[8mC");
        let a = cell(&s, 0, 0);
        assert_eq!(a.fg, 1, "bold doesn't brighten on the Amiga");
        assert!(
            a.attrs
                .contains(Attrs::BOLD | Attrs::ITALIC | Attrs::UNDERLINE)
        );
        assert_eq!((cell(&s, 0, 1).fg, cell(&s, 0, 1).bg), (3, 4), "8 pens");
        assert_eq!(cell(&s, 0, 2).fg, cell(&s, 0, 2).bg, "concealed");
        // The PC flavour keeps bold = bright and no styles.
        let (_, s) = run(b"\x1b[1;4;31mA");
        assert_eq!(cell(&s, 0, 0).fg, 9);
        assert!(!cell(&s, 0, 0).attrs.contains(Attrs::UNDERLINE));
    }

    #[test]
    fn amiga_cursor_window_status_and_newline_mode() {
        let (mut i, _) = run_amiga(b"\x9b0 p");
        assert!(!i.cursor_visible);
        i.feed(b"\x9b p\x9b0 q", &mut Screen::new(80, 25, true));
        assert!(i.cursor_visible);
        assert_eq!(i.take_reply(), b"\x1b[1;1;25;80 r");
        let (_, s) = run_amiga(b"\x1b[20hAB\nC\x1b[80u");
        assert_eq!(text(&s, 1), "C");
        // The PC flavour prints $9B (CP437 '¢') and ignores the space forms.
        let (_, s) = run(b"\x9b");
        assert_eq!(text(&s, 0), "¢");
    }

    #[test]
    fn controls_print_as_cp437_glyphs() {
        let (_, s) = run(b"\x03\x0e\x7f");
        assert_eq!(text(&s, 0), "♥♫⌂");
    }

    #[test]
    fn unknown_and_extended_sequences_are_ignored() {
        let (_, s) = run(b"\x1b[1;24r\x1b[0;1;2;3 qA\x1b[38;2;1;2;3mB\x1b[?7lC");
        assert_eq!(text(&s, 0), "ABC");
    }
}
