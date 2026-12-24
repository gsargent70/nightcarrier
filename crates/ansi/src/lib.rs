#![forbid(unsafe_code)]
//! ANSI-BBS machine profiles for NightCarrier.
//!
//! - **ANSI / PC:** an 80×25 IBM PC text screen: CP437 characters, the 16
//!   VGA colours, and the ANSI escape sequences BBSes use
//!   (docs/ansi-bbs-spec.md).
//! - **Amiga ANSI:** the same screen with the Amiga console's rules:
//!   Latin-1, 8 pens, Topaz, real bold/italic/underline
//!   (docs/amiga-ansi-spec.md).

pub mod amiga;
pub mod colors;
pub mod cp437;
pub mod cterm;
pub mod export;
pub mod font;
pub mod interp;
pub mod keymap;
pub mod paste;
mod unscii;

use nightcarrier_core::{
    BitmapFont, Cell, ColourRole, Cursor, CursorColour, CursorShape, ExportFormat, Geometry,
    KeyEvent, Machine, NativeFormat, Rgb, Row, Screen,
};

use interp::Interpreter;

pub const COLS: usize = 80;
pub const ROWS: usize = 25;

/// The PC screen sizes an entry can choose (TERM-22): the VGA text modes
/// SyncTERM offers that Synchronet and Mystic boards make use of.
pub const SIZES: [Geometry; 8] = [
    Geometry { cols: 80, rows: 25 },
    Geometry { cols: 80, rows: 30 },
    Geometry { cols: 80, rows: 43 },
    Geometry { cols: 80, rows: 50 },
    Geometry { cols: 80, rows: 60 },
    Geometry {
        cols: 132,
        rows: 25,
    },
    Geometry {
        cols: 132,
        rows: 37,
    },
    Geometry {
        cols: 132,
        rows: 52,
    },
];

pub struct Ansi {
    /// The Amiga flavour instead of the PC one.
    amiga: bool,
    /// Amiga showing IBM PC (CP437) characters, with this styled PC font.
    pc_charset: bool,
    pc_font: Option<BitmapFont>,
    interp: Interpreter,
    default_fg: u8,
    default_bg: u8,
    font: Option<BitmapFont>,
    /// The machine's font followed by every CTerm font in use (TERM-23),
    /// built for `combined_for` (the fonts' generation).
    combined: Option<BitmapFont>,
    combined_for: u64,
    /// The screen size (TERM-22); the Amiga stays 80×25.
    size: Geometry,
}

impl Default for Ansi {
    fn default() -> Self {
        Ansi::new()
    }
}

impl Ansi {
    pub fn new() -> Self {
        Ansi {
            amiga: false,
            pc_charset: false,
            pc_font: None,
            interp: Interpreter::new(colors::DEFAULT_FG, 0),
            default_fg: colors::DEFAULT_FG,
            default_bg: 0,
            font: None,
            combined: None,
            combined_for: 0,
            size: SIZES[0],
        }
    }

    /// The Amiga ANSI profile.
    pub fn amiga() -> Self {
        Ansi {
            amiga: true,
            interp: Interpreter::new_amiga(colors::DEFAULT_FG, 0),
            ..Ansi::new()
        }
    }

    /// Latin-1 text (the Amiga set), as opposed to CP437.
    fn latin1(&self) -> bool {
        self.amiga && !self.pc_charset
    }

    /// Rebuild the drawing font when a board switched to or sent a CTerm
    /// font (TERM-23); just the machine's own font when there are none.
    fn combine_fonts(&mut self) {
        let generation = self.interp.fonts.generation;
        if generation == self.combined_for {
            return;
        }
        self.combined_for = generation;
        let banks = self.interp.fonts.banks();
        self.combined = match &self.font {
            Some(base) if !banks.is_empty() => Some(cterm::combine(base, banks)),
            _ => None,
        };
        if let Some(f) = &self.font {
            self.interp.cell_size = (f.width, f.height);
        }
    }

    /// Colour indices this flavour has (16 VGA colours or 8 Amiga pens).
    fn pens(&self) -> u8 {
        if self.amiga { 8 } else { 16 }
    }
}

impl Machine for Ansi {
    fn id(&self) -> &'static str {
        if self.amiga { "amiga" } else { "ansi" }
    }
    fn name(&self) -> &'static str {
        if self.amiga {
            "Amiga ANSI"
        } else {
            "ANSI / PC"
        }
    }
    fn geometry(&self) -> Geometry {
        self.size
    }
    fn screen_sizes(&self) -> &'static [Geometry] {
        if self.amiga { &[] } else { &SIZES }
    }
    fn set_screen_size(&mut self, size: Geometry) {
        self.size = if self.screen_sizes().contains(&size) {
            size
        } else {
            SIZES[0]
        };
    }
    fn palette(&self) -> &[Rgb] {
        if self.amiga {
            &amiga::PALETTE
        } else {
            &colors::PALETTE
        }
    }

    fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        self.interp.feed(bytes, screen);
        self.combine_fonts();
    }

    fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.interp.bell)
    }

    fn take_reply(&mut self) -> Vec<u8> {
        self.interp.take_reply()
    }

    fn take_music(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.interp.music)
    }

    fn held(&self) -> Option<(u32, usize)> {
        let held = self.interp.held();
        (held > 0).then_some((self.interp.strings_begun, held))
    }

    fn show_held(&mut self, screen: &mut Screen) {
        self.interp.show_held(screen);
        screen.end_batch();
    }

    fn key(&mut self, ev: &KeyEvent, _screen: &mut Screen) -> Option<Vec<u8>> {
        keymap::translate(ev)
    }

    fn charsets(&self) -> &'static [(&'static str, &'static str)] {
        if self.amiga {
            &[("amiga", "Amiga (Latin-1)"), ("pc", "IBM PC (CP437)")]
        } else {
            &[]
        }
    }

    fn set_charset(&mut self, id: &str, font: Option<BitmapFont>) {
        if !self.amiga {
            return;
        }
        self.pc_charset = id == "pc";
        self.interp.pc_charset = self.pc_charset;
        self.pc_font = if self.pc_charset {
            font.map(|f| amiga::with_styles(&f))
        } else {
            None
        };
    }

    fn charset_font_source(&self, id: &str) -> Option<&'static str> {
        (self.amiga && id == "pc").then_some("ansi")
    }

    fn text_input(&mut self, ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        if self.latin1() {
            return Some(amiga::latin1_byte(ch).into_iter().collect());
        }
        Some(keymap::translate_text(ch).into_iter().collect())
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "ANSI",
            file_kind: "ANSI file",
            extensions: &["ans"],
        }
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Enter", "CR"),
            ("Backspace / Delete", "BS ($08) / DEL ($7F)"),
            ("Arrows", "ESC [ A/B/C/D"),
            ("Home / End", "ESC [ H / ESC [ K"),
            ("Page Up / Page Down", "ESC [ V / ESC [ U"),
            ("Insert", "ESC [ @"),
            ("F1–F4", "ESC O P … ESC O S"),
            ("Ctrl+A … Ctrl+Z", "Control codes ($01–$1A)"),
            ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
        ]
    }

    fn telnet_terminal_type(&self) -> &'static str {
        "ANSI"
    }

    fn encode_paste(&self, text: &str) -> (Vec<u8>, usize) {
        if self.latin1() {
            amiga::to_latin1(text)
        } else {
            paste::to_cp437(text)
        }
    }

    fn set_default_foreground(&mut self, fg: u8) {
        self.default_fg = fg % self.pens();
        self.interp.default_fg = self.default_fg;
    }

    fn set_default_background(&mut self, bg: u8) {
        self.default_bg = bg % self.pens();
        self.interp.default_bg = self.default_bg;
    }

    fn colour_choices(&self, _role: ColourRole, _background: u8) -> Vec<(u8, u8)> {
        (0..self.pens()).map(|i| (i, i)).collect()
    }

    fn cursor(&self) -> Cursor {
        Cursor {
            shape: if !self.interp.cursor_visible {
                CursorShape::Hidden
            } else if self.amiga {
                CursorShape::Block // the Amiga console's inverse block
            } else {
                CursorShape::Underline
            },
            colour: CursorColour::Palette(self.interp.fg()),
        }
    }

    fn cell_size(&self) -> (u8, u8) {
        (8, 16)
    }

    fn font(&self) -> Option<&BitmapFont> {
        if self.pc_charset {
            self.pc_font.as_ref()
        } else {
            self.combined.as_ref().or(self.font.as_ref())
        }
    }
    fn set_font(&mut self, font: Option<BitmapFont>) {
        self.font = font;
        self.combined_for = u64::MAX;
        self.combine_fonts();
    }
    fn font_generation(&self) -> u64 {
        self.interp.fonts.generation
    }
    fn set_font_source(&mut self, source: nightcarrier_core::FontSource) {
        if !self.amiga {
            self.interp.fonts.set_source(source);
        }
    }
    fn glyph(&self, cell: &Cell) -> Option<u16> {
        if self.amiga {
            return amiga::glyph_index(cell);
        }
        let g = font::glyph_index(cell)?;
        let bank = (cell.code >> cterm::BANK_SHIFT) as u16 & 0xFF;
        Some(if bank > 0 && self.combined.is_some() {
            bank * 256 + g
        } else {
            g
        })
    }
    fn fallback_char(&self, cell: &Cell) -> char {
        if self.latin1() {
            amiga::cell_char(cell)
        } else {
            export::cell_char(cell)
        }
    }

    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8> {
        match format {
            ExportFormat::Native => export::to_ansi(rows, self.default_fg),
            ExportFormat::Text if self.latin1() => {
                export::to_text_with(rows, amiga::cell_char).into_bytes()
            }
            ExportFormat::Text => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        let mut fonts = std::mem::take(&mut self.interp.fonts);
        fonts.clear();
        self.interp = if self.amiga {
            Interpreter::new_amiga(self.default_fg, self.default_bg)
        } else {
            Interpreter::new(self.default_fg, self.default_bg)
        };
        self.interp.pc_charset = self.pc_charset;
        self.interp.fonts = fonts;
        self.combine_fonts();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cterm_fonts_draw_from_their_bank() {
        let mut m = Ansi::new();
        m.set_font(Some(BitmapFont::new(8, 16, vec![0; 256 * 16])));
        m.set_font_source(std::sync::Arc::new(|n| {
            (n == 36).then(|| BitmapFont::new(8, 8, vec![0xFF; 2048]))
        }));
        let mut s = m.new_screen(false);
        let g0 = m.font_generation();
        m.feed(b"A\x1b[0;36 DA", &mut s);
        assert_ne!(m.font_generation(), g0);
        let font = m.font().unwrap();
        assert_eq!((font.glyph_count(), font.height), (512, 16));
        let row = &s.rows()[0].cells;
        assert_eq!(m.glyph(&row[0]), Some(0x41));
        assert_eq!(m.glyph(&row[1]), Some(256 + 0x41));
        assert_eq!(font.row(256 + 0x41, 15), 0xFF, "scaled to the cell");
        // A new call starts with the machine's own font only.
        m.reset();
        assert_eq!(m.font().unwrap().glyph_count(), 256);
        // The Amiga flavour has no CTerm fonts.
        let mut a = Ansi::amiga();
        a.set_font_source(std::sync::Arc::new(|_| {
            Some(BitmapFont::new(8, 8, vec![0; 2048]))
        }));
        a.feed(b"\x1b[0;36 D", &mut s);
        assert_eq!(a.font_generation(), 0);
    }

    #[test]
    fn screen_sizes() {
        let mut a = Ansi::new();
        assert_eq!(a.geometry(), Geometry { cols: 80, rows: 25 });
        a.set_screen_size(Geometry {
            cols: 132,
            rows: 37,
        });
        assert_eq!(
            a.geometry(),
            Geometry {
                cols: 132,
                rows: 37
            }
        );
        let s = a.new_screen(true);
        assert_eq!((s.cols(), s.height()), (132, 37));
        a.set_screen_size(Geometry {
            cols: 100,
            rows: 100,
        });
        assert_eq!(a.geometry(), SIZES[0], "an unknown size is the usual one");
        let mut amiga = Ansi::amiga();
        assert!(amiga.screen_sizes().is_empty());
        amiga.set_screen_size(Geometry { cols: 80, rows: 50 });
        assert_eq!(amiga.geometry(), SIZES[0]);
    }

    #[test]
    fn amiga_charset_choice() {
        let mut a = Ansi::amiga();
        assert_eq!(a.charsets().len(), 2);
        assert_eq!(a.charset_font_source("pc"), Some("ansi"));
        assert!(Ansi::new().charsets().is_empty());
        let pc = BitmapFont::new(8, 16, vec![0xAA; 256 * 16]);
        a.set_charset("pc", Some(pc));
        assert_eq!(
            a.font().map(BitmapFont::glyph_count),
            Some(2048),
            "styled PC font"
        );
        let cell = Cell {
            code: interp::WRITTEN | 0xC9,
            ..Cell::EMPTY
        };
        assert_eq!(a.fallback_char(&cell), '╔');
        assert_eq!(a.encode_paste("╔é").0, vec![0xC9, 0x82]);
        a.set_charset("", None);
        assert_eq!(a.fallback_char(&cell), 'É');
        assert!(a.font().is_none(), "back to its own (unloaded) font");
    }
}
