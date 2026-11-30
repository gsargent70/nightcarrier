//! Atari character set loading and ATASCII → glyph mapping.
//!
//! The Atari font lives in the copyrighted OS ROM, so NightCarrier never
//! bundles it. It loads at runtime from a 1 KiB `.fnt` file (the common
//! Atari font format) or straight out of an OS ROM image. Without one, the
//! built-in font ([`builtin`]) is used; it comes from Unscii, which is in
//! the public domain.

use std::path::{Path, PathBuf};

use nightcarrier_core::{Attrs, BitmapFont, Cell};

/// 128 glyphs × 8 bytes, in the Atari's internal character order.
pub const FONT_SIZE: usize = 1024;
/// XL/XE OS ROM ($C000–$FFFF); the font is at $E000.
const XL_ROM_SIZE: usize = 16384;
const XL_FONT_OFFSET: usize = 0x2000;
/// 400/800 OS-B ROM ($D800–$FFFF); the font is at $E000.
const OSB_ROM_SIZE: usize = 10240;
const OSB_FONT_OFFSET: usize = 0x0800;

/// Build a font from a `.fnt` file or an OS ROM image (picked by size).
/// Glyphs 0–127 are the font; 128–255 are generated inverse-video copies.
pub fn from_bytes(data: &[u8]) -> Option<BitmapFont> {
    let raw = match data.len() {
        FONT_SIZE => data,
        XL_ROM_SIZE => &data[XL_FONT_OFFSET..XL_FONT_OFFSET + FONT_SIZE],
        OSB_ROM_SIZE => &data[OSB_FONT_OFFSET..OSB_FONT_OFFSET + FONT_SIZE],
        _ => return None,
    };
    let mut glyphs = raw.to_vec();
    glyphs.extend(raw.iter().map(|b| !b));
    Some(BitmapFont::new(8, 8, glyphs))
}

/// The built-in font (Unscii, public domain), with inverse-video copies.
pub fn builtin() -> BitmapFont {
    from_bytes(crate::unscii::GLYPHS.as_flattened()).expect("128 glyphs")
}

pub fn load(path: &Path) -> std::io::Result<BitmapFont> {
    let data = std::fs::read(path)?;
    from_bytes(&data).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} is not an Atari font (1 KiB .fnt) or OS ROM (10 or 16 KiB)",
                path.display()
            ),
        )
    })
}

/// Well-known locations, in search order. `$NIGHTCARRIER_ATARI_FONT` first.
pub fn search_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("NIGHTCARRIER_ATARI_FONT") {
        v.push(PathBuf::from(p));
    }
    if let Some(data) = nightcarrier_core::paths::data_dir() {
        v.push(data.join("atari").join("font.fnt"));
    }
    let mut dirs = Vec::new();
    if let Some(home) = nightcarrier_core::paths::home() {
        dirs.push(home.join(".atari800"));
        if !cfg!(windows) {
            dirs.push(home.join(".local/share/atari800"));
        }
    }
    if !cfg!(windows) {
        dirs.push(PathBuf::from("/usr/share/atari800"));
        dirs.push(PathBuf::from("/usr/local/share/atari800"));
    }
    for d in dirs {
        for name in ["ATARIXL.ROM", "atarixl.rom", "ATARIOSB.ROM", "atariosb.rom"] {
            v.push(d.join(name));
        }
    }
    v
}

pub fn find() -> Option<(PathBuf, BitmapFont)> {
    search_paths()
        .into_iter()
        .find_map(|p| load(&p).ok().map(|f| (p, f)))
}

/// ATASCII (low 7 bits) → internal character code (font index).
pub const fn internal_code(atascii: u8) -> u8 {
    let a = atascii & 0x7F;
    match a {
        0x00..=0x1F => a + 0x40,
        0x20..=0x5F => a - 0x20,
        _ => a,
    }
}

/// Glyph for a cell: internal code, +128 for inverse video.
pub fn glyph_index(cell: &Cell) -> Option<u16> {
    if cell.is_empty() {
        return None;
    }
    let mut i = u16::from(internal_code(cell.code as u8));
    if cell.attrs.contains(Attrs::REVERSE) {
        i |= 0x80;
    }
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_font_has_every_character() {
        let f = builtin();
        assert_eq!((f.width, f.height, f.glyph_count()), (8, 8, 256));
        let blank = |g: u16| (0..8).all(|y| f.row(g, y) == 0);
        // Only the space (internal code 0) is blank.
        assert_eq!((0..128).filter(|&g| blank(g)).collect::<Vec<_>>(), [0]);
        assert!((0..128).all(|g| (0..8).all(|y| f.row(g, y) == !f.row(g + 128, y))));
        // The line pieces meet the cross (ATASCII $13 = internal $53).
        let edge = |g: u16, bit: u8| (0..8).filter(|&y| f.row(g, y) & bit != 0).count();
        assert_eq!(edge(0x52, 0x80), edge(0x53, 0x80), "─ meets ┼");
        assert_eq!(f.row(0x51, 7), f.row(0x53, 7), "┌ meets ┼ below");
    }

    #[test]
    fn internal_order() {
        assert_eq!(internal_code(b' '), 0x00);
        assert_eq!(internal_code(b'A'), 0x21);
        assert_eq!(internal_code(0x00), 0x40, "heart");
        assert_eq!(internal_code(b'a'), 0x61);
        assert_eq!(internal_code(0xC1), 0x21, "inverse A uses A's glyph");
    }

    #[test]
    fn rom_images_are_recognised_by_size() {
        let mut xl = vec![0u8; XL_ROM_SIZE];
        xl[XL_FONT_OFFSET + 8] = 0x18; // glyph 1, row 0
        let f = from_bytes(&xl).unwrap();
        assert_eq!(f.glyph_count(), 256);
        assert_eq!(f.row(1, 0), 0x18);
        assert_eq!(f.row(0x81, 0), 0xE7, "inverse copy");
        assert!(from_bytes(&[0; 4096]).is_none());
        assert!(from_bytes(&vec![0; OSB_ROM_SIZE]).is_some());
    }
}
