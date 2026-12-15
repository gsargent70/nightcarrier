#![forbid(unsafe_code)]
//! Commodore 64 machine profile for NightCarrier, and the other Commodore
//! machines that share its PETSCII interpreter (see [`model::Model`]).

pub mod chargen;
pub mod colors;
pub mod export;
pub mod keymap;
pub mod model;
pub mod paste;
pub mod petscii;
mod unscii;

use nightcarrier_core::{
    Attrs, BitmapFont, Cell, ColourRole, Cursor, CursorColour, CursorShape, ExportFormat, Geometry,
    KeyEvent, Machine, NativeFormat, Rgb, Row, Screen,
};

use keymap::{KeyResult, KeyState, Keymap};
pub use model::Model;
use petscii::Interpreter;

/// The cursor's fixed colour.
pub const CURSOR_RGB: Rgb = [0xBB, 0x99, 0xFF];

/// Default foreground colour (light grey).
pub const DEFAULT_FG: u8 = 15;

pub struct C64 {
    model: Model,
    interp: Interpreter,
    default_fg: u8,
    keymap: Keymap,
    keys: KeyState,
    font: Option<BitmapFont>,
}

impl Default for C64 {
    fn default() -> Self {
        C64::new()
    }
}

impl C64 {
    pub fn new() -> Self {
        C64::with_model(Model::C64)
    }

    /// A VIC-20 (white text until an entry says otherwise).
    pub fn vic20() -> Self {
        let mut m = C64::with_model(Model::Vic20);
        m.set_default_foreground(1);
        m
    }

    /// A Plus/4 (white text until an entry says otherwise).
    pub fn plus4() -> Self {
        let mut m = C64::with_model(Model::Plus4);
        m.set_default_foreground(0x71);
        m
    }

    /// A 40-column PET (green phosphor until an entry says otherwise).
    pub fn pet() -> Self {
        C64::with_model(Model::Pet)
    }

    /// A C128 on its 80-column screen (white text until an entry says
    /// otherwise).
    pub fn c128() -> Self {
        C64::with_model(Model::C128)
    }

    /// An 80-column PET 8032.
    pub fn pet80() -> Self {
        C64::with_model(Model::Pet80)
    }

    pub fn with_model(model: Model) -> Self {
        let interp = Interpreter::for_model(model, model.text_colour(DEFAULT_FG));
        C64 {
            model,
            interp,
            default_fg: model.text_colour(DEFAULT_FG),
            keymap: Keymap::Positional,
            keys: KeyState::default(),
            font: None,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    pub fn keymap(&self) -> Keymap {
        self.keymap
    }

    pub fn interpreter(&self) -> &Interpreter {
        &self.interp
    }
}

impl Machine for C64 {
    fn id(&self) -> &'static str {
        self.model.id()
    }
    fn name(&self) -> &'static str {
        self.model.name()
    }
    fn geometry(&self) -> Geometry {
        let (cols, rows) = self.model.size();
        Geometry { cols, rows }
    }
    fn palette(&self) -> &[Rgb] {
        self.model.palette()
    }

    fn feed(&mut self, bytes: &[u8], screen: &mut Screen) {
        self.interp.feed(bytes, screen);
    }

    fn display_setup(&self) -> Vec<u8> {
        vec![if self.interp.lower { 0x0E } else { 0x8E }]
    }

    fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.interp.bell)
    }

    fn key(&mut self, ev: &KeyEvent, screen: &mut Screen) -> Option<Vec<u8>> {
        match keymap::translate(self.keymap, &mut self.keys, ev) {
            KeyResult::Send(b) => Some(vec![b]),
            KeyResult::ToggleCharset => {
                let lower = !self.interp.lower;
                self.interp.set_charset(lower, screen);
                None
            }
            KeyResult::Nothing => None,
        }
    }

    fn text_input(&mut self, ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        keymap::translate_text(self.keymap, &self.keys, ch).map(|b| b.into_iter().collect())
    }

    fn keymaps(&self) -> &'static [&'static str] {
        &["Positional", "Hybrid"]
    }
    fn set_keymap(&mut self, index: usize) {
        self.keymap = if index == 1 {
            Keymap::Hybrid
        } else {
            Keymap::Positional
        };
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "PETSCII",
            file_kind: "SEQ file",
            extensions: &["seq"],
        }
    }

    fn punter_transfers(&self) -> bool {
        true
    }

    fn download_name(&self) -> &'static str {
        "download.prg"
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Shift", "SHIFT"),
            ("Left Ctrl", "C= (Commodore key)"),
            ("Tab (hold)", "CTRL"),
            ("Ctrl+Shift", "SHIFT+C=: switch character set"),
            ("Esc", "RUN/STOP"),
            ("Home", "CLR/HOME"),
            ("F1–F8", "F1–F8 (F2/F4/F6/F8 are shifted)"),
            ("Ctrl+C / Ctrl+V / Ctrl+X", "C= graphics (not copy/paste)"),
            ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
        ]
    }

    fn telnet_terminal_type(&self) -> &'static str {
        "PETSCII"
    }

    fn encode_paste(&self, text: &str) -> (Vec<u8>, usize) {
        paste::to_petscii(text, self.interp.lower)
    }

    fn set_default_foreground(&mut self, fg: u8) {
        self.default_fg = self.model.text_colour(fg);
        self.interp.fg = self.default_fg;
    }

    /// Text offers the colours the colour codes select (VIC-20: the first
    /// 8). Backgrounds: the 16 colours, or on the Plus/4 the 121 TED
    /// colours (16 hues × 8 luminances, with one black). The PET is
    /// monochrome: green, white or amber text on black.
    fn colour_choices(&self, role: ColourRole, _background: u8) -> Vec<(u8, u8)> {
        match (role, self.model) {
            (ColourRole::Text, Model::Pet | Model::Pet80) => (1..=3).map(|c| (c, c)).collect(),
            (ColourRole::Background, Model::Pet | Model::Pet80) => vec![(0, 0)],
            (ColourRole::Text, m) => m.code_colours()[..m.text_colours() as usize]
                .iter()
                .map(|&c| (c, c))
                .collect(),
            (ColourRole::Background, Model::Plus4) => (0..8u8)
                .flat_map(|lum| (0..16u8).map(move |hue| lum * 16 + hue))
                .filter(|&c| c == 0 || c & 15 != 0)
                .map(|c| (c, c))
                .collect(),
            (ColourRole::Background, _) => (0..16).map(|i| (i, i)).collect(),
        }
    }

    /// The C64 cursor is a lower-quarter bar in a fixed light purple
    /// (`#BB99FF`), whatever the text colour.
    /// The other machines show their own cursor: the cell in reverse video.
    fn cursor(&self) -> Cursor {
        match self.model {
            Model::C64 => Cursor {
                shape: CursorShape::Underline,
                colour: CursorColour::Rgb(CURSOR_RGB),
            },
            Model::Vic20 | Model::Plus4 | Model::Pet | Model::Pet80 | Model::C128 => Cursor {
                shape: CursorShape::Block,
                colour: CursorColour::Palette(self.interp.fg),
            },
        }
    }

    fn font(&self) -> Option<&BitmapFont> {
        self.font.as_ref()
    }
    fn set_font(&mut self, font: Option<BitmapFont>) {
        self.font = font;
    }
    fn glyph(&self, cell: &Cell) -> Option<u16> {
        chargen::glyph_index(cell)
    }
    fn fallback_char(&self, cell: &Cell) -> char {
        export::fallback_char(cell)
    }

    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8> {
        match format {
            ExportFormat::Native => export::to_petscii(rows, self.model),
            ExportFormat::Text => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        self.interp = Interpreter::for_model(self.model, self.default_fg);
        self.keys = KeyState::default();
    }
}

/// Is this cell drawn in reverse video?
pub fn is_reverse(cell: &Cell) -> bool {
    cell.attrs.contains(Attrs::REVERSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vic20_profile() {
        let mut v = C64::vic20();
        assert_eq!(v.id(), "vic20");
        assert_eq!(v.geometry(), Geometry { cols: 22, rows: 23 });
        assert_eq!(v.palette().len(), 16);
        assert_eq!(v.colour_choices(ColourRole::Text, 1).len(), 8);
        assert_eq!(v.colour_choices(ColourRole::Background, 1).len(), 16);
        v.set_default_foreground(14);
        v.reset();
        let mut s = v.new_screen(false);
        v.feed(&[b'X'; 23], &mut s);
        assert_eq!(s.cursor(), (1, 1), "22 columns wrap");
        assert_eq!(s.rows()[0].cells[0].fg, 6, "text colour folds into 0–7");
        assert_eq!(v.cursor().shape, CursorShape::Block);
    }

    #[test]
    fn plus4_profile() {
        let mut p = C64::plus4();
        assert_eq!(
            (p.id(), p.geometry().cols, p.palette().len()),
            ("plus4", 40, 128)
        );
        let text = p.colour_choices(ColourRole::Text, 0);
        assert_eq!(text.len(), 16);
        assert_eq!(text[2], (0x32, 0x32));
        assert_eq!(p.colour_choices(ColourRole::Background, 0).len(), 121);
        let mut s = p.new_screen(false);
        p.feed(b"A\x9e\x82B", &mut s);
        assert_eq!(s.rows()[0].cells[0].fg, 0x71);
        assert_eq!(s.rows()[0].cells[1].fg, 0x77);
        // Export reproduces colours and flash.
        let bytes = p.export(&s.viewport_rows(), ExportFormat::Native);
        let mut again = p.new_screen(false);
        p.reset();
        p.feed(&bytes, &mut again);
        assert_eq!(s.viewport_rows(), again.viewport_rows());
    }

    #[test]
    fn pet_profiles() {
        let mut p = C64::pet();
        assert_eq!(
            (p.id(), p.geometry().cols, p.palette().len()),
            ("pet", 40, 4)
        );
        assert_eq!(p.colour_choices(ColourRole::Text, 0).len(), 3);
        assert_eq!(p.colour_choices(ColourRole::Background, 0), vec![(0, 0)]);
        p.set_default_foreground(3);
        p.reset();
        let mut s = p.new_screen(false);
        p.feed(b"A\x1cB", &mut s);
        assert_eq!(s.rows()[0].cells[1].fg, 3, "amber; colour codes ignored");
        let bytes = p.export(&s.viewport_rows(), ExportFormat::Native);
        assert!(!bytes.contains(&0x1C), "no colour codes in export");
        let w = C64::pet80();
        assert_eq!((w.id(), w.geometry().cols), ("pet80", 80));
    }

    #[test]
    fn c128_profile() {
        let mut m = C64::c128();
        assert_eq!(
            (m.id(), m.geometry().cols, m.palette().len()),
            ("c128", 80, 16)
        );
        assert_eq!(m.colour_choices(ColourRole::Text, 0)[2], (8, 8), "red");
        let mut s = m.new_screen(false);
        m.feed(b"\x8e\x1cA\x02B\x0fC\x82\x8fD\x0eE", &mut s);
        let row = &s.rows()[0].cells;
        assert_eq!(row[0].fg, 8);
        assert!(row[1].attrs.contains(Attrs::UNDERLINE));
        assert!(row[2].attrs.contains(Attrs::BLINK) && row[2].attrs.contains(Attrs::UNDERLINE));
        assert!(!row[3].attrs.contains(Attrs::BLINK) && !row[3].attrs.contains(Attrs::UNDERLINE));
        // The character set is per cell: only E is in the lower-case set.
        assert!(!row[3].attrs.contains(Attrs::ALT_CHARSET));
        assert!(row[4].attrs.contains(Attrs::ALT_CHARSET));
        let bytes = m.export(&s.viewport_rows(), ExportFormat::Native);
        let mut again = m.new_screen(false);
        m.reset();
        m.feed(&bytes, &mut again);
        assert_eq!(s.viewport_rows(), again.viewport_rows());
    }

    #[test]
    fn c64_is_unchanged() {
        let c = C64::new();
        assert_eq!((c.id(), c.geometry().cols), ("c64", 40));
        assert_eq!(c.colour_choices(ColourRole::Text, 0).len(), 16);
    }
}
