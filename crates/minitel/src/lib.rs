#![forbid(unsafe_code)]
//! Minitel machine profile for NightCarrier: the French Télétel
//! terminal, 40×25 pages with mosaics, four sizes of text and eight
//! colours, as the services running today still send.
//!
//! Behaviour follows `docs/minitel-spec.md`. The font is built in.

pub mod export;
pub mod font;
pub mod keymap;
pub mod page;
pub mod protocol;

use nightcarrier_core::{
    BitmapFont, Cell, Cursor, CursorColour, CursorShape, ExportFormat, Geometry, KeyEvent, Machine,
    NativeFormat, Rgb, Row, Screen,
};
use nightcarrier_viewdata::PALETTE;

use page::{COLS, Page, ROWS};
use protocol::Link;

#[derive(Default)]
pub struct Minitel {
    page: Page,
    font: Option<BitmapFont>,
}

impl Minitel {
    pub fn new() -> Self {
        Minitel::default()
    }

    /// What a key press sends: nothing while the service has the keyboard
    /// locked, and shown here too when it asked for local echo.
    fn typed(&mut self, bytes: Vec<u8>, screen: &mut Screen) -> Vec<u8> {
        if self.page.echoes() {
            self.page.feed(&bytes, screen);
        }
        // Connexion/Fin always gets through.
        let hang_up = bytes == [0x13, keymap::CONNEXION_FIN];
        if hang_up || self.page.protocol.linked(Link::KeyboardToModem) {
            bytes
        } else {
            Vec::new()
        }
    }
}

/// Whether a `.vdt` file is a Minitel page rather than a Viewdata one:
/// both use the name, but only the Minitel moves the cursor with US and
/// two bytes from `$40` up.
pub fn looks_like(data: &[u8]) -> bool {
    data.windows(3)
        .any(|w| w[0] == 0x1F && (0x40..0x59).contains(&w[1]) && (0x41..=0x68).contains(&w[2]))
}

impl Machine for Minitel {
    fn id(&self) -> &'static str {
        "minitel"
    }
    fn name(&self) -> &'static str {
        "Minitel"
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

    fn take_reply(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.page.protocol.reply)
    }

    fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.page.bell)
    }

    fn key(&mut self, ev: &KeyEvent, screen: &mut Screen) -> Option<Vec<u8>> {
        let bytes = keymap::translate(ev, &self.page.protocol)?;
        Some(self.typed(bytes, screen))
    }

    /// The keyboard types capitals until the service asks for small
    /// letters.
    fn text_input(&mut self, ch: char, screen: &mut Screen) -> Option<Vec<u8>> {
        let ch = if self.page.protocol.small_letters {
            ch
        } else {
            ch.to_ascii_uppercase()
        };
        let bytes = keymap::encode(ch).unwrap_or_default();
        Some(self.typed(bytes, screen))
    }

    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            name: "Minitel",
            file_kind: "Minitel page",
            extensions: &["vdt", "bin"],
        }
    }

    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("Enter", "Envoi (send)"),
            ("Page Down / Page Up", "Suite / Retour (next / back)"),
            ("Backspace", "Correction (rub out)"),
            ("Esc", "Annulation (clear what you typed)"),
            ("Home", "Sommaire (contents)"),
            ("End", "Connexion/Fin (leave the service)"),
            ("F1 / F2 / F3 / F4", "Guide / Sommaire / Retour / Suite"),
            (
                "F5 / F6 / F7",
                "Répétition (redraw) / Annulation / Correction",
            ),
            ("F8 / F9", "Envoi / Connexion/Fin"),
            ("Shift+Enter", "The return key (CR)"),
            ("Arrows, Ctrl+A … Ctrl+Z", "Work when the service allows"),
            ("Alt+C / Alt+V", "Copy selection / Paste to BBS"),
        ]
    }

    fn telnet_terminal_type(&self) -> &'static str {
        "MINITEL"
    }

    /// Pasted text keeps its capitals and small letters; a line end is
    /// Envoi.
    fn encode_paste(&self, text: &str) -> (Vec<u8>, usize) {
        let mut out = Vec::with_capacity(text.len());
        let mut skipped = 0;
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                continue;
            }
            match ch {
                '\r' | '\n' => out.extend([0x13, keymap::ENVOI]),
                _ => match keymap::encode(ch) {
                    Some(b) => out.extend(b),
                    None => skipped += 1,
                },
            }
        }
        (out, skipped)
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
            ExportFormat::Native => export::to_stream(rows),
            ExportFormat::Text => export::to_text(rows).into_bytes(),
        }
    }

    fn reset(&mut self) {
        self.page = Page::default();
    }
}

#[cfg(test)]
mod tests;
