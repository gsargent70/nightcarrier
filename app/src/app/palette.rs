//! View → Character Palette (KEY-04): every character the machine shows
//! for one byte, drawn in its own font, to click and send, each with the
//! key that sends it. `nightcarrier_core::palette` finds both by asking a
//! fresh copy of the machine, set up like the user's.

use super::*;
use nightcarrier_core::Row;
use nightcarrier_core::palette::{self, Entry};

/// Characters per row of the palette.
const COLUMNS: usize = 16;
/// About how tall a palette character is drawn, in points.
const HEIGHT: f32 = 24.0;

/// The palette for one machine set-up, worked out when it changes.
pub(super) struct Palette {
    /// Machine, character set and keymap it was made for.
    made_for: String,
    pub(super) entries: Vec<Entry>,
}

/// What a palette character is called: its look, its byte and its key.
pub(super) fn describe(machine: &dyn Machine, e: &Entry) -> String {
    let look = match machine.fallback_char(&e.cell) {
        ' ' => "space".to_string(),
        c => c.to_string(),
    };
    let key = e
        .key
        .map_or_else(|| "no key".to_string(), |k| format!("key {}", k.label()));
    format!("{look}, byte {} (${:02X}), {key}", e.byte, e.byte)
}

impl App {
    /// The palette for the machine as it's set up now.
    pub(super) fn palette_entries(&mut self) -> &[Entry] {
        let keymap = self
            .config
            .keymaps
            .get(&self.machine_id)
            .copied()
            .unwrap_or(0);
        let setup = self.machine.display_setup();
        let made_for = format!("{}|{}|{keymap}|{setup:?}", self.machine_id, self.charset);
        if self.palette.as_ref().is_none_or(|p| p.made_for != made_for) {
            let (id, charset) = (self.machine_id.clone(), self.charset.clone());
            let make = || {
                let mut m = machines::new_machine(&id);
                m.set_keymap(keymap);
                if !charset.is_empty() {
                    m.set_charset(&charset, None);
                }
                let mut scratch = m.new_screen(false);
                m.feed(&setup, &mut scratch);
                m
            };
            self.palette = Some(Palette {
                made_for,
                entries: palette::characters(&make),
            });
        }
        &self.palette.as_ref().expect("just made").entries
    }

    pub(super) fn toggle_palette(&mut self) {
        self.windows.show_palette = !self.windows.show_palette;
    }

    /// The palette window. Not modal: keys still reach the board.
    pub(super) fn palette_window(&mut self, ctx: &egui::Context, texture: Option<&TextureHandle>) {
        if !self.windows.show_palette {
            return;
        }
        let entries = self.palette_entries().to_vec();
        let online = self.session.as_ref().is_some_and(|s| s.connected);
        let (gw, gh) = render::glyph_size(self.machine.as_ref());
        let scale = (HEIGHT / gh.max(1.0)).round().max(1.0);
        let cell = vec2(gw, gh) * scale;
        let (fg, bg) = machines::default_colours(&self.machine_id);
        let mut open = true;
        let mut send = None;
        egui::Window::new(format!("Character Palette: {}", self.machine.name()))
            .id(egui::Id::new("palette-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(if online {
                    "Click a character to send it to the board."
                } else {
                    "Call a board to send these. Each shows the key that types it."
                });
                let renderer = render::Renderer {
                    machine: self.machine.as_ref(),
                    texture,
                    cell,
                    cols: 1,
                    blink_on: true,
                    glow: false,
                };
                let paper = renderer.colour(bg);
                let mut hovered = None;
                egui::Grid::new("palette-grid")
                    .spacing([2.0, 2.0])
                    .show(ui, |ui| {
                        for (i, e) in entries.iter().enumerate() {
                            let (rect, response) =
                                ui.allocate_exact_size(cell + vec2(4.0, 4.0), egui::Sense::click());
                            let name = describe(self.machine.as_ref(), e);
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::Button, online, &name)
                            });
                            let painter = ui.painter_at(rect);
                            painter.rect_filled(rect, 2.0, paper);
                            let mut shown = e.cell;
                            shown.fg = fg;
                            let row = Row {
                                cells: vec![shown],
                                separator: false,
                            };
                            renderer.draw_row(&painter, rect.min + vec2(2.0, 2.0), &row, paper);
                            if response.hovered() {
                                hovered = Some(i);
                                painter.rect_stroke(
                                    rect,
                                    2.0,
                                    ui.visuals().selection.stroke,
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if response.clicked() && online {
                                send = Some(e.byte);
                            }
                            if (i + 1) % COLUMNS == 0 {
                                ui.end_row();
                            }
                        }
                    });
                ui.separator();
                // What the pointer is over, said in words (no tooltip to
                // wait for).
                let info = match hovered.and_then(|i| entries.get(i)) {
                    Some(e) => match e.key {
                        Some(k) => format!("Byte {} (${:02X}): {}", e.byte, e.byte, k.label()),
                        None => format!(
                            "Byte {} (${:02X}): no key types it; click to send it",
                            e.byte, e.byte
                        ),
                    },
                    None => "Point at a character to see its key.".to_string(),
                };
                ui.label(info);
                ui.weak("Keyboard, in the Help menu, says what each key stands for here.");
            });
        self.windows.show_palette = open;
        if let Some(byte) = send {
            self.send(&[byte]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette_of(id: &str) -> Vec<Entry> {
        palette::characters(&|| machines::new_machine(id))
    }

    fn key_of(entries: &[Entry], byte: u8) -> Option<String> {
        let e = entries.iter().find(|e| e.byte == byte)?;
        e.key.map(|k| k.label())
    }

    /// The machines' own keyboards, from their manuals: what the palette
    /// says must be what the real key types.
    #[test]
    fn keys_match_the_real_keyboards() {
        // C64 (C= is Ctrl in the default keymap): Shift+letter gives the
        // right-hand graphics, C=+letter the left-hand ones.
        let c64 = palette_of("c64");
        for (byte, key) in [
            (0xC1, "Shift+A"), // ♠
            (0xD3, "Shift+S"), // ♥
            (0xDA, "Shift+Z"), // ♦
            (0xD1, "Shift+Q"), // ●
            (0xB0, "Ctrl+A"),  // ┌
            (0xAE, "Ctrl+S"),  // ┐
            (0xAD, "Ctrl+Z"),  // └
            (0xBD, "Ctrl+X"),  // ┘
            (0x41, "A"),
        ] {
            assert_eq!(key_of(&c64, byte).as_deref(), Some(key), "C64 ${byte:02X}");
        }
        // PETSCII draws $61 like $C1: one ♠, under the byte Shift+A sends.
        assert!(!c64.iter().any(|e| e.byte == 0x61));
        assert!(c64.len() < 150, "C64 has {} characters", c64.len());
        // Atari: Ctrl+, ♥, Ctrl+A ├, Ctrl+. ♦, Ctrl+; ♠.
        let atari = palette_of("atari");
        for (byte, key) in [
            (0x00, "Ctrl+,"),
            (0x01, "Ctrl+A"),
            (0x60, "Ctrl+."),
            (0x7B, "Ctrl+;"),
        ] {
            assert_eq!(
                key_of(&atari, byte).as_deref(),
                Some(key),
                "Atari ${byte:02X}"
            );
        }
        // ANSI / PC: the CP437 shades are there to click, with no key.
        let ansi = palette_of("ansi");
        for byte in [0xB0, 0xB1, 0xB2, 0xDB] {
            assert!(ansi.iter().any(|e| e.byte == byte), "ANSI ${byte:02X}");
            assert_eq!(key_of(&ansi, byte), None);
        }
        assert_eq!(key_of(&ansi, b'a').as_deref(), Some("A"));
    }

    /// Control codes move the cursor or change colours; they aren't
    /// characters to offer. (On the Atari $0D is a graphics character and
    /// $9B ends a line.)
    #[test]
    fn control_codes_are_left_out() {
        for (id, codes) in [
            ("c64", &[0x0D, 0x93, 0x05, 0x12][..]),
            ("atari", &[0x9B, 0x7D][..]),
            ("ansi", &[0x0D, 0x0A, 0x1B, 0x08][..]),
            ("viewdata", &[0x0D, 0x0C][..]),
            ("minitel", &[0x0D, 0x0E, 0x12, 0x19][..]),
        ] {
            let entries = palette_of(id);
            for &b in codes {
                assert!(!entries.iter().any(|e| e.byte == b), "{id} offers ${b:02X}");
            }
        }
        assert!(palette_of("atari").iter().any(|e| e.byte == 0x0D));
    }

    /// On every machine, each key the palette names sends its byte, the
    /// byte draws the character shown, and no character is there twice.
    #[test]
    fn every_machine_round_trips() {
        for (id, _) in machines::AVAILABLE {
            let entries = palette_of(id);
            assert!(entries.len() >= 95, "{id}: {}", entries.len());

            let m = machines::new_machine(id);
            for (i, e) in entries.iter().enumerate() {
                let look = palette::look(m.as_ref(), &e.cell);
                assert!(
                    !entries[..i]
                        .iter()
                        .any(|o| palette::look(m.as_ref(), &o.cell) == look),
                    "{id}: ${:02X} twice",
                    e.byte
                );
                if let Some(k) = e.key {
                    let sent = palette::bytes_for(machines::new_machine(id).as_mut(), k);
                    assert_eq!(sent, [e.byte], "{id}: {}", k.label());
                }
                let mut m = machines::new_machine(id);
                let mut screen = m.new_screen(false);
                m.feed(&[], &mut screen);
                let at = screen.cursor().0;
                m.feed(&[e.byte], &mut screen);
                let row = screen.row(at).expect("a row");
                assert_eq!(row.cells.first(), Some(&e.cell), "{id}: ${:02X}", e.byte);
            }
        }
    }
}
