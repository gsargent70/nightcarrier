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
    /// Inside a control string (`ESC P`, `ESC ]`, `ESC _`, `ESC ^`,
    /// `ESC X`), whose introducer this is, up to its terminator.
    Str(u8),
    /// An ESC inside a control string: `\` ends it.
    StrEsc(u8),
    /// Inside a music string (MACH-21), whose introducer this is (`|`, `N`
    /// or `M`), up to its [`MUSIC_END`].
    Music(u8),
}

/// Ends a music string.
const MUSIC_END: u8 = 0x0E;

/// The longest music string; a longer one isn't music.
const MAX_MUSIC: usize = 4096;

/// The most music strings kept waiting for the app.
const MAX_TUNES: usize = 64;

/// What a music string is made of (CTerm's list).
fn is_music(b: u8) -> bool {
    matches!(b.to_ascii_uppercase(),
        b'A'..=b'G' | b'L'..=b'P' | b'S' | b'T' | b'0'..=b'9'
        | b'.' | b'-' | b'+' | b'#' | b'<' | b'>' | b' ')
}

/// The longest control string kept (a board's 8 × 16 font is about 5.5
/// KB of base64); the rest of a longer one is skipped.
const MAX_STRING: usize = 16 * 1024;

/// The most answer bytes kept waiting to be sent.
const MAX_REPLY: usize = 1024;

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
    /// CTerm fonts (TERM-23): the banks in use and the four font slots.
    pub fonts: crate::cterm::Fonts,
    /// CTerm `CSI ? 31 h`: bold text uses font slot 1.
    alt_bright: bool,
    /// CTerm `CSI ? 32 h`: bold no longer brightens the colour.
    bright_off: bool,
    /// CTerm `CSI ? 34 h`: blinking text uses font slot 2.
    alt_blink: bool,
    /// CTerm `CSI ? 35 h`: blink no longer blinks.
    blink_off: bool,
    /// The control string being read.
    string: Vec<u8>,
    /// Tunes for the app to play (MACH-21), taken by the machine's
    /// `take_music`.
    pub music: Vec<Vec<u8>>,
    /// Which introducers start a music string (CTerm's `CSI = Ps M`): 0 is
    /// `CSI |` only, 1 adds `CSI N`, 2 adds `CSI M`.
    music_codes: u16,
    /// Music strings begun, so one can be told from the next.
    pub strings_begun: u32,
    /// A music string has just ended: a shift-in straight after it, which
    /// boards send for terminals that don't know the music, isn't shown.
    music_ended: bool,
    /// The font's cell in pixels, for CTerm's `CSI = 3 n`.
    pub cell_size: (u8, u8),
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
            fonts: crate::cterm::Fonts::new(),
            alt_bright: false,
            bright_off: false,
            alt_blink: false,
            blink_off: false,
            string: Vec::new(),
            music: Vec::new(),
            music_codes: 2,
            strings_begun: 0,
            music_ended: false,
            cell_size: (8, 16),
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
        let (row, col) = cursor(s);
        let Some((top, bottom)) = self.margins else {
            s.line_feed();
            if row + 1 == s.height() {
                self.fill_rows(row, 1, s);
            }
            return;
        };
        if row == bottom {
            s.scroll_region_up(top, bottom);
            self.fill_rows(bottom, 1, s);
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
            self.fill_rows(top, 1, s);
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

    /// Queue an answer for the board. Past [`MAX_REPLY`] waiting bytes,
    /// answers are dropped, so a flood of queries can't make us send
    /// many times what the board sent.
    fn answer(&mut self, bytes: &[u8]) {
        if self.reply.len() + bytes.len() <= MAX_REPLY {
            self.reply.extend_from_slice(bytes);
        }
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
            State::Str(kind) => match b {
                0x1B => self.state = State::StrEsc(kind),
                // OSC may also end with BEL.
                0x07 if kind == b']' => self.end_string(kind),
                _ => {
                    if self.string.len() < MAX_STRING {
                        self.string.push(b);
                    }
                }
            },
            State::Music(kind) => self.music_byte(kind, b, s),
            State::StrEsc(kind) => {
                if b == b'\\' {
                    self.end_string(kind);
                } else {
                    // Not a terminator: the string ends unread, and this
                    // ESC starts a new sequence.
                    self.string.clear();
                    self.state = State::Esc;
                    self.escape(b, s);
                }
            }
        }
    }

    /// A byte of a music string. Anything that isn't music ends it, and is
    /// then obeyed as usual.
    fn music_byte(&mut self, kind: u8, b: u8, s: &mut Screen) {
        if is_music(b) && self.string.len() < MAX_MUSIC {
            self.string.push(b);
        } else if b == MUSIC_END && !self.string.is_empty() {
            self.state = State::Ground;
            self.music_ended = true;
            let mut tune = std::mem::take(&mut self.string);
            // `CSI MF…` is `CSI M` and "F…", but means "MF…".
            let mode = match tune[0].to_ascii_uppercase() {
                b'B' | b'F' | b'L' | b'S' => true,
                b'N' => !tune.get(1).is_some_and(u8::is_ascii_digit),
                _ => false,
            };
            if kind == b'M' && mode {
                tune.insert(0, b'M');
            }
            if self.music.len() < MAX_TUNES {
                self.music.push(tune);
            }
        } else {
            self.show_held(s);
            self.byte(b, s);
        }
    }

    /// Bytes of a music string that hasn't ended yet (and its introducer).
    /// After `CSI M`, which is also "delete line", they may not be one.
    pub fn held(&self) -> usize {
        if matches!(self.state, State::Music(_)) {
            1 + self.string.len()
        } else {
            0
        }
    }

    /// It wasn't a tune. After `CSI M`, delete the line and show the text
    /// held; the other introducers only mean music, so there it's dropped.
    pub fn show_held(&mut self, s: &mut Screen) {
        let State::Music(kind) = self.state else {
            return;
        };
        self.state = State::Ground;
        let text = std::mem::take(&mut self.string);
        if kind == b'M' {
            self.delete_lines(1, s);
            for b in text {
                self.ground(b, s);
            }
        }
    }

    /// Delete lines at the cursor: only inside the scroll region, moving
    /// up the rows from there to the region's bottom.
    fn delete_lines(&mut self, n: usize, s: &mut Screen) {
        self.wrap_pending = false;
        let (row, col) = cursor(s);
        let (top, bottom) = self.region(s);
        if (top..=bottom).contains(&row) {
            let n = n.min(bottom - row + 1);
            for _ in 0..n {
                s.scroll_region_up(row, bottom);
            }
            self.fill_rows(bottom + 1 - n, n, s);
            s.goto(row, col);
        }
    }

    /// A finished control string: CTerm's loadable fonts are kept; any
    /// other string (palette changes, SyncTERM's APC commands) is ignored.
    fn end_string(&mut self, kind: u8) {
        self.state = State::Ground;
        let text = std::mem::take(&mut self.string);
        if kind != b'P' || self.amiga {
            return;
        }
        let Some(rest) = text.strip_prefix(b"CTerm:Font:") else {
            return;
        };
        let Some(colon) = rest.iter().position(|&c| c == b':') else {
            return;
        };
        let number = std::str::from_utf8(&rest[..colon])
            .ok()
            .and_then(|n| n.parse::<u8>().ok());
        if let (Some(n), Some(data)) = (number, crate::cterm::base64(&rest[colon + 1..])) {
            self.fonts.load(n, &data);
        }
    }

    fn ground(&mut self, b: u8, s: &mut Screen) {
        if std::mem::take(&mut self.music_ended) && b == 0x0F {
            return;
        }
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
                let mut fonts = std::mem::take(&mut self.fonts);
                let cell_size = self.cell_size;
                fonts.slots = [0; 4];
                *self = Interpreter::new(self.default_fg, self.default_bg);
                self.amiga = amiga;
                self.pc_charset = pc;
                self.fonts = fonts;
                self.cell_size = cell_size;
                s.clear();
            }
            // Control strings: DCS, OSC, APC, PM and SOS.
            b'P' | b']' | b'_' | b'^' | b'X' => {
                self.string.clear();
                self.state = State::Str(b);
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
                    // CTerm font selection: CSI Ps1 ; Ps2 SP D.
                    Some(b' ') if b == b'D' && self.private.is_none() => {
                        let p = |i| self.params.get(i).copied().unwrap_or(0);
                        let (slot, number) = (p(0), p(1));
                        self.fonts.select(slot, number);
                    }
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
                self.answer(format!("\x1b[1;1;{rows};{cols} r").as_bytes());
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
            // Insert lines: only inside the scroll region, moving the rows
            // from the cursor to the region's bottom.
            (None, b'L') if in_region => {
                let n = n.min(bottom - row + 1);
                for _ in 0..n {
                    s.scroll_region_down(row, bottom);
                }
                self.fill_rows(row, n, s);
                s.goto(row, col);
            }
            // Music (MACH-21). `CSI M` may be a delete line instead: what
            // follows decides.
            (None, b'|' | b'N' | b'M')
                if self.params.is_empty()
                    && !self.amiga
                    && match f {
                        b'N' => self.music_codes >= 1,
                        b'M' => self.music_codes >= 2,
                        _ => true,
                    } =>
            {
                self.string.clear();
                self.strings_begun = self.strings_begun.wrapping_add(1);
                self.state = State::Music(f);
            }
            (Some(b'='), b'M') if !self.amiga => {
                self.music_codes = self.params.first().copied().unwrap_or(0).min(2);
            }
            (None, b'M') => self.delete_lines(n, s),
            (None, b'P') => {
                let n = n.min(w - col);
                for _ in 0..n {
                    s.delete_char();
                }
                clear_row(s, row, w - n, w, self.fill());
            }
            (None, b'@') => {
                let n = n.min(w - col);
                for _ in 0..n {
                    s.insert_blank();
                }
                clear_row(s, row, col, col + n, self.fill());
            }
            (None, b'X') => {
                let blank = self.blank();
                for c in col..(col + n).min(w) {
                    set(s, row, c, blank);
                }
            }
            (None, b'S') => {
                let n = n.min(bottom - top + 1);
                for _ in 0..n {
                    s.scroll_region_up(top, bottom);
                }
                self.fill_rows(bottom + 1 - n, n, s);
            }
            (None, b'T') => {
                let n = n.min(bottom - top + 1);
                for _ in 0..n {
                    s.scroll_region_down(top, bottom);
                }
                self.fill_rows(top, n, s);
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
                5 => self.answer(b"\x1b[0n"),
                6 => {
                    let r = if self.origin {
                        row.saturating_sub(top)
                    } else {
                        row
                    };
                    self.answer(format!("\x1b[{};{}R", r + 1, col + 1).as_bytes());
                }
                // SyncTERM's screen-size query.
                255 => self.answer(format!("\x1b[{h};{w}R").as_bytes()),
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
                        31 => self.alt_bright = on,
                        32 => self.bright_off = on,
                        33 => self.ice = on,
                        34 => self.alt_blink = on,
                        35 => self.blink_off = on,
                        _ => {}
                    }
                }
            }
            // CTerm (TERM-23): say who we are, what's supported, and
            // the state of fonts and modes.
            (None, b'c') if !self.amiga && self.params.first().copied().unwrap_or(0) == 0 => {
                self.answer(crate::cterm::DA_REPLY);
            }
            (Some(b'<'), b'c') if !self.amiga => {
                self.answer(crate::cterm::CTDA_REPLY);
            }
            (Some(b'='), b'n') if !self.amiga => self.cterm_report(),
            // CTerm 24-bit colour, drawn with the nearest of the 16.
            (None, b't') if !self.amiga && self.params.len() == 4 && self.params[0] <= 1 => {
                let rgb = [self.params[1], self.params[2], self.params[3]];
                let c = crate::cterm::nearest(&crate::colors::PALETTE, rgb);
                if self.params[0] == 1 {
                    self.fg = c;
                } else {
                    self.bg = c;
                }
            }
            // Other extensions are accepted and ignored.
            _ => {}
        }
    }

    /// CTerm's `CSI = Ps n` state and mode reports.
    fn cterm_report(&mut self) {
        let reply = match self.params.first().copied().unwrap_or(1) {
            1 => {
                let f = &self.fonts;
                let [s0, s1, s2, s3] = f.slots;
                format!(
                    "\x1b[=1;{};{};{s0};{s1};{s2};{s3}n",
                    f.first_free(),
                    f.result
                )
            }
            2 => {
                let modes: Vec<String> = [
                    (6, self.origin),
                    (7, self.autowrap),
                    (25, self.cursor_visible),
                    (31, self.alt_bright),
                    (32, self.bright_off),
                    (33, self.ice),
                    (34, self.alt_blink),
                    (35, self.blink_off),
                ]
                .iter()
                .filter(|m| m.1)
                .map(|m| m.0.to_string())
                .collect();
                format!("\x1b[=2;{}n", modes.join(";"))
            }
            3 => format!("\x1b[=3;{};{}n", self.cell_size.1, self.cell_size.0),
            4 => "\x1b[=4;0n".into(),
            5 => "\x1b[=5;0n".into(),
            6 => "\x1b[=6;0n".into(),
            7 => "\x1b[=7n".into(),
            _ => return,
        };
        self.answer(reply.as_bytes());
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
        let fg = if self.bold && self.fg < 8 && !self.amiga && !self.bright_off {
            self.fg + 8
        } else {
            self.fg
        };
        let mut blink = self.blink && !self.blink_off;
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
        // The CTerm font slot this text's attributes pick, and its bank.
        let slot = usize::from(self.alt_bright && self.bold)
            | usize::from(self.alt_blink && self.blink) << 1;
        let bank = self.fonts.bank_of(self.fonts.slots[slot]);
        Cell {
            code: WRITTEN | u32::from(code) | u32::from(bank) << crate::cterm::BANK_SHIFT,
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

    /// What scrolling, inserting and deleting leave behind: the current
    /// background, as CTerm's manual says. (Not on the Amiga, whose own
    /// rule isn't known here.)
    fn fill(&self) -> Cell {
        if self.amiga {
            Cell::EMPTY
        } else {
            self.blank()
        }
    }

    /// Fill `n` new, empty rows from viewport row `row` on.
    fn fill_rows(&self, row: usize, n: usize, s: &mut Screen) {
        let fill = self.fill();
        if !fill.is_empty() {
            for r in row..row + n {
                clear_row(s, r, 0, s.cols(), fill);
            }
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

    fn tunes(bytes: &[u8]) -> Vec<String> {
        let (i, _) = run(bytes);
        i.music
            .iter()
            .map(|t| String::from_utf8(t.clone()).unwrap())
            .collect()
    }

    #[test]
    fn music_strings_are_taken_and_not_shown() {
        for intro in ["|", "N", "M"] {
            let (i, s) = run(format!("ab\x1b[{intro}T120 o3l8c+d.\x0e\x0fcd").as_bytes());
            assert_eq!(i.music, [b"T120 o3l8c+d.".to_vec()], "{intro}");
            assert_eq!(text(&s, 0), "abcd", "{intro}");
            assert_eq!(i.held(), 0);
        }
        // Only a shift-in straight after the tune is hidden: it's a
        // character otherwise.
        let (_, s) = run(b"\x1b[|C\x0ea\x0f");
        assert_eq!(text(&s, 0), "a\u{263C}");
    }

    /// `CSI MF` is read as `CSI M` and an F: the M is put back.
    #[test]
    fn the_m_of_mf_is_put_back() {
        assert_eq!(tunes(b"\x1b[MFCDE\x0e"), ["MFCDE"]);
        assert_eq!(tunes(b"\x1b[MbCDE\x0e"), ["MbCDE"]);
        assert_eq!(tunes(b"\x1b[MNCDE\x0e"), ["MNCDE"]);
        assert_eq!(tunes(b"\x1b[MN33\x0e"), ["N33"]);
        assert_eq!(tunes(b"\x1b[MCDE\x0e"), ["CDE"]);
        assert_eq!(tunes(b"\x1b[|FCDE\x0e\x1b[NMFC\x0e"), ["FCDE", "MFC"]);
    }

    /// `CSI M` is still delete line, whatever text follows it.
    #[test]
    fn delete_line_still_works() {
        let before = b"one\r\ntwo\r\nthree\r\nfour\x1b[2;1H\x1b[M";
        for after in [
            &b"\x1b[9;1Hx"[..],
            b"CABBAGE\r\n",
            b"A dog.\x1b[1m!",
            b"\x0e",
            b"Dead, red",
        ] {
            let (mut i, mut s) = run(before);
            // Held until what follows settles it.
            assert_eq!((i.held(), text(&s, 1).as_str()), (1, "two"));
            i.feed(after, &mut s);
            assert!(i.music.is_empty());
            // The same with the count given, which is never music.
            let (mut j, mut t) = run(b"one\r\ntwo\r\nthree\r\nfour\x1b[2;1H\x1b[1M");
            assert_eq!((j.held(), text(&t, 1).as_str()), (0, "three"));
            j.feed(after, &mut t);
            assert_eq!(s.rows(), t.rows(), "{after:?}");
            assert_eq!(s.cursor(), t.cursor());
        }
        // Nothing more comes: the app has it shown.
        let (mut i, mut s) = run(before);
        i.feed(b"CAB", &mut s);
        assert_eq!(i.held(), 4);
        i.show_held(&mut s);
        assert_eq!(
            (text(&s, 1).as_str(), text(&s, 2).as_str()),
            ("CABee", "four")
        );
        i.feed(b"BAGE\x0e", &mut s);
        assert!(i.music.is_empty());
    }

    #[test]
    fn broken_music_is_dropped_and_the_rest_shown() {
        let (i, s) = run(b"\x1b[|CDE\x1b[1mhi");
        assert!(i.music.is_empty());
        assert_eq!(text(&s, 0), "hi");
        let mut long = b"\x1b[|".to_vec();
        long.extend([b'C'; MAX_MUSIC + 1]);
        let (i, s) = run(&long);
        assert!(i.music.is_empty());
        assert_eq!(text(&s, 0), "C");
        // A flood of tunes is cut short.
        assert_eq!(tunes(&b"\x1b[|C\x0e".repeat(500)).len(), MAX_TUNES);
    }

    /// A tune that never ends doesn't swallow what comes later.
    #[test]
    fn an_unfinished_tune_is_given_up() {
        for intro in ["|", "N"] {
            let (mut i, mut s) = run(format!("a\x1b[{intro}CDE").as_bytes());
            assert_eq!(i.held(), 4);
            i.show_held(&mut s);
            assert_eq!((i.held(), text(&s, 0).as_str()), (0, "a"));
            i.feed(b"BAD", &mut s);
            assert_eq!(text(&s, 0), "aBAD");
        }
    }

    /// CTerm's choice of introducers; the Amiga has none.
    #[test]
    fn the_board_can_choose_the_music_codes() {
        let all = "\x1b[|A\x0e\x1b[NB\x0e\x1b[MC\x0e";
        assert_eq!(tunes(format!("\x1b[=0M{all}").as_bytes()), ["A"]);
        assert_eq!(tunes(format!("\x1b[=1M{all}").as_bytes()), ["A", "B"]);
        assert_eq!(tunes(format!("\x1b[=2M{all}").as_bytes()), ["A", "B", "C"]);
        assert_eq!(tunes(format!("\x1b[=0M\x1b[=2M{all}").as_bytes()).len(), 3);
        let mut i = Interpreter::new_amiga(DEFAULT_FG, 0);
        let mut s = Screen::new(80, 25, true);
        i.feed(all.as_bytes(), &mut s);
        assert!(i.music.is_empty() && i.held() == 0);
    }

    /// An interpreter whose CTerm fonts are 32 (C64) and 42 (Topaz).
    fn with_fonts() -> (Interpreter, Screen) {
        let mut i = Interpreter::new(DEFAULT_FG, 0);
        i.fonts.set_source(std::sync::Arc::new(|n| {
            matches!(n, 32 | 42).then(|| nightcarrier_core::BitmapFont::new(8, 8, vec![0; 2048]))
        }));
        (i, Screen::new(80, 25, true))
    }

    fn bank(s: &Screen, r: usize, c: usize) -> u32 {
        cell(s, r, c).code >> crate::cterm::BANK_SHIFT
    }

    #[test]
    fn cterm_font_selection() {
        let (mut i, mut s) = with_fonts();
        i.feed(b"A\x1b[0;32 DB\x1b[0;42 DC\x1b[0;0 DD", &mut s);
        assert_eq!(text(&s, 0), "ABCD");
        assert_eq!(
            [
                bank(&s, 0, 0),
                bank(&s, 0, 1),
                bank(&s, 0, 2),
                bank(&s, 0, 3)
            ],
            [0, 1, 2, 0]
        );
        // A font this build lacks fails and leaves the slot alone.
        i.feed(b"\x1b[0;32 D\x1b[0;5 DE\x1b[=1n", &mut s);
        assert_eq!(bank(&s, 0, 4), 1);
        assert_eq!(i.take_reply(), b"\x1b[=1;46;1;32;0;0;0n");
        // Slots 1 and 2 are used by bold and blink only when asked for.
        i.feed(
            b"\x1b[0;0 D\x1b[1;42 D\x1b[2;32 D\x1b[1mF\x1b[?31hG\x1b[0;5mH\x1b[?34hI",
            &mut s,
        );
        assert_eq!(
            [
                bank(&s, 0, 5),
                bank(&s, 0, 6),
                bank(&s, 0, 7),
                bank(&s, 0, 8)
            ],
            [0, 2, 0, 1]
        );
        // ?32 and ?35 stop bold brightening and blink blinking.
        i.feed(b"\x1b[0;1;5m\x1b[?32;35hJ", &mut s);
        let j = cell(&s, 0, 9);
        assert_eq!(j.fg, DEFAULT_FG);
        assert!(!j.attrs.contains(Attrs::BLINK));
        // RIS clears the slots but keeps the fonts fetched.
        i.feed(b"\x1bcK", &mut s);
        assert_eq!(bank(&s, 0, 0), 0);
        assert_eq!(i.fonts.banks().len(), 2);
    }

    #[test]
    fn cterm_loaded_font() {
        let (mut i, mut s) = with_fonts();
        let glyphs = [0x5Au8; 2048];
        let b64 = base64_encode(&glyphs);
        let mut seq = b"\x1bPCTerm:Font:46:".to_vec();
        seq.extend_from_slice(b64.as_bytes());
        seq.extend_from_slice(b"\x1b\\\x1b[0;46 DZ");
        i.feed(&seq, &mut s);
        assert_eq!(text(&s, 0), "Z", "the string printed nothing");
        assert_eq!(bank(&s, 0, 0), 1);
        assert_eq!(i.fonts.banks()[0].1.row(3, 2), 0x5A);
        i.feed(b"\x1b[=1n", &mut s);
        assert_eq!(i.take_reply(), b"\x1b[=1;47;0;46;0;0;0n");
    }

    fn base64_encode(data: &[u8]) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for c in data.chunks(3) {
            let n = (u32::from(c[0]) << 16)
                | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
                | u32::from(*c.get(2).unwrap_or(&0));
            for k in 0..=c.len() {
                out.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            }
        }
        out
    }

    #[test]
    fn a_flood_of_queries_is_answered_only_so_far() {
        // Found by fuzzing: 496 device-attribute queries made 13 KiB of
        // answers from 1.5 KB.
        let (mut i, _) = run(&b"\x1b[c".repeat(500));
        let reply = i.take_reply();
        assert!(
            reply.len() <= MAX_REPLY && !reply.is_empty(),
            "{}",
            reply.len()
        );
        let (mut i, _) = run(&b"\x1b[6n".repeat(500));
        assert!(i.take_reply().len() <= MAX_REPLY);
    }

    #[test]
    fn control_strings_print_nothing() {
        // OSC with BEL and ST, APC, PM, SOS and an unknown DCS.
        let (_, s) = run(b"a\x1b]4;1;rgb:ff/00/00\x07b\x1b]0;t\x1b\\c\x1b_SyncTERM:C;L\x1b\\d\x1b^pm\x1b\\e\x1bXs\x1b\\f\x1bPq#0\x1b\\g");
        assert_eq!(text(&s, 0), "abcdefg");
        // An ESC that isn't ST ends the string and starts a sequence.
        let (_, s) = run(b"\x1bPjunk\x1b[2Ch");
        assert_eq!(text(&s, 0), "  h");
        // A huge string is skipped without keeping it all.
        let mut big = b"\x1bP".to_vec();
        big.resize(100_000, b'x');
        big.extend_from_slice(b"\x1b\\ok");
        let (i, s) = run(&big);
        assert_eq!(text(&s, 0), "ok");
        assert!(i.string.capacity() <= 2 * MAX_STRING);
    }

    #[test]
    fn cterm_queries_and_colour() {
        let (mut i, s) = run(b"\x1b[c\x1b[<c\x1b[=3n\x1b[?7;33h\x1b[=2n");
        let reply = i.take_reply();
        assert_eq!(
            reply,
            [
                crate::cterm::DA_REPLY,
                crate::cterm::CTDA_REPLY,
                b"\x1b[=3;16;8n",
                b"\x1b[=2;7;25;33n",
            ]
            .concat()
        );
        drop(s);
        let (_, s) = run(
            b"\x1b[1;250;10;10t\x1b[1;255;80;90t\x1b[1;250;10;10t\x1b[0;0;0;170tX\x1b[0;1;2;3;4tY",
        );
        assert_eq!((cell(&s, 0, 0).fg, cell(&s, 0, 0).bg), (1, 4));
        assert_eq!(cell(&s, 0, 1).fg, 1, "5 parameters: not CT24BC");
        // The Amiga answers none of these.
        let mut a = Interpreter::new_amiga(DEFAULT_FG, 0);
        let mut s = Screen::new(80, 25, true);
        a.feed(b"\x1b[c\x1b[<c\x1b[=1n", &mut s);
        assert!(a.take_reply().is_empty());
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
        let (mut i, mut s) = run(b"ONE\r\nTWO\r\nTHREE\x1b[2;1H\x1b[M");
        i.show_held(&mut s); // no tune follows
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

    /// New rows and cells take the current background (CTerm's manual:
    /// LF, `CSI S`, `T`, `L`, `M`, `P` and `@`).
    #[test]
    fn new_lines_take_the_background() {
        // Columns of row `r` that are blue.
        let blue = |s: &Screen, r: usize| -> Vec<usize> {
            let row = &s.rows()[s.top() + r].cells;
            (0..row.len()).filter(|&c| row[c].bg == 4).collect()
        };
        let all: Vec<usize> = (0..80).collect();
        let none: Vec<usize> = Vec::new();
        for (codes, rows) in [
            (&b"\x1b[25;5H\x1b[44m\n"[..], 24..25),
            (b"\x1b[25;5H\x1b[44m\x1b[2S", 23..25),
            (b"\x1b[25;5H\x1b[44m\x1b[3T", 0..3),
            (b"\x1b[5;5H\x1b[44m\x1b[2L", 4..6),
            (b"\x1b[5;5H\x1b[44m\x1b[2M", 23..25),
            (b"\x1b[H\x1b[44m\x1bM", 0..1),
            // In a scroll region, at its own edges.
            (b"\x1b[3;9r\x1b[9H\x1b[44m\n", 8..9),
            (b"\x1b[3;9r\x1b[3H\x1b[44m\x1bM", 2..3),
        ] {
            for fixed in [true, false] {
                let mut s = Screen::new(80, 25, fixed);
                let mut i = Interpreter::new(DEFAULT_FG, 0);
                i.feed(b"\x1b[25Hx\x1b[H", &mut s);
                i.feed(codes, &mut s);
                for r in 0..25 {
                    let want = if rows.contains(&r) { &all } else { &none };
                    assert_eq!(&blue(&s, r), want, "{codes:x?} row {r}");
                }
            }
        }
        let (_, s) = run(b"abcdef\x1b[3G\x1b[44m\x1b[2P");
        assert_eq!(blue(&s, 0), [78, 79]);
        assert_eq!(text(&s, 0).trim_end(), "abef");
        let (_, s) = run(b"abcdef\x1b[3G\x1b[44m\x1b[2@");
        assert_eq!(blue(&s, 0), [2, 3]);
        assert_eq!(text(&s, 0), "ab  cdef");
        // Nothing is written with the default background.
        let (_, s) = run(b"\x1b[25H\n\x1b[2L");
        assert!(s.rows().iter().all(|r| r.cells.is_empty()));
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
