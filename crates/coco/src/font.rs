//! The built-in CoCo font and the cell → glyph mapping.
//!
//! The CoCo's letters are inside its video chip, so there's no ROM file to
//! load. These are Unscii's (public domain), set in the chip's 8 × 12
//! cells, with NightCarrier's own arrows. Glyphs `$00`–`$0F` are the block
//! graphics, `$20`–`$7E` ASCII, and `$80`–`$FF` inverse copies of them all.

use nightcarrier_core::{Attrs, BitmapFont, Cell};

pub const WIDTH: u8 = 8;
pub const HEIGHT: u8 = 12;

/// Added to a glyph's number for its inverse.
pub const INVERSE: u16 = 0x80;

/// Rows above the letters, as in the chip's own cells.
const TOP: usize = 3;

/// Where ASCII has `^` and `_` the CoCo has arrows.
const UP_ARROW: [u8; 8] = [0x18, 0x3C, 0x7E, 0x18, 0x18, 0x18, 0x18, 0x00];
const LEFT_ARROW: [u8; 8] = [0x00, 0x10, 0x30, 0x7E, 0x30, 0x10, 0x00, 0x00];

pub fn build() -> BitmapFont {
    let letters = nightcarrier_apple2::font::builtin();
    let mut data = Vec::with_capacity(256 * usize::from(HEIGHT));
    for glyph in 0..0x80u16 {
        let mut rows = [0u8; HEIGHT as usize];
        match glyph {
            0x00..=0x0F => {
                let half = |left: u16, right: u16| {
                    (if glyph & left != 0 { 0xF0 } else { 0 })
                        | (if glyph & right != 0 { 0x0F } else { 0 })
                };
                rows[..6].fill(half(8, 4));
                rows[6..].fill(half(2, 1));
            }
            0x5E => rows[TOP..TOP + 8].copy_from_slice(&UP_ARROW),
            0x5F => rows[TOP..TOP + 8].copy_from_slice(&LEFT_ARROW),
            0x20..=0x7E => {
                for y in 0..8 {
                    rows[TOP + y] = letters.row(glyph, y as u8);
                }
            }
            _ => {}
        }
        data.extend(rows);
    }
    let inverse: Vec<u8> = data.iter().map(|r| !r).collect();
    data.extend(inverse);
    BitmapFont::new(WIDTH, HEIGHT, data)
}

/// Glyph for a cell. Without `lower_case`, `$60`–`$7E` are the characters
/// 32 places before them in inverse, so small letters are inverse capitals.
pub fn glyph_index(cell: &Cell, lower_case: bool) -> Option<u16> {
    let reverse = cell.attrs.contains(Attrs::REVERSE);
    let (glyph, inverse) = match cell.code {
        0 if reverse => (0x20, true),
        0 => return None,
        c @ 0x60..=0x7F if !lower_case => (c as u16 - 0x20, !reverse),
        c @ 0x20..=0x7F => (c as u16, reverse),
        c => (c as u16 & 0x0F, reverse),
    };
    Some(glyph + if inverse { INVERSE } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(code: u32, attrs: Attrs) -> Cell {
        Cell {
            code,
            attrs,
            ..Cell::EMPTY
        }
    }

    #[test]
    fn blocks_are_quarters() {
        let f = build();
        assert_eq!((f.width, f.height, f.glyph_count()), (8, 12, 256));
        // Upper left, upper right, lower left, lower right: bits 3 to 0.
        for (bit, x, y) in [(8, 0, 0), (4, 7, 0), (2, 0, 11), (1, 7, 11)] {
            for (cx, cy) in [(0, 0), (7, 0), (0, 11), (7, 11), (3, 5), (4, 6)] {
                let same = (cx < 4) == (x < 4) && (cy < 6) == (y < 6);
                assert_eq!(f.pixel(bit, cx, cy), same, "{bit} at {cx},{cy}");
            }
        }
        assert!((0..12).all(|y| f.row(15, y) == 0xFF && f.row(0, y) == 0));
    }

    /// What Color BASIC 1.2 and 1.3 put on a real CoCo's screen for each
    /// character, read from their ROMs running in MAME: `$40`–`$7F` is
    /// normal video, `$00`–`$3F` the same characters inverse.
    #[test]
    fn text_matches_color_basic() {
        for code in 0x20..=0x7Eu32 {
            let on_screen = match code {
                0x20..=0x3F => code + 0x40,
                0x40..=0x5F => code,
                _ => code - 0x60,
            };
            // The video chip's own order: `@` to `_`, then space to `?`.
            let character = match on_screen & 0x3F {
                c @ 0..=0x1F => c + 0x40,
                c => c,
            } as u16;
            let inverse = if on_screen < 0x40 { INVERSE } else { 0 };
            assert_eq!(
                glyph_index(&cell(code, Attrs::NONE), false),
                Some(character + inverse),
                "${code:02X}"
            );
        }
    }

    #[test]
    fn glyphs() {
        let f = build();
        let g = |c, l| glyph_index(&cell(c, Attrs::NONE), l);
        assert_eq!(g(0, false), None);
        assert_eq!(g(0x41, false), Some(0x41));
        assert_eq!(g(0x61, false), Some(0xC1));
        assert_eq!(g(0x7E, false), Some(0xDE));
        assert_eq!(g(0x61, true), Some(0x61));
        assert_eq!(g(0xFA, false), Some(0x0A));
        // The cursor's cell is the other way round.
        let r = |c| glyph_index(&cell(c, Attrs::REVERSE), false);
        assert_eq!(
            (r(0), r(0x41), r(0x61)),
            (Some(0xA0), Some(0xC1), Some(0x41))
        );
        for y in 0..12 {
            assert_eq!(f.row(0xC1, y), !f.row(0x41, y));
        }
        // Everything that prints has a shape of its own.
        let shapes: std::collections::HashSet<Vec<u8>> = (0x20..0x7F)
            .map(|c| (0..12).map(|y| f.row(c, y)).collect())
            .collect();
        assert_eq!(shapes.len(), 95);
    }
}
