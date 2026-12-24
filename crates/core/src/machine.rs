//! The machine-profile plug-in interface.

use crate::{BitmapFont, Cell, KeyEvent, Row, Screen};

pub type Rgb = [u8; 3];

/// Fonts another profile has, asked for by number (SyncTERM's CTerm font
/// numbers, TERM-23): 256 glyphs of any size in the order bytes are drawn,
/// or `None` for one this build lacks.
pub type FontSource = std::sync::Arc<dyn Fn(u8) -> Option<BitmapFont> + Send + Sync>;

/// Native text-screen size of a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub cols: usize,
    pub rows: usize,
}

/// Which address-book colour a picker is choosing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourRole {
    Text,
    Background,
}

/// How a machine's text cursor looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub shape: CursorShape,
    pub colour: CursorColour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    /// A bar over the bottom quarter of the cell.
    Underline,
    /// The cell under the cursor shown in inverse video.
    Block,
    /// Not drawn (e.g. hidden by the host).
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorColour {
    /// An entry in the machine's palette.
    Palette(u8),
    /// A fixed colour outside the palette.
    Rgb(Rgb),
}

/// A machine's own byte-stream format, for menus and file dialogs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeFormat {
    /// "PETSCII", "ATASCII", …
    pub name: &'static str,
    /// What a saved file of it is called ("SEQ file").
    pub file_kind: &'static str,
    /// File extensions without the dot; the first is the default.
    pub extensions: &'static [&'static str],
}

/// Export formats for selections and screenshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    /// The machine's own byte stream (PETSCII, ATASCII, ANSI…), which can be
    /// fed back through [`Machine::feed`] to reproduce the cells.
    Native,
    /// Plain UTF-8 text approximation.
    Text,
}

/// A retro-computer terminal profile.
///
/// One instance belongs to one session; it holds interpreter state (current
/// colour, reverse mode, character set…) and keyboard state.
pub trait Machine: Send {
    /// Stable identifier stored in address-book entries, e.g. `"c64"`.
    fn id(&self) -> &'static str;
    /// Human-readable name, e.g. `"Commodore 64"`.
    fn name(&self) -> &'static str;
    fn geometry(&self) -> Geometry;
    /// Colour palette indexed by [`Cell::fg`] / [`Cell::bg`].
    fn palette(&self) -> &[Rgb];

    /// Create an empty screen of this machine's geometry.
    /// Screen sizes an address-book entry may choose (TERM-22), the
    /// machine's own first; empty when there's no choice.
    fn screen_sizes(&self) -> &'static [Geometry] {
        &[]
    }

    /// Use one of [`Machine::screen_sizes`]; any other size means the
    /// first. Takes effect on the next [`Machine::new_screen`].
    fn set_screen_size(&mut self, _size: Geometry) {}

    fn new_screen(&self, fixed: bool) -> Screen {
        let g = self.geometry();
        Screen::new(g.cols, g.rows, fixed)
    }

    /// Interpret received bytes, updating `screen`.
    fn feed(&mut self, bytes: &[u8], screen: &mut Screen);

    /// Translate a host key event. Returns the bytes to transmit (if any).
    /// May also change local state (e.g. the C64 SHIFT+C= charset toggle).
    fn key(&mut self, ev: &KeyEvent, screen: &mut Screen) -> Option<Vec<u8>>;

    /// Handle a typed character (already resolved by the host keyboard
    /// layout). Return `None` to ignore text input entirely (positional
    /// keymaps), or `Some(bytes)` — possibly empty — to consume it. Symbolic
    /// keymaps use this so every layout works.
    fn text_input(&mut self, _ch: char, _screen: &mut Screen) -> Option<Vec<u8>> {
        None
    }

    /// Names of the available keymaps; the first is the default.
    fn keymaps(&self) -> &'static [&'static str] {
        &["Default"]
    }
    fn set_keymap(&mut self, _index: usize) {}

    /// Character sets an address-book entry can choose, as `(id, label)`;
    /// the first is the default. Fewer than two means there's no choice.
    fn charsets(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// Switch character set (an id from [`Machine::charsets`]; unknown ids
    /// mean the default). `font` is the font for that set when it isn't
    /// the machine's own (the app loads it), else `None`.
    fn set_charset(&mut self, _id: &str, _font: Option<BitmapFont>) {}

    /// The machine profile whose font a character set uses, if not this
    /// machine's own (e.g. the Amiga's IBM PC set uses the ANSI / PC font).
    fn charset_font_source(&self, _id: &str) -> Option<&'static str> {
        None
    }

    /// Bytes that put a fresh copy of this machine in the display mode
    /// this one is in now (the C64's upper- or lower-case set), so the
    /// character palette draws what the screen draws.
    fn display_setup(&self) -> Vec<u8> {
        Vec::new()
    }

    /// The machine's native byte stream (see [`ExportFormat::Native`]).
    fn native_format(&self) -> NativeFormat;

    /// Whether the Commodore Punter protocol makes sense for this machine.
    fn punter_transfers(&self) -> bool {
        false
    }

    /// Suggested name for an XMODEM download (Punter downloads carry their
    /// own type).
    fn download_name(&self) -> &'static str {
        "download.bin"
    }

    /// Host key → machine key, for the Help → Keyboard window.
    fn key_help(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// Terminal type reported over Telnet (TTYPE), e.g. `"PETSCII"`.
    fn telnet_terminal_type(&self) -> &'static str {
        "UNKNOWN"
    }

    /// Convert host text for "Paste to BBS". Returns the bytes to send and
    /// how many characters had no equivalent and were left out. The
    /// default sends printable ASCII and turns line endings into CR.
    fn encode_paste(&self, text: &str) -> (Vec<u8>, usize) {
        let mut out = Vec::with_capacity(text.len());
        let mut skipped = 0;
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    out.push(b'\r');
                }
                '\n' => out.push(b'\r'),
                ' '..='~' => out.push(ch as u8),
                _ => skipped += 1,
            }
        }
        (out, skipped)
    }

    /// Starting text colour for new sessions (address-book `foreground`).
    fn set_default_foreground(&mut self, _fg: u8) {}
    /// The session's screen background (address-book `background`), for
    /// machines whose text colour depends on it (Atari: text takes the
    /// background's hue).
    fn set_default_background(&mut self, _bg: u8) {}

    /// The values an address-book colour picker offers, as `(stored value,
    /// palette index to show)`. The default offers every palette entry.
    fn colour_choices(&self, _role: ColourRole, _background: u8) -> Vec<(u8, u8)> {
        (0..self.palette().len())
            .map(|i| (i as u8, i as u8))
            .collect()
    }

    /// The palette index text actually appears in, for an entry's colours.
    fn text_display_colour(&self, _background: u8, foreground: u8) -> u8 {
        foreground
    }

    /// The cursor's shape and colour.
    fn cursor(&self) -> Cursor;

    /// Glyph size in machine pixels, used when no font is loaded.
    fn cell_size(&self) -> (u8, u8) {
        (8, 8)
    }

    /// Bytes the machine wants sent back to the host after [`Machine::feed`]
    /// (answers to queries such as ANSI's cursor-position report).
    fn take_reply(&mut self) -> Vec<u8> {
        Vec::new()
    }

    /// Whether the host rang the bell since the last call (TERM-12). The
    /// bell is `$07` on most machines and `$FD` on the Atari; Viewdata has
    /// none.
    fn take_bell(&mut self) -> bool {
        false
    }

    /// The tunes the host sent since the last call (ANSI music, MACH-21),
    /// each a string of notes.
    fn take_music(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// Received text that waits unshown because it may be the start of a
    /// tune: a number that differs from the last such text's, and how many
    /// bytes. When this stops changing, [`Machine::show_held`] shows it.
    fn held(&self) -> Option<(u32, usize)> {
        None
    }

    /// Show the text [`Machine::held`] counts, or drop it if it can only
    /// have been a broken tune.
    fn show_held(&mut self, _screen: &mut Screen) {}

    /// Bitmap font for rendering, if one is available.
    fn font(&self) -> Option<&BitmapFont>;
    /// Replace the bitmap font (`None` = draw with [`Machine::fallback_char`]).
    fn set_font(&mut self, font: Option<BitmapFont>);
    /// Changes whenever [`Machine::font`] does by itself (a board switched
    /// or sent a font), so a drawing of the old one isn't reused.
    fn font_generation(&self) -> u64 {
        0
    }
    /// Where the machine finds other profiles' fonts a board may switch to.
    fn set_font_source(&mut self, _source: FontSource) {}
    /// Glyph index in [`Machine::font`] for a cell (`None` = draw nothing).
    fn glyph(&self, cell: &Cell) -> Option<u16>;
    /// Unicode approximation of a cell, used when no bitmap font is loaded.
    fn fallback_char(&self, cell: &Cell) -> char;

    /// Serialise rows (a selection or the viewport).
    fn export(&self, rows: &[Row], format: ExportFormat) -> Vec<u8>;

    /// Reset interpreter state (new connection).
    fn reset(&mut self);
}
