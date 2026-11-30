//! Fonts (character ROMs or the built-in one) and PETSCII → screen-code
//! mapping.
//!
//! Commodore's character ROMs are copyrighted, so NightCarrier never bundles
//! them. They are loaded at runtime from a user-supplied file (VICE ships
//! them). Without one, the built-in font ([`builtin`]) is used; it comes from
//! Unscii, which is in the public domain.

use std::path::{Path, PathBuf};

use nightcarrier_core::{Attrs, BitmapFont, Cell};

use crate::model::Model;

/// Size of a C64 or VIC-20 character ROM: 2 sets × 256 glyphs × 8 bytes.
pub const CHARGEN_SIZE: usize = 4096;

/// Load a 4 KiB Commodore character ROM (C64 or VIC-20 layout).
pub fn load(path: &Path) -> std::io::Result<BitmapFont> {
    let data = std::fs::read(path)?;
    from_bytes(&data).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{} is not a 4 KiB Commodore character ROM", path.display()),
        )
    })
}

pub fn from_bytes(data: &[u8]) -> Option<BitmapFont> {
    (data.len() == CHARGEN_SIZE).then(|| BitmapFont::new(8, 8, data.to_vec()))
}

/// Load the Plus/4's characters: from its 16 KiB KERNAL ROM (where they
/// sit at offsets `$1000` and `$1400`), a 2 KiB dump of those two sets, or
/// a 4 KiB C64-layout file.
pub fn load_plus4(path: &Path) -> std::io::Result<BitmapFont> {
    let data = std::fs::read(path)?;
    plus4_from_bytes(&data).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} is not a Plus/4 KERNAL ROM (16 KiB) or character set",
                path.display()
            ),
        )
    })
}

/// The TED draws reverse video itself, so the ROM holds 128 characters per
/// set; this adds inverted copies to make the C64 layout (set, reversed
/// set, lower-case set, reversed lower-case set).
pub fn plus4_from_bytes(data: &[u8]) -> Option<BitmapFont> {
    match data.len() {
        16384 => with_reversed_sets(&data[0x1000..0x1800]),
        2048 => with_reversed_sets(data),
        CHARGEN_SIZE => from_bytes(data),
        _ => None,
    }
}

/// The built-in font in `model`'s layout, for when there is no ROM or the
/// user prefers it. All the Commodore machines share its glyphs.
pub fn builtin(model: Model) -> BitmapFont {
    let font = with_reversed_sets(crate::unscii::SETS.as_flattened()).expect("two sets of 128");
    match model {
        Model::C128 => c128_from_bytes(&font.data).expect("a 4 KiB set"),
        _ => font,
    }
}

/// Two 128-character sets (2 KiB) → the C64 layout, adding the reversed
/// copies that the hardware draws itself.
fn with_reversed_sets(sets: &[u8]) -> Option<BitmapFont> {
    if sets.len() != 2048 {
        return None;
    }
    let mut out = Vec::with_capacity(CHARGEN_SIZE);
    for set in sets.chunks(1024) {
        out.extend_from_slice(set);
        out.extend(set.iter().map(|b| !b));
    }
    from_bytes(&out)
}

/// Load a PET character ROM: 2 KiB, upper case and graphics then lower and
/// upper case, 128 characters each (the PET makes reverse video itself).
pub fn load_pet(path: &Path) -> std::io::Result<BitmapFont> {
    let data = std::fs::read(path)?;
    with_reversed_sets(&data).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{} is not a 2 KiB PET character ROM", path.display()),
        )
    })
}

/// The PET ROM search, for the machine registry.
pub fn find_pet() -> Option<(PathBuf, BitmapFont)> {
    search_paths_for(Model::Pet)
        .into_iter()
        .find_map(|p| load_pet(&p).ok().map(|f| (p, f)))
}

/// The Plus/4 ROM search, for the machine registry.
pub fn find_plus4() -> Option<(PathBuf, BitmapFont)> {
    search_paths_for(Model::Plus4)
        .into_iter()
        .find_map(|p| load_plus4(&p).ok().map(|f| (p, f)))
}

/// Well-known locations of a C64 character ROM, in search order.
/// `$NIGHTCARRIER_C64_CHARGEN` takes precedence.
pub fn search_paths() -> Vec<PathBuf> {
    search_paths_for(Model::C64)
}

/// Well-known locations of `model`'s character ROM, in search order:
/// `$NIGHTCARRIER_<ID>_CHARGEN`, then NightCarrier's and VICE's folders.
pub fn search_paths_for(model: Model) -> Vec<PathBuf> {
    let (dir, names) = model.vice_rom();
    let mut v = Vec::new();
    let var = format!("NIGHTCARRIER_{}_CHARGEN", model.rom_id().to_uppercase());
    if let Some(p) = std::env::var_os(var) {
        v.push(PathBuf::from(p));
    }
    if let Some(data) = nightcarrier_core::paths::data_dir() {
        v.push(data.join(model.rom_id()).join("chargen"));
    }
    if cfg!(windows) {
        return v;
    }
    if let Some(home) = nightcarrier_core::paths::home() {
        v.push(home.join(format!(".local/share/vice/{dir}/chargen")));
    }
    for base in ["/usr/share/vice", "/usr/lib/vice", "/usr/local/share/vice"] {
        for name in names {
            v.push(PathBuf::from(base).join(dir).join(name));
        }
    }
    v
}

/// Try [`search_paths`] and return the first ROM that loads.
pub fn find() -> Option<(PathBuf, BitmapFont)> {
    find_for(Model::C64)
}

/// Try [`search_paths_for`] and return the first ROM that loads.
pub fn find_for(model: Model) -> Option<(PathBuf, BitmapFont)> {
    search_paths_for(model)
        .into_iter()
        .find_map(|p| load(&p).ok().map(|f| (p, f)))
}

/// The VIC-20 ROM search, for the machine registry.
pub fn find_vic20() -> Option<(PathBuf, BitmapFont)> {
    find_for(Model::Vic20)
}

/// Load the C128's characters for its 80-column screen: from an 8 KiB C128
/// character ROM (the C128's own set is the second 4 KiB; the first is the
/// C64's), or a 4 KiB C64-layout file.
pub fn load_c128(path: &Path) -> std::io::Result<BitmapFont> {
    let data = std::fs::read(path)?;
    c128_from_bytes(&data).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} is not a C128 character ROM (8 KiB) or a 4 KiB character set",
                path.display()
            ),
        )
    })
}

/// The VDC's pixels are twice as tall as wide, so each row is doubled
/// (8 × 16 cells). Glyphs 512–1023 are underlined copies: the VDC draws
/// underline on the character's last scan line.
pub fn c128_from_bytes(data: &[u8]) -> Option<BitmapFont> {
    let set = match data.len() {
        8192 => &data[CHARGEN_SIZE..],
        CHARGEN_SIZE => data,
        _ => return None,
    };
    let mut out = Vec::with_capacity(CHARGEN_SIZE * 4);
    for underline in [false, true] {
        for glyph in set.chunks(8) {
            for (y, &row) in glyph.iter().enumerate() {
                let row = if underline && y == 7 { 0xFF } else { row };
                out.extend([row, row]);
            }
        }
    }
    Some(BitmapFont::new(8, 16, out))
}

/// The C128 ROM search, for the machine registry.
pub fn find_c128() -> Option<(PathBuf, BitmapFont)> {
    search_paths_for(Model::C128)
        .into_iter()
        .find_map(|p| load_c128(&p).ok().map(|f| (p, f)))
}

/// PETSCII printable byte → screen code (index into a ROM character set).
pub const fn screen_code(b: u8) -> u8 {
    match b {
        0x20..=0x3F => b,
        0x40..=0x5F => b - 0x40,
        0x60..=0x7F => b - 0x20,
        0xA0..=0xBF => b - 0x40,
        0xC0..=0xFE => b - 0x80,
        0xFF => 0x5E,
        _ => 0x20,
    }
}

/// ROM glyph index for a cell: screen code, +128 reversed, +256 lower set.
pub fn glyph_index(cell: &Cell) -> Option<u16> {
    if cell.is_empty() {
        return None;
    }
    let mut i = screen_code(cell.code as u8) as u16;
    if cell.attrs.contains(Attrs::REVERSE) {
        i |= 0x80;
    }
    if cell.attrs.contains(Attrs::ALT_CHARSET) {
        i |= 0x100;
    }
    // Only the C128 sets underline; its font has the underlined copies.
    if cell.attrs.contains(Attrs::UNDERLINE) {
        i |= 0x200;
    }
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn search_paths_per_model() {
        let c64 = search_paths_for(Model::C64);
        assert!(c64.contains(&PathBuf::from("/usr/share/vice/C64/chargen-901225-01.bin")));
        let vic = search_paths_for(Model::Vic20);
        assert!(vic.contains(&PathBuf::from(
            "/usr/share/vice/VIC20/chargen-901460-03.bin"
        )));
        assert!(!vic.iter().any(|p| p.starts_with("/usr/share/vice/C64")));
    }

    #[test]
    fn builtin_font_covers_every_machine() {
        for model in [
            Model::C64,
            Model::Vic20,
            Model::Plus4,
            Model::Pet,
            Model::Pet80,
            Model::C128,
        ] {
            let f = builtin(model);
            let (h, n) = if model == Model::C128 {
                (16, 1024)
            } else {
                (8, 512)
            };
            assert_eq!((f.width, f.height, f.glyph_count()), (8, h, n));
            // Only the two spaces ($20, $60) are blank, in each set.
            let blank = |g: u16| (0..f.height).all(|y| f.row(g, y) == 0);
            let blanks: Vec<u16> = (0..512).filter(|&g| blank(g)).collect();
            assert_eq!(blanks, [0x20, 0x60, 0x120, 0x160]);
            // Reversed copies are inverted.
            assert!((0..128).all(|g| (0..f.height).all(|y| f.row(g, y) == !f.row(g + 128, y))));
        }
    }

    #[test]
    fn builtin_line_art_joins() {
        let f = builtin(Model::C64);
        let top = |g| f.row(g, 0);
        let bottom = |g| f.row(g, 7);
        // Box sides ($65 left, $67 right) meet the corner pieces.
        assert_eq!((bottom(0x4F), top(0x4C)), (0xC0, 0xC0));
        assert_eq!((top(0x65), bottom(0x65)), (0xC0, 0xC0));
        assert_eq!((bottom(0x50), top(0x7A)), (0x03, 0x03));
        assert_eq!((top(0x67), bottom(0x67)), (0x03, 0x03));
        // Their tops and bottoms meet the $63 and $64 bars.
        assert_eq!((top(0x4F), top(0x63), top(0x50)), (0xFF, 0xFF, 0xFF));
        assert_eq!(
            (bottom(0x4C), bottom(0x64), bottom(0x7A)),
            (0xFF, 0xFF, 0xFF)
        );
        // Line pieces meet the cross: vertical, horizontal, corners, tees.
        let cross = 0x5B;
        assert_eq!((top(0x5D), bottom(0x5D)), (top(cross), bottom(cross)));
        for down in [0x70, 0x6E, 0x72, 0x6B, 0x73] {
            assert_eq!(bottom(down), bottom(cross), "{down:02x} down");
        }
        for up in [0x6D, 0x7D, 0x71, 0x6B, 0x73] {
            assert_eq!(top(up), top(cross), "{up:02x} up");
        }
        let edge = |g, bit: u8| {
            (0..8)
                .filter(|&y| f.row(g, y) & bit != 0)
                .collect::<Vec<_>>()
        };
        for right in [0x40, 0x70, 0x6D, 0x6B, 0x71, 0x72] {
            assert_eq!(edge(right, 0x01), edge(cross, 0x01), "{right:02x} right");
        }
        for left in [0x40, 0x6E, 0x7D, 0x73, 0x71, 0x72] {
            assert_eq!(edge(left, 0x80), edge(cross, 0x80), "{left:02x} left");
        }
        // Shades tile: each edge continues the checkerboard.
        assert_ne!(top(0x66), bottom(0x66));
        assert_eq!(f.row(0x5C, 0), top(0x66) & 0xF0);
        assert_eq!((f.row(0x68, 3), f.row(0x68, 7)), (0, bottom(0x66)));
    }

    #[test]
    fn plus4_sets_gain_reversed_copies() {
        let mut kernal = vec![0u8; 16384];
        kernal[0x1000] = 0x3C; // '@', row 0
        kernal[0x1400 + 8] = 0x18; // lower-case set, glyph 1
        let f = plus4_from_bytes(&kernal).unwrap();
        assert_eq!(f.glyph_count(), 512);
        assert_eq!(f.row(0, 0), 0x3C);
        assert_eq!(f.row(128, 0), 0xC3, "reversed copy");
        assert_eq!(f.row(257, 0), 0x18);
        assert_eq!(f.row(385, 0), 0xE7);
        assert!(plus4_from_bytes(&[0; 100]).is_none());
    }

    #[test]
    fn c128_font_is_doubled_with_underlined_copies() {
        let mut rom = vec![0u8; 8192];
        rom[4096 + 8] = 0x18; // C128 set, glyph 1, row 0
        rom[8] = 0x81; // C64 set (not used)
        let f = c128_from_bytes(&rom).unwrap();
        assert_eq!((f.width, f.height, f.glyph_count()), (8, 16, 1024));
        assert_eq!((f.row(1, 0), f.row(1, 1)), (0x18, 0x18));
        assert_eq!(f.row(1, 15), 0);
        assert_eq!(f.row(512 + 1, 15), 0xFF, "underlined copy");
        assert!(c128_from_bytes(&[0; 2048]).is_none());
    }

    #[test]
    fn screen_codes() {
        assert_eq!(screen_code(b'@'), 0x00);
        assert_eq!(screen_code(b'A'), 0x01);
        assert_eq!(screen_code(b' '), 0x20);
        assert_eq!(screen_code(0xC1), 0x41);
        assert_eq!(screen_code(0x61), 0x41);
        assert_eq!(screen_code(0xA0), 0x60);
        assert_eq!(screen_code(0xE0), 0x60);
        assert_eq!(screen_code(0xFF), 0x5E);
    }
}
