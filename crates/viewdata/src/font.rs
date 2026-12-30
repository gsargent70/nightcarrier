//! The built-in teletext font: the SAA5050 character set (from Bedstead,
//! CC0) drawn at 12×20 with the chip's character rounding, plus contiguous
//! and separated mosaics, each in normal, top-half and bottom-half forms
//! for double height.

use nightcarrier_core::{BitmapFont, Cell};

use crate::page::{self, CHAR_MASK, MOSAIC, SEPARATED};
use crate::saa5050::G0;

pub const WIDTH: usize = 12;
pub const HEIGHT: usize = 20;

const ALPHA: usize = 96;
const MOSAICS: usize = 64;
/// First mosaic glyph: after the alpha set's three parts.
const MOSAIC_BASE: usize = ALPHA * 3;
pub const GLYPHS: usize = MOSAIC_BASE + MOSAICS * 3 * 2;

/// A 12×20 glyph, one `u16` per pixel row (bit 15 leftmost).
pub type Bitmap = [u16; HEIGHT];

/// The 6×10 source cell of `G0` glyph `i` as rows of 6 bits (bit 5 left);
/// the top row and left column are blank, as on the chip.
pub fn source(i: usize) -> [u8; 10] {
    let mut rows = [0u8; 10];
    for (y, &bits) in G0[i].iter().enumerate() {
        rows[y + 1] = bits & 0x1F;
    }
    rows
}

/// Double every pixel, then fill the inside corners of diagonals: the
/// SAA5050's character rounding.
pub fn rounded(src: [u8; 10]) -> Bitmap {
    let px = |y: usize, x: usize| y < 10 && x < 6 && src[y] & (0x20 >> x) != 0;
    let mut out = [0u16; HEIGHT];
    let mut set = |y: usize, x: usize| out[y] |= 0x8000 >> x;
    for y in 0..10 {
        for x in 0..6 {
            if px(y, x) {
                for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    set(2 * y + dy, 2 * x + dx);
                }
            }
        }
    }
    for y in 0..9 {
        for x in 0..5 {
            let (a, b, c, d) = (px(y, x), px(y, x + 1), px(y + 1, x), px(y + 1, x + 1));
            if a && d && !b && !c {
                set(2 * y + 1, 2 * x + 2);
                set(2 * y + 2, 2 * x + 1);
            }
            if b && c && !a && !d {
                set(2 * y + 1, 2 * x + 1);
                set(2 * y + 2, 2 * x + 2);
            }
        }
    }
    out
}

/// Mosaic `m` (6 bits: top-left, top-right, middle-left, middle-right,
/// bottom-left, bottom-right) as 2×3 blocks of 6×6, 6×8 and 6×6 pixels.
/// Separated blocks lose their left two columns and bottom two rows.
pub fn mosaic(m: usize, separated: bool) -> Bitmap {
    let bands = [(0, 6), (6, 14), (14, 20)];
    let mut out = [0u16; HEIGHT];
    for (band, &(y0, y1)) in bands.iter().enumerate() {
        for side in 0..2 {
            if m & (1 << (band * 2 + side)) == 0 {
                continue;
            }
            let (mut x0, x1) = (side * 6, side * 6 + 6);
            let mut y1 = y1;
            if separated {
                x0 += 2;
                y1 -= 2;
            }
            for row in out.iter_mut().take(y1).skip(y0) {
                for x in x0..x1 {
                    *row |= 0x8000 >> x;
                }
            }
        }
    }
    out
}

/// The top or bottom half of `g`, stretched to full height.
fn half(g: &Bitmap, bottom: bool) -> Bitmap {
    let start = if bottom { HEIGHT / 2 } else { 0 };
    let mut out = [0u16; HEIGHT];
    for (y, row) in out.iter_mut().enumerate() {
        *row = g[start + y / 2];
    }
    out
}

/// Build the font. Glyph order: alpha normal/top/bottom (96 each), then
/// contiguous mosaics normal/top/bottom (64 each), then separated.
pub fn build() -> BitmapFont {
    let mut glyphs: Vec<Bitmap> = Vec::with_capacity(GLYPHS);
    let alpha: Vec<Bitmap> = (0..ALPHA).map(|i| rounded(source(i))).collect();
    for bottom in [None, Some(false), Some(true)] {
        for g in &alpha {
            glyphs.push(bottom.map_or(*g, |b| half(g, b)));
        }
    }
    for separated in [false, true] {
        let set: Vec<Bitmap> = (0..MOSAICS).map(|m| mosaic(m, separated)).collect();
        for bottom in [None, Some(false), Some(true)] {
            for g in &set {
                glyphs.push(bottom.map_or(*g, |b| half(g, b)));
            }
        }
    }
    let data = glyphs
        .iter()
        .flat_map(|g| g.iter().flat_map(|r| r.to_be_bytes()))
        .collect();
    BitmapFont::new(WIDTH as u8, HEIGHT as u8, data)
}

/// Mosaic number (0–63) of character `c` (0x20–0x3F, 0x60–0x7F).
pub fn mosaic_bits(c: u8) -> usize {
    usize::from(c & 0x1F) | usize::from(c & 0x40) >> 1
}

/// Glyph index for a cell written by [`crate::page::Page`].
pub fn glyph_index(cell: &Cell) -> Option<u16> {
    if cell.is_empty() {
        return None;
    }
    let ch = (cell.code & CHAR_MASK) as u8;
    let part = page::part(cell.code).min(2) as usize;
    let i = if cell.code & MOSAIC != 0 {
        let sep = usize::from(cell.code & SEPARATED != 0);
        MOSAIC_BASE + sep * MOSAICS * 3 + part * MOSAICS + mosaic_bits(ch)
    } else {
        part * ALPHA + usize::from(ch.max(0x20) - 0x20)
    };
    Some(i as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{PART_SHIFT, PART_TOP, WRITTEN};

    #[test]
    fn layout() {
        let f = build();
        assert_eq!(f.glyph_count(), GLYPHS);
        assert_eq!((f.width, f.height), (12, 20));
        // Space is blank; the full mosaic fills the cell.
        assert!((0..20).all(|y| f.wide_row(0, y) == 0));
        let full = glyph_index(&Cell {
            code: WRITTEN | MOSAIC | 0x7F,
            ..Cell::EMPTY
        })
        .unwrap();
        assert!((0..20).all(|y| f.wide_row(full, y) == 0xFFF0));
    }

    #[test]
    fn rounding_smooths_diagonals() {
        // '/' style: pixel at (1,1) and (0,2) in a 6×10 cell.
        let mut src = [0u8; 10];
        src[0] = 0x20 >> 2;
        src[1] = 0x20 >> 1;
        let g = rounded(src);
        assert_eq!(g[1], 0b0001_1100 << 8, "corner filled on the upper row");
        assert_eq!(g[2], 0b0011_1000 << 8, "and on the lower row");
    }

    #[test]
    fn separated_mosaics_have_gaps() {
        let g = mosaic(0x3F, true);
        assert_eq!(g[0], 0b0011_1100_1111_0000);
        assert_eq!(g[4], 0, "gap under the top band");
        assert_eq!(g[19], 0);
    }

    #[test]
    fn double_height_halves() {
        let cell = |part| Cell {
            code: WRITTEN | u32::from(b'A') | (part << PART_SHIFT),
            ..Cell::EMPTY
        };
        let f = build();
        let normal = glyph_index(&cell(0)).unwrap();
        let top = glyph_index(&cell(PART_TOP)).unwrap();
        assert_eq!(top as usize, normal as usize + ALPHA);
        for y in 0..20 {
            assert_eq!(f.wide_row(top, y), f.wide_row(normal, y / 2));
        }
    }
}
