#![forbid(unsafe_code)]
//! VT52-family machine profiles for NightCarrier (`docs/vt52-spec.md`):
//! DEC's VT52 and CP/M machines with ADM-3A / Kaypro codes, which draw
//! plain ASCII with a PC font (shared with the ANSI / PC profile), and the
//! Atari ST and MSX, with their own character sets and colours.

pub mod export;
pub mod interp;
pub mod keymap;
pub mod msx;
mod msx_font;
pub mod st;
mod st_font;

use nightcarrier_core::{
    Attrs, BitmapFont, Cell, Cursor, CursorColour, CursorShape, ExportFormat, Geometry, KeyEvent,
    Machine, NativeFormat, Rgb, Row, Screen,
};

pub use interp::Flavour;
use interp::Interpreter;

pub const COLS: usize = 80;
pub const ROWS: usize = 24;

/// The Atari ST's medium-resolution colours as TOS sets them: white,
/// red, green and black.
pub const ST_PALETTE: [Rgb; 4] = [
    [0xFF, 0xFF, 0xFF],
    [0xFF, 0x00, 0x00],
    [0x00, 0xFF, 0x00],
    [0x00, 0x00, 0x00],
];

/// Monitor colours: black, white, green and amber.
pub const PALETTE: [Rgb; 4] = [
    [0x00, 0x00, 0x00],
    [0xF0, 0xF0, 0xF0],
    [0x33, 0xFF, 0x66],
    [0xFF, 0xB0, 0x00],
];

/// The MSX's 16 colours (the TMS9918's; 0, transparent, shows black).
pub const MSX_PALETTE: [Rgb; 16] = [
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
    [0x21, 0xC8, 0x42],
    [0x5E, 0xDC, 0x78],
    [0x54, 0x55, 0xED],
    [0x7D, 0x76, 0xFC],
    [0xD4, 0x52, 0x4D],
    [0x42, 0xEB, 0xF5],
    [0xFC, 0x55, 0x54],
    [0xFF, 0x79, 0x78],
    [0xD4, 0xC1, 0x54],
    [0xE6, 0xCE, 0x80],
    [0x21, 0xB0, 0x3B],
    [0xC9, 0x5B, 0xBA],
    [0xCC, 0xCC, 0xCC],
    [0xFF, 0xFF, 0xFF],
];

/// The MSX's screen at the start: white text on dark blue.
pub const MSX_COLOURS: (u8, u8) = (15, 4);

pub struct Vt52 {
    cols: usize,
    interp: Interpreter,
    default_fg: u8,
    default_bg: u8,
    font: Option<BitmapFont>,
}

impl Vt52 {
    /// DEC's VT52.
    pub fn new() -> Self {
        Vt52::with(Flavour::Dec)
    }

    /// CP/M: ADM-3A codes with the Kaypro's extras.
    pub fn cpm() -> Self {
        Vt52::with(Flavour::Kaypro)
    }

    /// The Atari ST: 80 × 25 in its own character set, black on white.
    pub fn atari_st() -> Self {
        Vt52::with(Flavour::AtariSt)
    }

    /// An MSX in 40 columns (`SCREEN 0, WIDTH 40`).
    pub fn msx() -> Self {
        Vt52 {
            cols: 40,
            ..Vt52::with(Flavour::Msx)
        }
    }

    /// An MSX2 in 80 columns.
    pub fn msx80() -> Self {
        Vt52::with(Flavour::Msx)
    }

    fn flavour(&self) -> Flavour {
        self.interp.flavour
    }

    fn with(flavour: Flavour) -> Self {
        let fg = default_fg(flavour);
        Vt52 {
            cols: COLS,
            interp: Interpreter::new(flavour, fg),
            default_fg: fg,
            default_bg: 0,
            font: None,
        }
    }
}

/// White for the VT52, green for the Kaypro's screen.
pub fn default_fg(flavour: Flavour) -> u8 {
    match flavour {
        Flavour::Dec => 1,
        Flavour::Kaypro => 2,
        Flavour::AtariSt => 3,
        Flavour::Msx => MSX_COLOURS.0,
    }
}

impl Default for Vt52 {
    fn default() -> Self {
        Vt52::new()
    }
}

impl Machine for Vt52 {
    fn id(&self) -> &'static str {
        match self.interp.flavour {
            Flavour::Dec => "vt52",
            Flavour::Kaypro => "cpm",
            Flavour::AtariSt => "atarist",
            Flavour::Msx if self.cols == 40 => "msx",
            Flavour::Msx => "msx-80",
        }
    }
    fn name(&self) -> &'static str {
        match self.interp.flavour {
            Flavour::Dec => "VT52",
            Flavour::Kaypro => "CP/M (ADM-3A / Kaypro)",
            Flavour::AtariSt => "Atari ST",
            Flavour::Msx if self.cols == 40 => "MSX (40 columns)",
            Flavour::Msx => "MSX (80 columns)",
        }
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            cols: self.cols,
            rows: if self.flavour() == Flavour::AtariSt {
                25
            } else {
                ROWS
            },
        }
    }
    fn palette(&self) -> &[Rgb] {
        match self.flavour() {
            Flavour::AtariSt => &ST_PALETTE,
            Flavour::Msx => &MSX_PALETTE,
            _ => &PALETTE,
        }
    }

    fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        self.interp.feed(bytes, screen);
    }

    fn take_reply(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.interp.reply)
    }

    fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.interp.bell)
    }

    fn key(&mut self, ev: &KeyEvent, _screen: &mut Screen) -> Option<Vec<u8>> {
        keymap::translate(self.interp.flavour, ev)
    }

    fn text_input(&mut self, ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        Some(keymap::translate_text(ch).into_iter().collect())
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "Text",
            file_kind: "Text file",
            extensions: &["txt"],
        }
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        match self.interp.flavour {
            Flavour::Dec => &[
                ("Enter", "RETURN (CR)"),
                ("Arrows", "ESC A / B / C / D"),
                ("Backspace / Delete", "BS / DEL"),
                ("Esc / Tab", "ESC / TAB"),
                ("Ctrl+A … Ctrl+Z", "Control characters"),
                ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
            ],
            Flavour::Msx => &[
                ("Enter", "RETURN (CR)"),
                ("Arrows", "MSX cursor keys ($1C–$1F)"),
                ("Backspace / Delete", "BS / DEL"),
                ("Esc / Tab", "ESC / TAB"),
                ("Ctrl+A … Ctrl+Z", "Control characters"),
                ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
            ],
            Flavour::AtariSt => &[
                ("Enter", "RETURN (CR)"),
                ("Arrows", "ESC A / B / C / D"),
                ("Backspace / Delete", "BACKSPACE / DELETE"),
                ("Esc / Tab", "ESC / TAB"),
                ("Ctrl+A … Ctrl+Z", "Control characters"),
                ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
            ],
            Flavour::Kaypro => &[
                ("Enter", "RETURN (CR)"),
                ("Arrows", "Ctrl-K / Ctrl-J / Ctrl-H / Ctrl-L (ADM-3A)"),
                ("Backspace / Delete", "BS / DEL"),
                ("Esc / Tab", "ESC / TAB"),
                ("Ctrl+A … Ctrl+Z", "Control characters (WordStar keys)"),
                ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
            ],
        }
    }

    fn telnet_terminal_type(&self) -> &'static str {
        match self.interp.flavour {
            Flavour::Dec | Flavour::AtariSt => "VT52",
            Flavour::Kaypro => "ADM3A",
            Flavour::Msx => "MSX",
        }
    }

    fn set_default_foreground(&mut self, fg: u8) {
        self.default_fg = fg;
        self.interp.fg = fg;
    }

    fn set_default_background(&mut self, bg: u8) {
        if matches!(self.flavour(), Flavour::AtariSt | Flavour::Msx) {
            self.default_bg = bg;
            self.interp.bg = bg;
        }
    }

    fn cursor(&self) -> Cursor {
        Cursor {
            shape: if self.interp.cursor_visible {
                CursorShape::Block
            } else {
                CursorShape::Hidden
            },
            colour: CursorColour::Palette(self.interp.fg),
        }
    }

    fn font(&self) -> Option<&BitmapFont> {
        self.font.as_ref()
    }
    fn set_font(&mut self, font: Option<BitmapFont>) {
        self.font = font;
    }
    fn cell_size(&self) -> (u8, u8) {
        if self.flavour() == Flavour::Msx {
            (6, 8)
        } else {
            (8, 16)
        }
    }
    fn glyph(&self, cell: &Cell) -> Option<u16> {
        if cell.is_empty() {
            return None;
        }
        let code = cell.code as u8;
        Some(u16::from(
            if matches!(self.flavour(), Flavour::AtariSt | Flavour::Msx) {
                code
            } else if cell.attrs.contains(Attrs::ALT_CHARSET) {
                export::graphics_glyph(code)
            } else {
                code
            },
        ))
    }
    fn fallback_char(&self, cell: &Cell) -> char {
        if self.flavour() == Flavour::AtariSt {
            export::st_char(cell)
        } else if self.flavour() == Flavour::Msx {
            export::msx_char(cell)
        } else {
            export::fallback_char(cell)
        }
    }

    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8> {
        match (format, self.flavour()) {
            (ExportFormat::Native, Flavour::AtariSt) => {
                export::st_stream(rows, self.default_fg, self.default_bg)
            }
            (ExportFormat::Native, Flavour::Msx) => export::msx_stream(rows),
            (ExportFormat::Native, f) => export::to_stream(rows, f == Flavour::Dec),
            (ExportFormat::Text, Flavour::AtariSt) => export::st_text(rows).into_bytes(),
            (ExportFormat::Text, Flavour::Msx) => export::msx_text(rows).into_bytes(),
            (ExportFormat::Text, _) => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        self.interp = Interpreter::new(self.flavour(), self.default_fg);
        self.interp.bg = self.default_bg;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_profiles() {
        let v = Vt52::new();
        assert_eq!(
            (v.id(), v.geometry().cols, v.geometry().rows),
            ("vt52", 80, 24)
        );
        let c = Vt52::cpm();
        assert_eq!((c.id(), c.telnet_terminal_type()), ("cpm", "ADM3A"));
    }

    #[test]
    fn identify_is_answered_and_the_cursor_can_hide() {
        let mut v = Vt52::new();
        let mut s = v.new_screen(false);
        v.feed(b"\x1bZ", &mut s);
        assert_eq!(v.take_reply(), b"\x1b/K");
        let mut c = Vt52::cpm();
        let mut s = c.new_screen(false);
        c.feed(b"\x1bC4", &mut s);
        assert_eq!(c.cursor().shape, CursorShape::Hidden);
    }

    #[test]
    fn atari_st_profile() {
        let mut st = Vt52::atari_st();
        assert_eq!(
            (st.id(), st.geometry().rows, st.palette().len()),
            ("atarist", 25, 4)
        );
        let mut s = st.new_screen(false);
        st.feed(b"\x1bb1\xb0\x9e", &mut s);
        let cells = &s.rows()[0].cells;
        assert_eq!(
            (st.glyph(&cells[0]), st.fallback_char(&cells[0])),
            (Some(0xB0), 'ã')
        );
        assert_eq!(st.fallback_char(&cells[1]), 'ß');
        assert_eq!(cells[0].fg, 1);
        let rows = s.viewport_rows();
        assert_eq!(st.export(&rows[..1], ExportFormat::Text), "ãß\n".as_bytes());
        // The native copy redraws the same cells.
        let stream = st.export(&rows[..1], ExportFormat::Native);
        let mut again = Vt52::atari_st();
        let mut s2 = again.new_screen(false);
        again.feed(&stream, &mut s2);
        assert_eq!(s2.viewport_rows()[0], rows[0]);
    }

    #[test]
    fn msx_profiles() {
        let m = Vt52::msx();
        assert_eq!(
            (m.id(), m.geometry().cols, m.geometry().rows),
            ("msx", 40, 24)
        );
        let mut m = Vt52::msx80();
        assert_eq!(
            (m.id(), m.palette().len(), m.cell_size()),
            ("msx-80", 16, (6, 8))
        );
        let mut s = m.new_screen(false);
        m.feed(b"\x01\x58ok\xe0", &mut s);
        let rows = s.viewport_rows();
        assert_eq!(
            m.export(&rows[..1], ExportFormat::Text),
            "┌okα\n".as_bytes()
        );
        let stream = m.export(&rows[..1], ExportFormat::Native);
        assert_eq!(stream, b"\x01\x58ok\xe0");
    }

    #[test]
    fn graphics_use_pc_glyphs() {
        let mut v = Vt52::new();
        let mut s = v.new_screen(false);
        v.feed(b"\x1bFa\x1bGa", &mut s);
        let cells = &s.rows()[0].cells;
        assert_eq!(v.glyph(&cells[0]), Some(0xDB));
        assert_eq!(v.glyph(&cells[1]), Some(u16::from(b'a')));
    }
}
