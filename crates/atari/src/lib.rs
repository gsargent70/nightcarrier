#![forbid(unsafe_code)]
//! Atari 8-bit (400/800/XL/XE) machine profile for NightCarrier.
//!
//! Behaviour follows `docs/atari-atascii-spec.md`, written from Atari's
//! published documentation: the ATASCII interpreter (screen editor in
//! graphics mode 0), keyboard, palette and character set.

pub mod atascii;
pub mod colors;
pub mod export;
pub mod font;
pub mod keymap;
pub mod paste;
mod unscii;

use nightcarrier_core::{
    BitmapFont, Cell, ColourRole, Cursor, CursorColour, CursorShape, ExportFormat, Geometry,
    KeyEvent, Machine, NativeFormat, Rgb, Row, Screen,
};

use atascii::Interpreter;
use keymap::KeyState;

/// Text luminance used when an entry says nothing else (white).
pub const DEFAULT_FG: u8 = 0x0E;

pub const COLS: usize = 40;
pub const ROWS: usize = 24;

pub struct Atari {
    interp: Interpreter,
    default_fg: u8,
    background: u8,
    keys: KeyState,
    font: Option<BitmapFont>,
}

impl Default for Atari {
    fn default() -> Self {
        Atari::new()
    }
}

impl Atari {
    pub fn new() -> Self {
        Atari {
            interp: Interpreter::new(DEFAULT_FG),
            default_fg: DEFAULT_FG,
            background: 0,
            keys: KeyState::default(),
            font: None,
        }
    }

    fn text_colour(&self) -> u8 {
        colors::text_colour(self.background, self.default_fg)
    }

    pub fn inverse_typing(&self) -> bool {
        self.keys.inverse
    }
}

impl Machine for Atari {
    fn id(&self) -> &'static str {
        "atari"
    }
    fn name(&self) -> &'static str {
        "Atari 8-bit"
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            cols: COLS,
            rows: ROWS,
        }
    }
    fn palette(&self) -> &[Rgb] {
        &*colors::PALETTE
    }

    fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        self.interp.feed(bytes, screen);
    }

    fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.interp.bell)
    }

    fn key(&mut self, ev: &KeyEvent, _screen: &mut Screen) -> Option<Vec<u8>> {
        keymap::translate(&mut self.keys, ev).map(|b| vec![b])
    }

    fn text_input(&mut self, ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        // Consume all text: characters without an ATASCII form send nothing.
        Some(keymap::translate_text(&self.keys, ch).into_iter().collect())
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "ATASCII",
            file_kind: "ATASCII file",
            extensions: &["ata"],
        }
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Enter", "RETURN (EOL $9B)"),
            ("Backspace", "Back S ($7E)"),
            ("Shift+Backspace / Shift+Delete", "Delete line"),
            ("Delete / Ctrl+Backspace", "Delete character"),
            ("Insert / Shift+Insert", "Insert character / line"),
            ("Tab / Shift+Tab / Ctrl+Tab", "Tab / set tab / clear tab"),
            ("Esc", "ESC"),
            ("Arrows", "Cursor up/down/left/right"),
            ("Home", "Clear screen"),
            ("Ctrl+A … Ctrl+Z", "Control graphics"),
            ("Ctrl+, / Ctrl+. / Ctrl+;", "Heart / diamond / spade"),
            ("F1", "Inverse key (inverse typing on/off)"),
            ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
        ]
    }

    fn telnet_terminal_type(&self) -> &'static str {
        "ATASCII"
    }

    fn encode_paste(&self, text: &str) -> (Vec<u8>, usize) {
        paste::to_atascii(text)
    }

    /// The entry's foreground gives the text *luminance* (graphics mode 0
    /// text takes its hue from the background).
    fn set_default_foreground(&mut self, fg: u8) {
        self.default_fg = fg;
        self.interp.fg = self.text_colour();
    }

    fn set_default_background(&mut self, bg: u8) {
        self.background = bg;
        self.interp.fg = self.text_colour();
    }

    /// Text only takes a luminance (its hue comes from the background), so
    /// the text picker offers the 8 luminances shown in the background's
    /// hue. Backgrounds are the 16 hues × 8 luminances.
    fn colour_choices(&self, role: ColourRole, background: u8) -> Vec<(u8, u8)> {
        match role {
            ColourRole::Text => (0..16u8)
                .step_by(2)
                .map(|lum| (lum, colors::text_colour(background, lum)))
                .collect(),
            ColourRole::Background => (0..8u8)
                .flat_map(|lum| (0..16u8).map(move |hue| hue * 16 + lum * 2))
                .map(|c| (c, c))
                .collect(),
        }
    }

    fn text_display_colour(&self, background: u8, foreground: u8) -> u8 {
        colors::text_colour(background, foreground)
    }

    /// The Atari cursor shows the character under it in inverse video.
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
    fn glyph(&self, cell: &Cell) -> Option<u16> {
        font::glyph_index(cell)
    }
    fn fallback_char(&self, cell: &Cell) -> char {
        export::fallback_char(cell)
    }

    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8> {
        match format {
            ExportFormat::Native => export::to_atascii(rows, COLS),
            ExportFormat::Text => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        self.interp = Interpreter::new(self.text_colour());
        self.keys = KeyState::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_takes_background_hue() {
        let mut a = Atari::new();
        a.set_default_background(0x94);
        a.set_default_foreground(0x0A);
        a.reset();
        assert_eq!(a.cursor().colour, CursorColour::Palette(0x9A));
        let mut s = a.new_screen(false);
        a.feed(b"X", &mut s);
        assert_eq!(s.rows()[0].cells[0].fg, 0x9A);
    }

    #[test]
    fn text_choices_are_luminances_in_the_background_hue() {
        let a = Atari::new();
        let text = a.colour_choices(ColourRole::Text, 0x94);
        assert_eq!(text.len(), 8);
        assert_eq!(text[5], (0x0A, 0x9A));
        let bg = a.colour_choices(ColourRole::Background, 0);
        assert_eq!(bg.len(), 128);
        assert!(bg.iter().all(|&(v, _)| v & 1 == 0));
    }

    #[test]
    fn geometry_is_40_by_24() {
        let a = Atari::new();
        assert_eq!(a.geometry(), Geometry { cols: 40, rows: 24 });
        assert_eq!(a.new_screen(true).height(), 24);
    }
}
