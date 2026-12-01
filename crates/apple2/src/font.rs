//! Apple II character ROM loading and the cell → glyph mapping.
//!
//! The Apple's characters live in its copyrighted video ROM, so NightCarrier
//! never bundles them. A ROM loads at runtime; without one, the built-in
//! font ([`builtin`]) is used (Unscii, public domain, plus NightCarrier's
//! own MouseText).
//!
//! NightCarrier's font order: glyphs `$00`–`$1F` are MouseText, `$20`–`$7F`
//! ASCII, and `$80`–`$FF` inverse-video copies of the first 128.

use std::path::{Path, PathBuf};

use nightcarrier_core::{Attrs, BitmapFont, Cell};

use crate::firmware::MOUSETEXT;

/// One character set: 256 screen codes × 8 rows.
const SET_SIZE: usize = 2048;

/// Build a font from a video ROM image: 2 KiB (one set) or a 4 / 8 KiB
/// IIe or IIc ROM, whose first 2 KiB is the US set.
///
/// In the ROM each screen code has 8 bytes, one per pixel row, with 7
/// pixels in bits 0–6. Normal-video characters are at screen codes
/// `$80`–`$FF`, MouseText (enhanced IIe, IIc) at `$40`–`$5F`. ROMs differ
/// in whether a set bit is lit and which end of the byte is the left, so
/// both are worked out from the glyphs themselves: the space must be blank
/// and the top of an `L` is on its left. A ROM without MouseText gets the
/// built-in MouseText glyphs.
pub fn from_bytes(data: &[u8]) -> Option<BitmapFont> {
    if !matches!(data.len(), SET_SIZE | 4096 | 8192) {
        return None;
    }
    let rom = &data[..SET_SIZE];
    let raw = |code: usize, y: usize| rom[code * 8 + y] & 0x7F;
    let space = (0..8).map(|y| raw(0xA0, y)).collect::<Vec<_>>();
    let invert = if space.iter().all(|&r| r == 0) {
        false
    } else if space.iter().all(|&r| r == 0x7F) {
        true
    } else {
        return None;
    };
    let row = |code: usize, y: usize| {
        let r = raw(code, y);
        if invert { !r & 0x7F } else { r }
    };
    // The letter L: a lone pixel at the top, a full stroke at the bottom.
    let l: Vec<u8> = (0..8).map(|y| row(0xCC, y)).filter(|&r| r != 0).collect();
    let (&top, &bottom) = (l.first()?, l.last()?);
    let flip = if top.trailing_zeros() == bottom.trailing_zeros() {
        false
    } else if top.leading_zeros() == bottom.leading_zeros() {
        true
    } else {
        return None;
    };
    // Bit 7 leftmost, 7 pixels wide.
    let pixels = |r: u8| {
        (0..7).fold(0u8, |out, x| {
            let bit = if flip { 6 - x } else { x };
            if r & (1 << bit) != 0 {
                out | (0x80 >> x)
            } else {
                out
            }
        })
    };
    let glyph = |code: usize| -> [u8; 8] { std::array::from_fn(|y| pixels(row(code, y))) };
    // MouseText, unless these codes just hold more inverse or flashing
    // capitals (the original IIe).
    let has_mousetext = (0..32).any(|n| {
        let g = glyph(0x40 + n);
        g != glyph(n) && g != glyph(0xC0 + n).map(|r| !r & 0xFE)
    });
    let builtin = crate::unscii::GLYPHS;
    let mut glyphs: Vec<[u8; 8]> = (0..128)
        .map(|c| match c {
            0x00..=0x1F if has_mousetext => glyph(0x40 + c),
            0x00..=0x1F => builtin[c].map(|r| r & 0xFE),
            _ => glyph(0x80 | c),
        })
        .collect();
    let inverse: Vec<[u8; 8]> = glyphs.iter().map(|g| g.map(|r| !r & 0xFE)).collect();
    glyphs.extend(inverse);
    Some(BitmapFont::new(7, 8, glyphs.concat()))
}

/// The built-in font (Unscii, public domain), with inverse-video copies.
pub fn builtin() -> BitmapFont {
    let glyphs = crate::unscii::GLYPHS;
    let mut data = glyphs.as_flattened().to_vec();
    data.extend(glyphs.as_flattened().iter().map(|b| !b));
    BitmapFont::new(8, 8, data)
}

pub fn load(path: &Path) -> std::io::Result<BitmapFont> {
    let data = std::fs::read(path)?;
    from_bytes(&data).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} is not an Apple II video ROM (2, 4 or 8 KiB)",
                path.display()
            ),
        )
    })
}

/// Well-known locations, in search order. `$NIGHTCARRIER_APPLE2_ROM` first,
/// then NightCarrier's data folder, then unpacked MAME ROM sets.
pub fn search_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("NIGHTCARRIER_APPLE2_ROM") {
        v.push(PathBuf::from(p));
    }
    if let Some(data) = nightcarrier_core::paths::data_dir() {
        v.push(data.join("apple2").join("video.rom"));
    }
    let mut dirs = Vec::new();
    if let Some(home) = nightcarrier_core::paths::home() {
        dirs.push(home.join(".mame/roms"));
        dirs.push(home.join("mame/roms"));
    }
    if !cfg!(windows) {
        dirs.push(PathBuf::from("/usr/share/mame/roms"));
        dirs.push(PathBuf::from("/usr/local/share/games/mame/roms"));
    }
    for d in dirs {
        for (set, file) in [
            ("apple2ee", "342-0265-a.chr"),
            ("apple2c", "341-0265-a.chr"),
            ("apple2e", "342-0133-a.chr"),
        ] {
            v.push(d.join(set).join(file));
        }
    }
    v
}

pub fn find() -> Option<(PathBuf, BitmapFont)> {
    search_paths()
        .into_iter()
        .find_map(|p| load(&p).ok().map(|f| (p, f)))
}

/// Glyph for a cell (see the module notes for the order).
pub fn glyph_index(cell: &Cell) -> Option<u16> {
    match cell.code {
        0 => None,
        c if c >= MOUSETEXT => Some((c - MOUSETEXT) as u16 & 0x1F),
        c => {
            let i = c as u16 & 0x7F;
            Some(if cell.attrs.contains(Attrs::REVERSE) {
                i | 0x80
            } else {
                i
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_font_has_every_character() {
        let f = builtin();
        assert_eq!((f.width, f.height, f.glyph_count()), (8, 8, 256));
        let blank = |g: u16| (0..8).all(|y| f.row(g, y) == 0);
        assert_eq!((0..128).filter(|&g| blank(g)).collect::<Vec<_>>(), [0x20]);
        assert!((0..128).all(|g| (0..8).all(|y| f.row(g, y) == !f.row(g + 128, y))));
    }

    /// A made-up ROM in the given convention: space blank, `L` a stroke
    /// down the left and along the bottom, `A` a filled block, MouseText
    /// `$40` a single dot.
    fn rom(lit_is_one: bool, bit0_left: bool, mousetext: bool) -> Vec<u8> {
        let left = if bit0_left { 0x01 } else { 0x40 };
        let mut glyphs = vec![[0u8; 8]; 256];
        glyphs[0xCC] = [left, left, left, left, left, left, 0x7F, 0];
        glyphs[0xC1] = [0x7F; 8];
        if mousetext {
            glyphs[0x40][3] = left;
        } else {
            for n in 0..32 {
                glyphs[0x40 + n] = glyphs[0xC0 + n].map(|r| !r & 0x7F);
            }
        }
        let mut data: Vec<u8> = glyphs.concat();
        if !lit_is_one {
            data.iter_mut().for_each(|b| *b = !*b & 0x7F);
        }
        data.extend(vec![0xAA; 2048]); // a second language set
        data
    }

    #[test]
    fn roms_in_either_convention() {
        for lit in [true, false] {
            for bit0 in [true, false] {
                let f = from_bytes(&rom(lit, bit0, true)).expect("a ROM");
                assert_eq!((f.width, f.glyph_count()), (7, 256));
                assert_eq!(f.row(b'L' as u16, 0), 0x80, "{lit} {bit0}");
                assert_eq!(f.row(b'L' as u16, 6), 0xFE);
                assert_eq!(f.row(b'A' as u16, 0), 0xFE);
                assert_eq!(f.row(b' ' as u16, 0), 0);
                assert_eq!(f.row(0x80 | b' ' as u16, 0), 0xFE, "inverse space");
                assert_eq!(f.row(0, 3), 0x80, "the ROM's MouseText");
            }
        }
    }

    #[test]
    fn rom_without_mousetext_uses_the_builtin_one() {
        let f = from_bytes(&rom(true, true, false)).unwrap();
        assert_eq!(f.row(0, 3), crate::unscii::GLYPHS[0][3] & 0xFE);
    }

    #[test]
    fn other_files_are_refused() {
        assert!(from_bytes(&[0; 1024]).is_none());
        assert!(from_bytes(&[0x55; 2048]).is_none(), "no blank space");
        assert!(from_bytes(&[0; 4096]).is_none(), "no L");
    }

    #[test]
    fn glyphs() {
        let cell = |code, attrs| Cell {
            code,
            attrs,
            ..Cell::EMPTY
        };
        assert_eq!(glyph_index(&cell(0x41, Attrs::NONE)), Some(0x41));
        assert_eq!(glyph_index(&cell(0x41, Attrs::REVERSE)), Some(0xC1));
        assert_eq!(glyph_index(&cell(MOUSETEXT + 3, Attrs::NONE)), Some(3));
        assert_eq!(glyph_index(&Cell::EMPTY), None);
    }
}
