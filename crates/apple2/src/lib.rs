#![forbid(unsafe_code)]
//! Apple II machine profile for NightCarrier.
//!
//! Behaviour follows `docs/apple2-spec.md`, written from Apple's published
//! documentation: the IIe / IIc 80-column firmware's text output (inverse
//! video and MouseText), the keyboard and the video ROM.

pub mod export;
pub mod firmware;
pub mod font;
pub mod keymap;
mod unscii;

use nightcarrier_core::{
    BitmapFont, Cell, Cursor, CursorColour, CursorShape, ExportFormat, Geometry, KeyEvent, Machine,
    NativeFormat, Rgb, Row, Screen,
};

use firmware::Interpreter;

pub const ROWS: usize = 24;

/// Monitor colours: black, white, green and amber.
pub const PALETTE: [Rgb; 4] = [
    [0x00, 0x00, 0x00],
    [0xFF, 0xFF, 0xFF],
    [0x33, 0xFF, 0x66],
    [0xFF, 0xB0, 0x00],
];

/// Green text, as on Apple's own monochrome monitors.
pub const DEFAULT_FG: u8 = 2;

pub struct Apple2 {
    cols: usize,
    interp: Interpreter,
    default_fg: u8,
    font: Option<BitmapFont>,
}

impl Apple2 {
    /// 40 columns.
    pub fn new() -> Self {
        Apple2::with_columns(40)
    }

    /// 80 columns (a IIe with an 80-column card, a IIc or a IIgs).
    pub fn columns80() -> Self {
        Apple2::with_columns(80)
    }

    fn with_columns(cols: usize) -> Self {
        Apple2 {
            cols,
            interp: Interpreter::new(DEFAULT_FG),
            default_fg: DEFAULT_FG,
            font: None,
        }
    }
}

impl Default for Apple2 {
    fn default() -> Self {
        Apple2::new()
    }
}

impl Machine for Apple2 {
    fn id(&self) -> &'static str {
        if self.cols == 80 {
            "apple2-80"
        } else {
            "apple2"
        }
    }
    fn name(&self) -> &'static str {
        if self.cols == 80 {
            "Apple II (80 columns)"
        } else {
            "Apple II (40 columns)"
        }
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            cols: self.cols,
            rows: ROWS,
        }
    }
    fn palette(&self) -> &[Rgb] {
        &PALETTE
    }

    fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        self.interp.feed(bytes, screen);
    }

    fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.interp.bell)
    }

    fn key(&mut self, ev: &KeyEvent, _screen: &mut Screen) -> Option<Vec<u8>> {
        keymap::translate(ev).map(|b| vec![b])
    }

    fn text_input(&mut self, ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        Some(keymap::translate_text(ch).into_iter().collect())
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "Apple II text",
            file_kind: "Apple II text file",
            extensions: &["txt"],
        }
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Enter", "RETURN (CR)"),
            ("Backspace / Left", "Ctrl-H (left arrow)"),
            ("Right", "Ctrl-U (right arrow)"),
            ("Up / Down", "Ctrl-K / Ctrl-J (IIe arrows)"),
            ("Delete", "DELETE ($7F)"),
            ("Esc / Tab", "ESC / TAB"),
            ("Ctrl+A … Ctrl+Z", "Control characters"),
            ("Ctrl+[ \\ ] 6 -", "Ctrl-[ \\ ] ^ _"),
            ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
        ]
    }

    fn telnet_terminal_type(&self) -> &'static str {
        if self.cols == 80 { "APPLE2E" } else { "APPLE2" }
    }

    fn set_default_foreground(&mut self, fg: u8) {
        self.default_fg = fg;
        self.interp.fg = fg;
    }

    fn cursor(&self) -> Cursor {
        Cursor {
            shape: CursorShape::Block,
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
        (7, 8)
    }
    fn glyph(&self, cell: &Cell) -> Option<u16> {
        font::glyph_index(cell)
    }
    fn fallback_char(&self, cell: &Cell) -> char {
        export::fallback_char(cell)
    }

    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8> {
        match format {
            ExportFormat::Native => export::to_stream(rows, self.cols),
            ExportFormat::Text => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        self.interp = Interpreter::new(self.default_fg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_widths() {
        let a = Apple2::new();
        assert_eq!((a.id(), a.geometry().cols), ("apple2", 40));
        let b = Apple2::columns80();
        assert_eq!((b.id(), b.geometry().cols), ("apple2-80", 80));
        assert_eq!(b.new_screen(true).height(), 24);
    }

    #[test]
    fn text_takes_the_entry_colour() {
        let mut a = Apple2::new();
        a.set_default_foreground(3);
        a.reset();
        let mut s = a.new_screen(false);
        a.feed(b"A", &mut s);
        assert_eq!(s.rows()[0].cells[0].fg, 3);
        assert_eq!(a.cursor().colour, CursorColour::Palette(3));
    }
}
