//! PETSCII stream interpreter.

use nightcarrier_core::{Attrs, Cell, DEFAULT_BG, Screen};

use crate::colors::colour_for_code;
use crate::model::Model;

/// Interpreter state that persists between bytes.
#[derive(Clone, Debug)]
pub struct Interpreter {
    /// The host rang the bell (TERM-12); cleared by the machine's
    /// `take_bell`.
    pub bell: bool,
    pub fg: u8,
    pub reverse: bool,
    /// `true` = lower/upper-case character set.
    pub lower: bool,
    /// Colour codes for colours at or above this are ignored (the VIC-20
    /// has 8 text colours; its C= colour codes do nothing).
    pub text_colours: u8,
    /// The palette index each colour code selects.
    pub code_colours: [u8; 16],
    /// The machine whose screen editor this follows (for the details that
    /// differ between the Plus/4's and the C128's ESC sequences).
    pub model: Model,
    /// The codes that turn flashing on and off (Plus/4 `$82`/`$84`, C128
    /// `$0F`/`$8F`).
    pub flash_codes: Option<(u8, u8)>,
    pub flash: bool,
    /// `$02` / `$82` turn underline on and off (C128).
    pub underline_codes: bool,
    pub underline: bool,
    /// ESC sequences (Plus/4 and C128 screen editors).
    pub esc_codes: bool,
    esc: bool,
    /// ESC A auto-insert: printed characters push the rest of the row right.
    pub auto_insert: bool,
    /// Whether colour codes change the text colour (not on the PET).
    pub colour_codes: bool,
    /// The code that sets or clears a tab stop (PET `$89`, C128 `$18`);
    /// TAB (`$09`) works when there is one.
    pub tab_set: Option<u8>,
    /// The 8032 editor's line codes that don't clash with C64 colour codes
    /// (`$15` delete line, `$16` erase to end, `$19` scroll up).
    pub line_codes: bool,
    /// Tab stops, one bit per column. They survive clearing the screen.
    pub tabs: u128,
}

impl Interpreter {
    /// A fresh session. Starts in the **lower/upper-case** character set,
    /// like CCGMS and other C64 terminal programs: many BBSes never send
    /// `$0E` and assume the terminal is already in that set.
    pub fn new(fg: u8) -> Self {
        Interpreter {
            bell: false,
            fg,
            reverse: false,
            lower: true,
            text_colours: 16,
            code_colours: *Model::C64.code_colours(),
            model: Model::C64,
            flash_codes: None,
            flash: false,
            underline_codes: false,
            underline: false,
            esc_codes: false,
            esc: false,
            auto_insert: false,
            colour_codes: true,
            tab_set: None,
            line_codes: false,
            tabs: 0,
        }
    }

    /// A fresh session for `model`.
    pub fn for_model(model: Model, fg: u8) -> Self {
        Interpreter {
            model,
            text_colours: model.text_colours(),
            code_colours: *model.code_colours(),
            flash_codes: model.flash_codes(),
            underline_codes: model.has_underline(),
            esc_codes: model.has_escape_codes(),
            colour_codes: model.has_colour_codes(),
            tab_set: model.tab_set_code(),
            line_codes: model.has_line_codes(),
            tabs: model.default_tabs(),
            ..Interpreter::new(fg)
        }
    }

    pub fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        for &b in bytes {
            self.byte(b, screen);
        }
        screen.end_batch();
    }

    pub fn byte(&mut self, b: u8, s: &mut Screen) {
        if std::mem::take(&mut self.esc) {
            self.escape(b, s);
            return;
        }
        if self.colour_codes
            && let Some(c) = colour_for_code(b)
        {
            if c < self.text_colours {
                self.fg = self.code_colours[c as usize];
            }
            return;
        }
        if self.editor_code(b, s) {
            return;
        }
        match b {
            0x0D | 0x8D => {
                self.reverse = false;
                self.flash = false;
                self.underline = false;
                s.line_feed();
                s.carriage_return();
            }
            0x11 => s.line_feed(),
            0x91 => s.cursor_up(),
            0x1D => s.cursor_right(),
            0x9D => s.cursor_left(),
            0x12 => self.reverse = true,
            0x92 => self.reverse = false,
            0x13 => s.home(),
            0x93 => s.clear(),
            0x14 => s.delete_back(),
            0x94 => s.insert_blank(),
            0x1B if self.esc_codes => self.esc = true,
            0x07 => self.bell = true,
            0x0E => self.set_charset(true, s),
            0x8E => self.set_charset(false, s),
            _ if b & 0x60 != 0 => {
                let mut attrs = Attrs::NONE;
                attrs.set(Attrs::REVERSE, self.reverse);
                attrs.set(Attrs::ALT_CHARSET, self.lower);
                attrs.set(Attrs::BLINK, self.flash);
                attrs.set(Attrs::UNDERLINE, self.underline);
                if self.auto_insert {
                    s.insert_blank();
                }
                s.put(Cell {
                    code: b as u32,
                    fg: self.fg,
                    bg: DEFAULT_BG,
                    attrs,
                });
            }
            // $08/$09 case lock, $0A, F-key codes, etc.
            _ => {}
        }
    }

    /// Codes particular to one machine's screen editor (observed on the
    /// real ROMs): flash and underline, tabs, the C128's line feed and the
    /// PET 8032's line codes. Returns whether `b` was one of them.
    ///
    /// PETSCII boards are mostly written for the C64 (no board for the
    /// PET's own editor has been found), so the editor codes
    /// that are C64 colour codes there (`$95` insert line, `$96` erase to
    /// start, `$99` scroll down) are left out: they're colour codes, which
    /// the PET ignores. Likewise `$60`–`$7F` print as on the C64 (the PET
    /// editor prints them as `$20`–`$3F`).
    fn editor_code(&mut self, b: u8, s: &mut Screen) -> bool {
        let (row, col) = s.cursor();
        let cols = s.cols();
        match b {
            _ if self.flash_codes.is_some_and(|(on, _)| on == b) => self.flash = true,
            _ if self.flash_codes.is_some_and(|(_, off)| off == b) => self.flash = false,
            0x02 if self.underline_codes => self.underline = true,
            0x82 if self.underline_codes => self.underline = false,
            // Tab: to the next stop right of the cursor, else the last column.
            0x09 if self.tab_set.is_some() => {
                let next = (col + 1..cols).find(|&c| self.tabs >> c & 1 != 0);
                s.goto(row - s.top(), next.unwrap_or(cols - 1));
            }
            _ if self.tab_set == Some(b) && col < 128 => self.tabs ^= 1 << col,
            // The C128's line feed: down a row, keeping the column.
            0x0A if self.model == Model::C128 => s.line_feed(),
            0x15 if self.line_codes => s.delete_line(),
            0x16 if self.line_codes => {
                for c in col..cols {
                    *s.cell_mut(row, c) = Cell::EMPTY;
                }
            }
            0x19 if self.line_codes => s.scroll_region_up(0, s.height() - 1),
            _ => return false,
        }
        true
    }

    /// The Plus/4 and C128 screen editors' ESC sequences (observed on the
    /// real KERNALs). Letters without a visible effect here, the text-window
    /// codes (B, T) and the C128's whole-screen and 40/80 switches (N, R,
    /// X) are consumed and ignored.
    fn escape(&mut self, b: u8, s: &mut Screen) {
        let (row, col) = s.cursor();
        let cols = s.cols();
        match b {
            b'A' => self.auto_insert = true,
            b'C' => self.auto_insert = false,
            b'D' => s.delete_line(),
            b'I' => s.insert_line(),
            b'J' => s.goto(row - s.top(), 0),
            b'K' => {
                // Plus/4: to the last non-blank character of the row; C128:
                // to the column after it.
                let last = s.row(row).and_then(|r| {
                    r.cells
                        .iter()
                        .rposition(|c| !c.is_empty() && !matches!(c.code, 0x20 | 0xA0))
                });
                let to = match self.model {
                    Model::C128 => (last.unwrap_or(0) + 1).min(cols - 1),
                    _ => last.unwrap_or(0),
                };
                s.goto(row - s.top(), to);
            }
            b'N' if self.model == Model::Plus4 => s.clear(),
            // C128: clear from the cursor to the end of the screen.
            b'@' if self.model == Model::C128 => {
                let bottom = s.top() + s.height();
                for r in row..bottom {
                    let from = if r == row { col } else { 0 };
                    for c in from..cols {
                        *s.cell_mut(r, c) = Cell::EMPTY;
                    }
                }
            }
            // C128: default tab stops (every 8 columns) / clear them all.
            b'Y' if self.model == Model::C128 => self.tabs = self.model.default_tabs(),
            b'Z' if self.model == Model::C128 => self.tabs = 0,
            // Reverse off (C128: underline and flash too); insert mode stays.
            b'O' => {
                self.reverse = false;
                if self.model == Model::C128 {
                    self.underline = false;
                    self.flash = false;
                }
            }
            b'P' => {
                for c in 0..=col.min(cols - 1) {
                    *s.cell_mut(row, c) = Cell::EMPTY;
                }
            }
            b'Q' => {
                for c in col..cols {
                    *s.cell_mut(row, c) = Cell::EMPTY;
                }
            }
            b'V' => s.scroll_region_up(0, s.height() - 1),
            b'W' => s.scroll_region_down(0, s.height() - 1),
            _ => {}
        }
    }

    /// Switch character set. Like a real C64 this re-renders everything
    /// currently on screen (the viewport), but not the scrollback history.
    /// The C128's 80-column screen keeps the set per character, so there
    /// only new characters change.
    pub fn set_charset(&mut self, lower: bool, s: &mut Screen) {
        self.lower = lower;
        if self.model.charset_per_cell() {
            return;
        }
        s.for_each_viewport_cell_mut(|c| c.attrs.set(Attrs::ALT_CHARSET, lower));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(bytes: &[u8]) -> (Interpreter, Screen) {
        let mut i = Interpreter::new(15);
        let mut s = Screen::new(40, 25, false);
        i.feed(bytes, &mut s);
        (i, s)
    }

    #[test]
    fn printable_bytes_store_petscii_and_colour() {
        let (_, s) = run(b"\x1cHI");
        let row = &s.rows()[0].cells;
        assert_eq!(row[0].code, b'H' as u32);
        assert_eq!(row[1].fg, 2);
        assert_eq!(s.cursor(), (0, 2));
    }

    #[test]
    fn return_resets_reverse() {
        let (i, s) = run(b"\x12A\rB");
        assert!(s.rows()[0].cells[0].attrs.contains(Attrs::REVERSE));
        assert!(!s.rows()[1].cells[0].attrs.contains(Attrs::REVERSE));
        assert!(!i.reverse);
    }

    #[test]
    fn forty_columns_wrap() {
        let (_, s) = run(&[b'X'; 41]);
        assert_eq!(s.cursor(), (1, 1));
    }

    #[test]
    fn crsr_left_at_col0_goes_up_to_col39() {
        let (_, s) = run(b"\r\x9d");
        assert_eq!(s.cursor(), (0, 39));
    }

    #[test]
    fn clr_keeps_history_with_separator() {
        let (_, s) = run(b"OLD\r\x93NEW");
        assert!(s.rows()[1].separator);
        assert_eq!(s.rows()[0].cells[0].code, b'O' as u32);
        assert_eq!(s.rows()[2].cells[0].code, b'N' as u32);
    }

    #[test]
    fn charset_switch_is_retroactive_on_viewport_only() {
        let mut i = Interpreter::new(1);
        let mut s = Screen::new(40, 2, false);
        // upper-case set first, then "A" scrolls into history
        i.feed(b"\x8eA\rB\rC", &mut s);
        i.feed(b"\x0e", &mut s);
        assert!(!s.rows()[0].cells[0].attrs.contains(Attrs::ALT_CHARSET));
        assert!(s.rows()[1].cells[0].attrs.contains(Attrs::ALT_CHARSET));
        assert!(s.rows()[2].cells[0].attrs.contains(Attrs::ALT_CHARSET));
    }

    #[test]
    fn delete_and_insert() {
        let (_, s) = run(b"ABC\x14\x14X");
        let codes: Vec<_> = s.rows()[0].cells.iter().map(|c| c.code as u8).collect();
        assert_eq!(codes, b"AX");
        let (_, s) = run(b"AB\x9d\x94Z");
        let codes: Vec<_> = s.rows()[0].cells.iter().map(|c| c.code as u8).collect();
        assert_eq!(codes, b"AZB");
    }

    /// Boards that never send `$0E` must still show mixed-case text
    /// (regression: "Get it from…" showed as "|ET IT FROM…" on Boar's Head).
    #[test]
    fn starts_in_lowercase_charset() {
        let (i, s) = run(b"\r\xc7ET IT FROM HERE.");
        assert!(i.lower);
        let row = &s.rows()[1].cells;
        assert!(row[0].attrs.contains(Attrs::ALT_CHARSET));
        assert_eq!(
            crate::export::to_text(&s.rows()[1..2]),
            "Get it from here.\n"
        );
    }

    #[test]
    fn vic20_ignores_the_upper_colour_codes() {
        let mut i = Interpreter::new(6);
        i.text_colours = 8;
        let mut s = Screen::new(22, 23, false);
        i.feed(b"\x1cA\x81B", &mut s);
        assert_eq!(
            s.rows()[0].cells[1].fg,
            2,
            "orange is not a VIC-20 text colour"
        );
    }

    #[test]
    fn plus4_colours_and_flash() {
        let mut i = Interpreter::for_model(crate::model::Model::Plus4, 0x71);
        let mut s = Screen::new(40, 25, false);
        i.feed(b"\x1cA\x82B\x84C\x82D\rE", &mut s);
        let row = &s.rows()[0].cells;
        assert_eq!(row[0].fg, 0x32, "red is TED $32");
        assert!(row[1].attrs.contains(Attrs::BLINK));
        assert!(!row[2].attrs.contains(Attrs::BLINK));
        assert!(row[3].attrs.contains(Attrs::BLINK));
        assert!(
            !s.rows()[1].cells[0].attrs.contains(Attrs::BLINK),
            "RETURN ends flash"
        );
        // On the C64, $82 and $84 do nothing.
        let (_, s) = run(b"\x82A");
        assert!(!s.rows()[0].cells[0].attrs.contains(Attrs::BLINK));
    }

    #[test]
    fn plus4_escape_codes() {
        let run4 = |bytes: &[u8]| {
            let mut i = Interpreter::for_model(crate::model::Model::Plus4, 0x71);
            let mut s = Screen::new(40, 25, true);
            i.feed(bytes, &mut s);
            let text = |r: usize| {
                s.rows().get(r).map_or(String::new(), |row| {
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
            };
            ((0..3).map(text).collect::<Vec<_>>(), s.cursor())
        };
        let base = b"ABCDEFGH\r12345678\rIJKLMNOP\r\x13\x11\x1d\x1d\x1d".to_vec();
        let with = |tail: &[u8]| [base.as_slice(), tail].concat();
        assert_eq!(run4(&with(b"\x1bQZ")).0[1], "123Z");
        assert_eq!(run4(&with(b"\x1bPZ")).0[1], "   Z5678");
        assert_eq!(run4(&with(b"\x1bJZ")).0[1], "Z2345678");
        assert_eq!(run4(&with(b"\x1bKZ")).0[1], "1234567Z");
        assert_eq!(run4(&with(b"\x1bAZ")).0[1], "123Z45678");
        assert_eq!(run4(&with(b"\x1bDZ")).0[1], "ZJKLMNOP");
        assert_eq!(run4(&with(b"\x1bIZ")).0[1..], ["Z", "12345678"]);
        assert_eq!(run4(&with(b"\x1bVZ")).0[..2], ["12345678", "IJKZMNOP"]);
        assert_eq!(run4(&with(b"\x1bWZ")).0[..2], ["", "ABCZEFGH"]);
        assert_eq!(run4(&with(b"\x1bNZ")).0[0], "Z");
        assert_eq!(run4(&with(b"\x1bXZ")).0[1], "123Z5678", "unknown: ignored");
        // The C64 prints the letter after ESC.
        let (_, s) = run(b"\x1bQ");
        assert_eq!(s.rows()[0].cells[0].code, u32::from(b'Q'));
    }

    #[test]
    fn unhandled_controls_are_ignored() {
        let (_, s) = run(b"\x07\x0a\x08\x09\x85A");
        assert_eq!(s.cursor(), (0, 1));
    }

    #[test]
    fn pet_ignores_colour_codes_and_has_tabs() {
        let mut i = Interpreter::for_model(crate::model::Model::Pet, 1);
        let mut s = Screen::new(40, 25, false);
        // Colour codes print nothing; $89 toggles stops; $09 goes to the
        // next stop or the last column.
        i.feed(b"\x1cA\x9fB\x89CD\x89\x13\x09X\x09Y\x09Z", &mut s);
        let row = &s.rows()[0].cells;
        assert_eq!(row[0].fg, 1);
        assert_eq!(row[2].code, b'X' as u32);
        assert_eq!(row[4].code, b'Y' as u32);
        assert_eq!(row[39].code, b'Z' as u32);
        // C64 boards' colour codes $95/$96/$99 and capitals $61–$7A are
        // read as on the C64; the 40-column PET has no line codes.
        i.feed(b"\x93ABCDEF\x9d\x9d\x95\x96\x99\x16\x15\x73", &mut s);
        let codes: Vec<_> = s.viewport_rows()[0].cells[..6]
            .iter()
            .map(|c| c.code)
            .collect();
        assert_eq!(codes, b"ABCDsF".map(u32::from));
    }

    #[test]
    fn pet80_line_codes() {
        let mut i = Interpreter::for_model(crate::model::Model::Pet80, 1);
        let mut s = Screen::new(80, 25, false);
        i.feed(b"AAA\rBBB\rCCC\x91\x15X", &mut s);
        assert_eq!(s.rows()[1].cells[0].code, b'X' as u32, "deleted, col 0");
        assert_eq!(s.rows()[1].cells[1].code, b'C' as u32);
        i.feed(b"\x16", &mut s);
        assert_eq!(s.rows()[1].cells[1].code, 0, "erased to the end");
        i.feed(b"\x19", &mut s);
        assert_eq!(s.rows()[0].cells[0].code, b'X' as u32, "scrolled up");
        i.feed(b"\x95\x99", &mut s);
        assert_eq!(s.rows()[0].cells[0].code, b'X' as u32, "colour codes");
    }
}
