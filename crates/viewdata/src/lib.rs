#![forbid(unsafe_code)]
//! Viewdata / Videotex machine profile for NightCarrier: Prestel-style
//! 40×24 teletext pages with mosaic graphics, as served by Viewdata BBSes.
//!
//! Behaviour follows `docs/viewdata-spec.md`. The font is built in: the
//! SAA5050 character set from Bedstead (CC0), with character rounding.

pub mod export;
pub mod font;
pub mod keymap;
pub mod page;
pub mod saa5050;

use nightcarrier_core::{
    BitmapFont, Cell, ColourRole, Cursor, CursorColour, CursorShape, ExportFormat, Geometry,
    KeyEvent, Machine, NativeFormat, Rgb, Row, Screen,
};

use keymap::Action;
use page::{COLS, Page, ROWS};

/// The teletext colours: black, red, green, yellow, blue, magenta, cyan,
/// white.
pub const PALETTE: [Rgb; 8] = [
    [0x00, 0x00, 0x00],
    [0xFF, 0x00, 0x00],
    [0x00, 0xFF, 0x00],
    [0xFF, 0xFF, 0x00],
    [0x00, 0x00, 0xFF],
    [0xFF, 0x00, 0xFF],
    [0x00, 0xFF, 0xFF],
    [0xFF, 0xFF, 0xFF],
];

pub struct Viewdata {
    page: Page,
    font: Option<BitmapFont>,
}

impl Default for Viewdata {
    fn default() -> Self {
        Viewdata::new()
    }
}

impl Viewdata {
    pub fn new() -> Self {
        Viewdata {
            page: Page::default(),
            font: None,
        }
    }

    pub fn reveal(&self) -> bool {
        self.page.reveal
    }
}

impl Machine for Viewdata {
    fn id(&self) -> &'static str {
        "viewdata"
    }
    fn name(&self) -> &'static str {
        "Viewdata"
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
        self.page.feed(bytes, screen);
    }

    fn key(&mut self, ev: &KeyEvent, screen: &mut Screen) -> Option<Vec<u8>> {
        match keymap::translate(ev)? {
            Action::Send(b) => Some(b),
            Action::Reveal => {
                self.page.reveal = !self.page.reveal;
                self.page.feed(&[], screen);
                Some(Vec::new())
            }
        }
    }

    fn text_input(&mut self, ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        Some(keymap::translate_text(ch).into_iter().collect())
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "Viewdata",
            file_kind: "Viewdata frame",
            extensions: &["vdt", "bin"],
        }
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Enter or #", "# (sent as $5F)"),
            ("*", "*"),
            ("£", "£ ($23)"),
            ("Backspace / Arrows", "Cursor left / right / down / up"),
            ("F1", "Reveal concealed text on/off"),
            ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
        ]
    }

    fn telnet_terminal_type(&self) -> &'static str {
        "VIEWDATA"
    }

    /// Paste like typing: `#` and line ends become 0x5F, `£` becomes 0x23.
    fn encode_paste(&self, text: &str) -> (Vec<u8>, usize) {
        let mut out = Vec::with_capacity(text.len());
        let mut skipped = 0;
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\r' | '\n' => {
                    if ch == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    out.push(keymap::HASH);
                }
                _ => match keymap::translate_text(ch) {
                    Some(b) => out.push(b),
                    None => skipped += 1,
                },
            }
        }
        (out, skipped)
    }

    fn colour_choices(&self, _role: ColourRole, _background: u8) -> Vec<(u8, u8)> {
        (0..8).map(|i| (i, i)).collect()
    }

    /// A white block, shown only while the service has turned it on.
    fn cursor(&self) -> Cursor {
        Cursor {
            shape: if self.page.cursor_on() {
                CursorShape::Block
            } else {
                CursorShape::Hidden
            },
            colour: CursorColour::Palette(7),
        }
    }

    fn cell_size(&self) -> (u8, u8) {
        (font::WIDTH as u8, font::HEIGHT as u8)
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
            ExportFormat::Native => export::to_viewdata(rows),
            ExportFormat::Text => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        self.page = Page::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::{Key, Mods};

    #[test]
    fn reveal_key_redraws() {
        let mut v = Viewdata::new();
        let mut s = v.new_screen(true);
        v.feed(b"\x1bXsecret", &mut s);
        assert_eq!(export::to_text(&s.viewport_rows()).lines().next(), Some(""));
        let sent = v.key(&KeyEvent::down(Key::F(1), Mods::default()), &mut s);
        assert_eq!(sent, Some(Vec::new()));
        assert_eq!(
            export::to_text(&s.viewport_rows()).lines().next(),
            Some(" secret")
        );
    }

    #[test]
    fn cursor_follows_the_service() {
        let mut v = Viewdata::new();
        let mut s = v.new_screen(true);
        assert_eq!(v.cursor().shape, CursorShape::Hidden);
        v.feed(b"\x11", &mut s);
        assert_eq!(v.cursor().shape, CursorShape::Block);
    }

    #[test]
    fn paste_uses_hash_for_line_ends() {
        let v = Viewdata::new();
        assert_eq!(v.encode_paste("a#b\r\nc£é"), (b"a_b_c#".to_vec(), 1));
    }
}
