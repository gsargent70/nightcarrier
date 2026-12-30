#![forbid(unsafe_code)]
//! Tandy Color Computer (CoCo) machine profile for NightCarrier: the CoCo 1
//! and 2's 32 × 16 text screen with its block graphics
//! (`docs/coco-spec.md`).

pub mod export;
pub mod font;
pub mod interp;
pub mod keymap;

use nightcarrier_core::{
    BitmapFont, Cell, Cursor, CursorColour, CursorShape, ExportFormat, Geometry, KeyEvent, Machine,
    NativeFormat, Rgb, Row, Screen,
};

use interp::Interpreter;

pub const COLS: usize = 32;
pub const ROWS: usize = 16;

/// Black, the eight block-graphics colours in the video chip's order, and
/// the dark green and dark orange of its text. Approximate: the chip made
/// analogue colours and televisions differed. These are close to MAME's,
/// with darker text so it reads well.
pub const PALETTE: [Rgb; 11] = [
    [0x00, 0x00, 0x00], // black
    [0x30, 0xD2, 0x00], // green
    [0xC1, 0xE5, 0x00], // yellow
    [0x4C, 0x3A, 0xB4], // blue
    [0x9A, 0x32, 0x36], // red
    [0xBF, 0xC8, 0xAD], // buff
    [0x41, 0xAF, 0x71], // cyan
    [0xC8, 0x4E, 0xF0], // magenta
    [0xD4, 0x7F, 0x00], // orange
    [0x00, 0x38, 0x00], // dark green
    [0x40, 0x18, 0x00], // dark orange
];

/// Dark green text on green, as the CoCo starts.
pub const DEFAULT_COLOURS: (u8, u8) = (9, 1);

pub struct Coco {
    interp: Interpreter,
    default_fg: u8,
    lower_case: bool,
    font: Option<BitmapFont>,
}

impl Coco {
    pub fn new() -> Self {
        Coco {
            interp: Interpreter::new(DEFAULT_COLOURS.0),
            default_fg: DEFAULT_COLOURS.0,
            lower_case: false,
            font: None,
        }
    }
}

impl Default for Coco {
    fn default() -> Self {
        Coco::new()
    }
}

impl Machine for Coco {
    fn id(&self) -> &'static str {
        "coco"
    }
    fn name(&self) -> &'static str {
        "Tandy Color Computer"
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

    fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.interp.bell)
    }

    fn key(&mut self, ev: &KeyEvent, _screen: &mut Screen) -> Option<Vec<u8>> {
        keymap::translate(ev).map(|b| vec![b])
    }

    fn text_input(&mut self, ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        Some(keymap::translate_text(ch).into_iter().collect())
    }

    fn charsets(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("inverse", "Lower case as inverse capitals (CoCo 1 and 2)"),
            ("lower", "Real lower case (later CoCo 2)"),
        ]
    }

    fn set_charset(&mut self, id: &str, _font: Option<BitmapFont>) {
        self.lower_case = id == "lower";
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "CoCo text",
            file_kind: "CoCo text file",
            extensions: &["txt"],
        }
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Enter", "ENTER (CR)"),
            ("Backspace / Left", "Left arrow (Ctrl-H)"),
            ("Shift+Left", "SHIFT + left arrow (Ctrl-U)"),
            ("Right / Tab", "Right arrow (Ctrl-I)"),
            ("Down", "Down arrow (Ctrl-J)"),
            ("Up", "Up arrow (sends ^)"),
            ("Esc", "BREAK (Ctrl-C)"),
            ("Home", "CLEAR (Ctrl-L)"),
            ("Ctrl+A … Ctrl+Z", "Control characters"),
            ("Ctrl+[", "Escape"),
            ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
        ]
    }

    fn telnet_terminal_type(&self) -> &'static str {
        "COCO"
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
        (font::WIDTH, font::HEIGHT)
    }
    fn glyph(&self, cell: &Cell) -> Option<u16> {
        font::glyph_index(cell, self.lower_case)
    }
    fn fallback_char(&self, cell: &Cell) -> char {
        export::fallback_char(cell)
    }

    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8> {
        match format {
            ExportFormat::Native => export::to_stream(rows),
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
    fn screen_and_colours() {
        let mut m = Coco::new();
        assert_eq!((m.geometry().cols, m.geometry().rows), (32, 16));
        m.set_default_foreground(8);
        m.reset();
        let mut s = m.new_screen(false);
        m.feed(b"A", &mut s);
        assert_eq!(s.rows()[0].cells[0].fg, 8);
        assert_eq!(m.cursor().colour, CursorColour::Palette(8));
    }

    /// The character set changes how lower case looks, never what's there:
    /// copied text keeps its small letters.
    #[test]
    fn two_kinds_of_lower_case() {
        let mut m = Coco::new();
        let mut s = m.new_screen(false);
        m.feed(b"Aa", &mut s);
        let cells = s.rows()[0].cells.clone();
        let upper = m.glyph(&cells[0]).unwrap();
        assert_eq!(m.glyph(&cells[1]), Some(upper + font::INVERSE));
        m.set_charset("lower", None);
        assert_eq!(m.glyph(&cells[0]), Some(upper));
        assert_eq!(m.glyph(&cells[1]), Some(u16::from(b'a')));
        m.set_charset("", None);
        assert_eq!(m.glyph(&cells[1]), Some(upper + font::INVERSE));
        assert_eq!(m.export(s.rows(), ExportFormat::Text), b"Aa\n");
    }
}
