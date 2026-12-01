#![forbid(unsafe_code)]
//! VT52-family machine profiles for NightCarrier (`docs/vt52-spec.md`):
//! DEC's VT52, and CP/M machines with ADM-3A / Kaypro codes. Both draw
//! plain ASCII with a PC font (shared with the ANSI / PC profile).

pub mod export;
pub mod interp;
pub mod keymap;

use nightcarrier_core::{
    Attrs, BitmapFont, Cell, Cursor, CursorColour, CursorShape, ExportFormat, Geometry, KeyEvent,
    Machine, NativeFormat, Rgb, Row, Screen,
};

pub use interp::Flavour;
use interp::Interpreter;

pub const COLS: usize = 80;
pub const ROWS: usize = 24;

/// Monitor colours: black, white, green and amber.
pub const PALETTE: [Rgb; 4] = [
    [0x00, 0x00, 0x00],
    [0xF0, 0xF0, 0xF0],
    [0x33, 0xFF, 0x66],
    [0xFF, 0xB0, 0x00],
];

pub struct Vt52 {
    interp: Interpreter,
    default_fg: u8,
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

    fn with(flavour: Flavour) -> Self {
        let fg = default_fg(flavour);
        Vt52 {
            interp: Interpreter::new(flavour, fg),
            default_fg: fg,
            font: None,
        }
    }
}

/// White for the VT52, green for the Kaypro's screen.
pub fn default_fg(flavour: Flavour) -> u8 {
    match flavour {
        Flavour::Dec => 1,
        Flavour::Kaypro => 2,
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
        }
    }
    fn name(&self) -> &'static str {
        match self.interp.flavour {
            Flavour::Dec => "VT52",
            Flavour::Kaypro => "CP/M (ADM-3A / Kaypro)",
        }
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            cols: COLS,
            rows: ROWS,
        }
    }
    fn palette(&self) -> &[Rgb] {
        &PALETTE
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
            Flavour::Dec => "VT52",
            Flavour::Kaypro => "ADM3A",
        }
    }

    fn set_default_foreground(&mut self, fg: u8) {
        self.default_fg = fg;
        self.interp.fg = fg;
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
        (8, 16)
    }
    fn glyph(&self, cell: &Cell) -> Option<u16> {
        if cell.is_empty() {
            return None;
        }
        let code = cell.code as u8;
        Some(u16::from(if cell.attrs.contains(Attrs::ALT_CHARSET) {
            export::graphics_glyph(code)
        } else {
            code
        }))
    }
    fn fallback_char(&self, cell: &Cell) -> char {
        export::fallback_char(cell)
    }

    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8> {
        match format {
            ExportFormat::Native => export::to_stream(rows, self.interp.flavour == Flavour::Dec),
            ExportFormat::Text => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        self.interp = Interpreter::new(self.interp.flavour, self.default_fg);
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
    fn graphics_use_pc_glyphs() {
        let mut v = Vt52::new();
        let mut s = v.new_screen(false);
        v.feed(b"\x1bFa\x1bGa", &mut s);
        let cells = &s.rows()[0].cells;
        assert_eq!(v.glyph(&cells[0]), Some(0xDB));
        assert_eq!(v.glyph(&cells[1]), Some(u16::from(b'a')));
    }
}
