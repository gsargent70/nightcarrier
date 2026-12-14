//! SyncTERM's CTerm extensions (TERM-23), from SyncTERM's published CTerm
//! manual: font switching (`CSI Ps1 ; Ps2 SP D`), fonts a board sends
//! (`DCS CTerm:Font:…`), the queries that say what's supported, and 24-bit
//! colour picked from the palette. `docs/ansi-bbs-spec.md` lists them.
//!
//! Each cell keeps the bank of the font it was written in, in bits 16–23
//! of its code (bank 0 is the machine's own font). The machine draws from
//! one font holding every bank in use, rebuilt when a bank is added.

use nightcarrier_core::BitmapFont;

/// The CTerm revision reported to `CSI c`: the one that brought fonts in
/// device control strings, the newest thing this supports.
pub const DA_REPLY: &[u8] = b"\x1b[=67;84;101;114;109;1;213c";

/// `CSI < c`: loadable fonts (1), bright backgrounds (2) and font
/// selection (5).
pub const CTDA_REPLY: &[u8] = b"\x1b[<0;1;2;5c";

/// Where the cell's font bank is kept in its code.
pub const BANK_SHIFT: u32 = 16;

/// The first font number a board may load its own font into.
pub const FIRST_LOADABLE: u8 = 46;

/// Banks beyond the machine's own font kept at once.
pub const MAX_BANKS: usize = 24;

pub use nightcarrier_core::FontSource;

/// CTerm font numbers drawn with the machine's own (CP437) font.
pub fn is_own(number: u8) -> bool {
    matches!(number, 0 | 26)
}

/// The fonts in use and the four font slots.
#[derive(Clone, Default)]
pub struct Fonts {
    source: Option<FontSource>,
    /// Banks 1.. as `(font number, font)`, in the order first used.
    banks: Vec<(u8, BitmapFont)>,
    /// Bumped whenever a bank is added or replaced.
    pub generation: u64,
    /// The font number for normal, bright, blink and bright-blink text.
    pub slots: [u8; 4],
    /// The last selection's result for the font state report: 0 done,
    /// 1 failed, 99 none asked for yet.
    pub result: u8,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts")
            .field("banks", &self.banks.iter().map(|b| b.0).collect::<Vec<_>>())
            .field("slots", &self.slots)
            .finish()
    }
}

impl Fonts {
    pub fn new() -> Self {
        Fonts {
            result: 99,
            ..Fonts::default()
        }
    }

    pub fn set_source(&mut self, source: FontSource) {
        self.source = Some(source);
    }

    /// The fonts in use after the machine's own, for drawing.
    pub fn banks(&self) -> &[(u8, BitmapFont)] {
        &self.banks
    }

    /// The bank for font `number`, fetching it the first time. `None`
    /// when there's no such font (or no room).
    pub fn bank(&mut self, number: u8) -> Option<u8> {
        if is_own(number) {
            return Some(0);
        }
        if let Some(i) = self.banks.iter().position(|b| b.0 == number) {
            return Some(i as u8 + 1);
        }
        if number >= FIRST_LOADABLE || self.banks.len() >= MAX_BANKS {
            return None; // a loadable slot nothing was loaded into
        }
        let font = (self.source.as_ref()?)(number)?;
        self.banks.push((number, font));
        self.generation += 1;
        Some(self.banks.len() as u8)
    }

    /// The bank already holding font `number` (0, the own font, if none).
    pub fn bank_of(&self, number: u8) -> u8 {
        self.banks
            .iter()
            .position(|b| b.0 == number)
            .map_or(0, |i| i as u8 + 1)
    }

    /// A new connection: no fonts in use, every slot back to the own font.
    /// The generation still moves on, so old drawings aren't reused.
    pub fn clear(&mut self) {
        if !self.banks.is_empty() {
            self.banks.clear();
            self.generation += 1;
        }
        self.slots = [0; 4];
        self.result = 99;
    }

    /// `CSI Ps1 ; Ps2 SP D`: put font `number` in `slot`.
    pub fn select(&mut self, slot: u16, number: u16) {
        let ok = slot < 4
            && u8::try_from(number)
                .ok()
                .and_then(|n| self.bank(n))
                .is_some();
        if ok {
            self.slots[slot as usize] = number as u8;
        }
        self.result = if ok { 0 } else { 1 };
    }

    /// A font the board sent (`DCS CTerm:Font:number:base64`), as 8 × 16,
    /// 8 × 14 or 8 × 8 glyphs by its size. Refused below
    /// [`FIRST_LOADABLE`] and for other sizes.
    pub fn load(&mut self, number: u8, data: &[u8]) -> bool {
        let height = match data.len() {
            4096 => 16,
            3584 => 14,
            2048 => 8,
            _ => return false,
        };
        if number < FIRST_LOADABLE {
            return false;
        }
        let font = BitmapFont::new(8, height, data.to_vec());
        if let Some(b) = self.banks.iter_mut().find(|b| b.0 == number) {
            b.1 = font;
        } else if self.banks.len() < MAX_BANKS {
            self.banks.push((number, font));
        } else {
            return false;
        }
        self.generation += 1;
        true
    }

    /// The first font number free for a board's own font.
    pub fn first_free(&self) -> u8 {
        (FIRST_LOADABLE..=255)
            .find(|n| !self.banks.iter().any(|b| b.0 == *n))
            .unwrap_or(255)
    }
}

/// `base`'s 256 glyphs followed by every bank's, each bank scaled to the
/// base font's cell. Glyph `bank * 256 + byte` draws `byte` in that bank.
pub fn combine(base: &BitmapFont, banks: &[(u8, BitmapFont)]) -> BitmapFont {
    let (w, h) = (base.width, base.height);
    let mut out = BitmapFont::new(
        w,
        h,
        Vec::with_capacity((banks.len() + 1) * 256 * h as usize),
    );
    for g in 0..256 {
        copy_glyph(base, g, &mut out);
    }
    for (_, font) in banks {
        let scaled = fit(font, w, h);
        for g in 0..256 {
            copy_glyph(&scaled, g, &mut out);
        }
    }
    out
}

fn copy_glyph(from: &BitmapFont, g: u16, to: &mut BitmapFont) {
    for y in 0..from.height {
        if from.stride() == 2 {
            to.data
                .extend_from_slice(&from.wide_row(g, y).to_be_bytes());
        } else {
            to.data.push(from.row(g, y));
        }
    }
}

/// Whether pixel `(x, y)` of glyph `g` is set.
fn pixel(font: &BitmapFont, g: u16, x: u8, y: u8) -> bool {
    if font.width > 8 {
        font.wide_row(g, y) & (0x8000 >> x) != 0
    } else {
        font.row(g, y) & (0x80 >> x) != 0
    }
}

/// `font`'s first 256 glyphs scaled (nearest pixel) to `w` × `h`.
pub fn fit(font: &BitmapFont, w: u8, h: u8) -> BitmapFont {
    let stride = if w > 8 { 2 } else { 1 };
    let mut data = Vec::with_capacity(256 * h as usize * stride);
    for g in 0..256u16 {
        for y in 0..h {
            let sy = (u16::from(y) * u16::from(font.height) / u16::from(h)) as u8;
            let mut bits: u16 = 0;
            for x in 0..w {
                let sx = (u16::from(x) * u16::from(font.width) / u16::from(w)) as u8;
                if (g as usize) < font.glyph_count() && pixel(font, g, sx, sy) {
                    bits |= 0x8000 >> x;
                }
            }
            if stride == 2 {
                data.extend_from_slice(&bits.to_be_bytes());
            } else {
                data.push((bits >> 8) as u8);
            }
        }
    }
    BitmapFont::new(w, h, data)
}

/// The palette entry nearest an RGB colour (`CSI Ps ; r ; g ; b t`).
pub fn nearest(palette: &[[u8; 3]], rgb: [u16; 3]) -> u8 {
    let d = |p: &[u8; 3]| -> u32 {
        (0..3)
            .map(|i| {
                let a = i32::from(p[i]) - i32::from(rgb[i].min(255) as u8);
                (a * a) as u32
            })
            .sum()
    };
    (0..palette.len())
        .min_by_key(|&i| d(&palette[i]))
        .unwrap_or(0) as u8
}

/// Standard base64 (padding optional); `None` on anything else.
pub fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &c in text {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn solid(w: u8, h: u8, glyphs: usize) -> BitmapFont {
        let stride = if w > 8 { 2 } else { 1 };
        BitmapFont::new(w, h, vec![0xFF; glyphs * h as usize * stride])
    }

    #[test]
    fn banks_are_fetched_once_and_bounded() {
        let mut f = Fonts::new();
        assert_eq!(f.bank(0), Some(0));
        assert_eq!(f.bank(32), None, "no source yet");
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let a = asked.clone();
        f.set_source(Arc::new(move |n| {
            a.lock().unwrap().push(n);
            (n != 37).then(|| solid(8, 8, 256))
        }));
        assert_eq!(f.bank(32), Some(1));
        assert_eq!(f.bank(36), Some(2));
        assert_eq!(f.bank(32), Some(1));
        assert_eq!(f.bank(37), None);
        assert_eq!(f.bank(26), Some(0), "CP437 (thin) is the own font");
        assert_eq!(*asked.lock().unwrap(), [32, 36, 37]);
        assert_eq!(f.generation, 2);
        assert_eq!(f.bank(FIRST_LOADABLE), None, "nothing loaded there");
    }

    #[test]
    fn selection_results() {
        let mut f = Fonts::new();
        f.set_source(Arc::new(|n| (n == 42).then(|| solid(8, 8, 256))));
        assert_eq!(f.result, 99);
        f.select(0, 42);
        assert_eq!((f.slots[0], f.result), (42, 0));
        f.select(1, 3);
        assert_eq!((f.slots[1], f.result), (0, 1), "unknown font kept out");
        f.select(4, 42);
        assert_eq!(f.result, 1, "no slot 4");
        f.select(0, 300);
        assert_eq!((f.slots[0], f.result), (42, 1));
    }

    #[test]
    fn loaded_fonts_by_size() {
        let mut f = Fonts::new();
        assert!(!f.load(10, &[0; 4096]), "below the loadable range");
        assert!(!f.load(50, &[0; 100]), "odd size");
        assert!(f.load(50, &[0; 2048]));
        assert_eq!(f.banks()[0].1.height, 8);
        assert!(f.load(50, &[0; 4096]), "replaced");
        assert_eq!((f.banks().len(), f.banks()[0].1.height), (1, 16));
        assert_eq!(f.bank(50), Some(1));
        assert_eq!(f.first_free(), 46);
        assert!(f.load(46, &[0; 3584]));
        assert_eq!(f.first_free(), 47);
    }

    #[test]
    fn combined_and_scaled() {
        let base = BitmapFont::new(8, 16, vec![0; 256 * 16]);
        let small = solid(8, 8, 128); // 128 glyphs: the rest are blank
        let wide = solid(12, 20, 256);
        let c = combine(&base, &[(32, small), (43, wide)]);
        assert_eq!((c.width, c.height, c.glyph_count()), (8, 16, 768));
        assert_eq!(c.row(256 + 5, 15), 0xFF, "8 × 8 doubled to 8 × 16");
        assert_eq!(c.row(256 + 200, 0), 0, "missing glyphs blank");
        assert_eq!(c.row(512 + 1, 0), 0xFF, "12 × 20 squeezed to 8 × 16");
        assert_eq!(c.row(3, 3), 0, "base untouched");
    }

    #[test]
    fn nearest_colours_and_base64() {
        let pal = [[0, 0, 0], [170, 0, 0], [255, 255, 255]];
        assert_eq!(nearest(&pal, [190, 10, 10]), 1);
        assert_eq!(nearest(&pal, [999, 999, 999]), 2);
        assert_eq!(base64(b"SGVsbG8=").unwrap(), b"Hello");
        assert_eq!(base64(b"SGVs\r\nbG8").unwrap(), b"Hello");
        assert_eq!(base64(b"S*"), None);
    }
}
