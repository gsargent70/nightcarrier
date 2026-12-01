//! The MSX's character set and font (MACH-15).
//!
//! The font comes from the user's MSX BIOS ROM (its `CGTABL` pointer at
//! `$0004` says where the 2 KiB font is), or a raw 2 KiB font file; text
//! mode shows each character's left 6 pixels. Otherwise a built-in 8 × 8
//! font is used, made from Unscii's glyphs (public domain) by
//! `tools/unscii-fonts/extract_unscii.py`; characters Unscii lacks
//! (some block graphics) show a small box.

use std::path::{Path, PathBuf};

use nightcarrier_core::BitmapFont;

/// The international MSX character set as Unicode (from Wikipedia's "MSX
/// character set"). `$00`–`$1F` are the graphic characters `$01` + `$40`–
/// `$5F` prints; `$7F` (DEL) and `$FF` (the cursor) print nothing.
#[rustfmt::skip]
pub const TABLE: [char; 256] = [
    ' ', '☺', '☻', '♥', '♦', '♣', '♠', '•', '◘', '○', '◙', '♂', '♀', '♪', '♫', '☼',
    '⟊', '┴', '┬', '┤', '├', '┼', '│', '─', '┌', '┐', '└', '┘', '╳', '╱', '╲', '🮯',
    ' ', '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    '@', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O',
    'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '[', '\\', ']', '^', '_',
    '`', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '{', '|', '}', '~', ' ',
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ',
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»',
    'Ã', 'ã', 'Ĩ', 'ĩ', 'Õ', 'õ', 'Ű', 'ű', 'Ĳ', 'ĳ', '¾', '∽', '◊', '‰', '¶', '§',
    '▂', '▚', '▆', '🮂', '▬', '🮅', '▎', '▞', '▊', '🮇', '🮊', '🮙', '🮘', '🭭', '🭯', '🭬',
    '🭮', '🮚', '🮛', '▘', '▗', '▝', '▖', '🮖', 'Δ', '‡', 'ω', '█', '▄', '▌', '▐', '▀',
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', '⌀', '∈', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', ' ',
];

/// The built-in MSX font (8 × 8).
pub fn builtin() -> BitmapFont {
    let mut data = Vec::with_capacity(256 * 8);
    for g in crate::msx_font::GLYPHS.iter() {
        data.extend_from_slice(g);
    }
    BitmapFont::new(8, 8, data)
}

/// A 2 KiB font: 256 characters of 8 rows, shown 6 pixels wide.
fn font_at(bytes: &[u8]) -> Result<BitmapFont, String> {
    let font = bytes.get(..2048).ok_or("too short for a font")?;
    let blank = |c: usize| font[c * 8..c * 8 + 8].iter().all(|&b| b & 0xFC == 0);
    if !blank(0x20) || blank(usize::from(b'A')) || blank(usize::from(b'0')) {
        return Err("doesn't look like an MSX font (space should be blank, A and 0 drawn)".into());
    }
    Ok(BitmapFont::new(6, 8, font.to_vec()))
}

/// The font in an MSX BIOS ROM (16 KiB or more; `CGTABL` at `$0004`), or a
/// raw 2 KiB font file.
pub fn from_bytes(data: &[u8]) -> Result<BitmapFont, String> {
    if data.len() == 2048 {
        return font_at(data);
    }
    if data.len() < 16 * 1024 {
        return Err(format!(
            "{} bytes is neither an MSX BIOS ROM nor a 2 KiB font",
            data.len()
        ));
    }
    let at = usize::from(u16::from_le_bytes([data[4], data[5]]));
    font_at(data.get(at..).ok_or("its font pointer is past the end")?)
        .map_err(|e| format!("no MSX font at the BIOS's font pointer: {e}"))
}

pub fn load(path: &Path) -> std::io::Result<BitmapFont> {
    from_bytes(&std::fs::read(path)?).map_err(std::io::Error::other)
}

/// Where an MSX BIOS is looked for: `$NIGHTCARRIER_MSX_ROM`, NightCarrier's
/// data folder, openMSX's system ROM folder.
pub fn search_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(p) = std::env::var_os("NIGHTCARRIER_MSX_ROM") {
        paths.push(PathBuf::from(p));
    }
    if let Some(d) = nightcarrier_core::paths::data_dir() {
        paths.push(d.join("msx").join("msx.rom"));
    }
    if let Some(home) = nightcarrier_core::paths::home() {
        let roms = home.join(".openMSX").join("share").join("systemroms");
        paths.push(roms.join("msx2.rom"));
        paths.push(roms.join("msx.rom"));
    }
    paths
}

pub fn find() -> Option<(PathBuf, BitmapFont)> {
    search_paths()
        .into_iter()
        .find_map(|p| load(&p).ok().map(|f| (p, f)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_font() -> Vec<u8> {
        let mut f = vec![0u8; 2048];
        for c in [b'A', b'0'] {
            f[usize::from(c) * 8 + 3] = 0x70;
        }
        f
    }

    #[test]
    fn reads_a_bios_or_a_font_file() {
        let font = fake_font();
        let f = from_bytes(&font).unwrap();
        assert_eq!((f.width, f.height, f.glyph_count()), (6, 8, 256));
        let mut rom = vec![0u8; 32 * 1024];
        rom[4..6].copy_from_slice(&0x1BBFu16.to_le_bytes());
        rom[0x1BBF..0x1BBF + 2048].copy_from_slice(&font);
        let f = from_bytes(&rom).unwrap();
        assert_eq!(f.row(u16::from(b'A'), 3), 0x70);
    }

    #[test]
    fn refuses_other_files() {
        assert!(from_bytes(&[0; 100]).is_err());
        assert!(from_bytes(&vec![0; 2048]).is_err(), "all blank");
        let mut rom = vec![0u8; 32 * 1024];
        rom[4..6].copy_from_slice(&0xFFF0u16.to_le_bytes());
        assert!(from_bytes(&rom).is_err(), "pointer past the end");
    }

    #[test]
    fn builtin_font_is_complete() {
        let f = builtin();
        let blank = |g: u16| (0..8).all(|y| f.row(g, y) == 0);
        assert!(blank(0x20) && blank(0x7F) && blank(0xFF));
        let missing: Vec<u16> = (0x01..0xFF)
            .filter(|&g| g != 0x20 && g != 0x7F && blank(g))
            .collect();
        assert!(missing.is_empty(), "{missing:x?}");
    }
}
