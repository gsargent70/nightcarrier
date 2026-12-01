//! The Atari ST's character set and font (MACH-13).
//!
//! The font comes from the user's TOS ROM (or EmuTOS, which Hatari
//! installs): its "8x16 system font", found by name. Otherwise a built-in
//! font is used, made from Unscii's PC glyphs (public domain) by
//! `tools/unscii-fonts/extract_unscii.py`; characters the ST has and the
//! PC doesn't are built from them where possible (accented letters, Ø),
//! and the rest (Hebrew, ĳ, œ, ©, ®, ™, …) show a small box.

use std::path::{Path, PathBuf};

use nightcarrier_core::BitmapFont;

/// The ST character set as Unicode (Unicode's ATARIST mapping); `$00`–`$1F`
/// are the ST's symbols, which the VT52 console never prints.
#[rustfmt::skip]
pub const TABLE: [char; 256] = [
    ' ', '⇧', '⇩', '⇨', '⇦', '🮽', '🮾', '🮿', '✓', '🕒', '🔔', '♪', '␌', '␍', ' ', ' ',
    '🯰', '🯱', '🯲', '🯳', '🯴', '🯵', '🯶', '🯷', '🯸', '🯹', 'ə', '␛', ' ', ' ', ' ', ' ',
    ' ', '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    '@', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O',
    'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '[', '\\', ']', '^', '_',
    '`', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '{', '|', '}', '~', '⌂',
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', 'ß', 'ƒ',
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»',
    'ã', 'õ', 'Ø', 'ø', 'œ', 'Œ', 'À', 'Ã', 'Õ', '¨', '´', '†', '¶', '©', '®', '™',
    'ĳ', 'Ĳ', 'א', 'ב', 'ג', 'ד', 'ה', 'ו', 'ז', 'ח', 'ט', 'י', 'כ', 'ל', 'מ', 'נ',
    'ס', 'ע', 'פ', 'צ', 'ק', 'ר', 'ש', 'ת', 'ן', 'ך', 'ם', 'ף', 'ץ', '§', '∧', '∞',
    'α', 'β', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∮', 'ϕ', '∈', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '³', '¯',
];

/// The built-in ST font (8 × 16).
pub fn builtin() -> BitmapFont {
    let mut data = Vec::with_capacity(256 * 16);
    for g in crate::st_font::GLYPHS.iter() {
        data.extend_from_slice(g);
    }
    BitmapFont::new(8, 16, data)
}

/// The name TOS (and EmuTOS) give the 8 × 16 font.
const FONT_NAME: &[u8] = b"8x16 system font";

fn be16(rom: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes([
        *rom.get(at)?,
        *rom.get(at + 1)?,
    ])))
}

fn be32(rom: &[u8], at: usize) -> Option<usize> {
    let b = rom.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// The 8 × 16 font in a TOS ROM image: a GEM font header named
/// "8x16 system font" with 256 characters, 256-byte-wide rows and 16 rows,
/// its data at an address inside the ROM (TOS 1.x sits at `$FC0000`,
/// 2.x / 4.x and EmuTOS at `$E00000`: both multiples of the ROM's size).
pub fn from_rom(rom: &[u8]) -> Result<BitmapFont, String> {
    if rom.len() < 64 * 1024 || !rom.len().is_multiple_of(64 * 1024) {
        return Err(format!(
            "{} bytes isn't a TOS ROM (192, 256 or 512 KiB)",
            rom.len()
        ));
    }
    let bad = || "no 8 × 16 system font in it; is it a TOS ROM?".to_string();
    let mut from = 0;
    while let Some(i) = rom[from..]
        .windows(FONT_NAME.len())
        .position(|w| w == FONT_NAME)
    {
        let name = from + i;
        from = name + 1;
        let Some(header) = name.checked_sub(4) else {
            continue;
        };
        let field = |off| be16(rom, header + off);
        let (Some(first), Some(last), Some(width), Some(height)) =
            (field(36), field(38), field(80), field(82))
        else {
            continue;
        };
        let Some(data) = be32(rom, header + 76) else {
            continue;
        };
        if (first, last, width, height) != (0, 255, 256, 16) {
            continue;
        }
        let at = data % rom.len();
        let Some(bytes) = rom.get(at..at + 256 * 16) else {
            continue;
        };
        // Rows of 256 bytes (one per character) → glyph-major.
        let mut glyphs = vec![0u8; 256 * 16];
        for c in 0..256 {
            for y in 0..16 {
                glyphs[c * 16 + y] = bytes[y * 256 + c];
            }
        }
        return Ok(BitmapFont::new(8, 16, glyphs));
    }
    Err(bad())
}

pub fn load(path: &Path) -> std::io::Result<BitmapFont> {
    let rom = std::fs::read(path)?;
    from_rom(&rom).map_err(std::io::Error::other)
}

/// Where a TOS ROM is looked for: `$NIGHTCARRIER_TOS_ROM`, NightCarrier's
/// data folder, Hatari's (which may hold EmuTOS).
pub fn search_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(p) = std::env::var_os("NIGHTCARRIER_TOS_ROM") {
        paths.push(PathBuf::from(p));
    }
    if let Some(d) = nightcarrier_core::paths::data_dir() {
        paths.push(d.join("atarist").join("tos.img"));
    }
    if let Some(home) = nightcarrier_core::paths::home() {
        paths.push(home.join(".hatari").join("tos.img"));
        paths.push(home.join(".config").join("hatari").join("tos.img"));
    }
    paths.push(PathBuf::from("/usr/share/hatari/tos.img"));
    paths.push(PathBuf::from("/usr/share/hatari/etos1024k.img"));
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

    /// A made-up 192 KiB ROM at `$FC0000` with a font header and data.
    fn fake_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 192 * 1024];
        let header = 0x1000;
        rom[header + 4..header + 4 + FONT_NAME.len()].copy_from_slice(FONT_NAME);
        rom[header + 38..header + 40].copy_from_slice(&255u16.to_be_bytes());
        let data = 0x2000usize;
        rom[header + 76..header + 80].copy_from_slice(&(0xFC0000 + data as u32).to_be_bytes());
        rom[header + 80..header + 82].copy_from_slice(&256u16.to_be_bytes());
        rom[header + 82..header + 84].copy_from_slice(&16u16.to_be_bytes());
        // Character 'A': row y = y.
        for y in 0..16 {
            rom[data + y * 256 + 0x41] = y as u8;
        }
        rom
    }

    #[test]
    fn reads_the_font_from_a_rom() {
        let f = from_rom(&fake_rom()).unwrap();
        assert_eq!((f.width, f.height, f.glyph_count()), (8, 16, 256));
        assert_eq!(f.row(0x41, 5), 5);
        assert_eq!(f.row(0x42, 5), 0);
    }

    #[test]
    fn refuses_other_files() {
        assert!(from_rom(&[0; 100]).is_err());
        assert!(from_rom(&vec![0; 192 * 1024]).is_err());
        // The name, but a header that doesn't describe an 8 × 16 font.
        let mut rom = fake_rom();
        rom[0x1000 + 82] = 0;
        rom[0x1000 + 83] = 8;
        assert!(from_rom(&rom).is_err());
    }

    #[test]
    fn builtin_font_is_complete() {
        let f = builtin();
        assert_eq!(f.glyph_count(), 256);
        let blank = |g: u16| (0..16).all(|y| f.row(g, y) == 0);
        assert!(blank(0x20));
        assert!(
            (0x21..=0xFF).all(|g| !blank(g)),
            "every printable glyph drawn"
        );
    }
}
