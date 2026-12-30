//! The built-in Minitel font, at 12×20 like Viewdata's and sharing its
//! letters (Bedstead's SAA5050 set, CC0) and mosaics. The accents, the
//! rules and the symbols the UK set lacks are drawn here.
//!
//! Every character comes in the four sizes (as nine pieces of one cell
//! each), plain and underlined, and everything again in inverse for the
//! cursor.

use nightcarrier_core::{Attrs, BitmapFont, Cell};
use nightcarrier_viewdata::font::{self as viewdata, Bitmap};

use crate::page::{self, HIDDEN, MOSAIC, SEPARATED, SLOT_MASK, UNDERLINES, ZONE_LINE};

pub const WIDTH: usize = viewdata::WIDTH;
pub const HEIGHT: usize = viewdata::HEIGHT;

/// Characters outside G0, after its 96 slots.
pub const EXTRA: [char; 28] = [
    '£', '§', '←', '→', '↓', '°', '±', '÷', '¼', '½', '¾', 'Œ', 'œ', 'ß', 'à', 'è', 'ù', 'é', 'â',
    'ê', 'î', 'ô', 'û', 'ä', 'ë', 'ï', 'ö', 'ü',
];
/// `ç` follows them.
pub const SLOTS: usize = 96 + EXTRA.len() + 1;

/// Pieces of a character: normal, double height (top, bottom), double
/// width (left, right), double size (top left, top right, bottom left,
/// bottom right).
pub const PARTS: usize = 9;

const TEXT: usize = SLOTS * PARTS;
const MOSAIC_BASE: usize = TEXT * 2;
const HALF: usize = MOSAIC_BASE + 128;
pub const GLYPHS: usize = HALF * 2;

/// The slot of a character the Minitel can show.
pub fn slot_of(ch: char) -> Option<u8> {
    if ch == 'ç' {
        return Some((SLOTS - 1) as u8);
    }
    if let Some(i) = EXTRA.iter().position(|&c| c == ch) {
        return Some((96 + i) as u8);
    }
    (0..96u8).find(|&s| char_of(s) == ch)
}

/// What a slot shows, as Unicode.
pub fn char_of(slot: u8) -> char {
    match slot {
        0x3E => '↑',
        0x40 => '─',
        0x5B => '▏',
        0x5C => '│',
        0x5D => '▕',
        0x5E => '▔',
        0x5F => '█',
        s if s < 96 => char::from(s + 0x20),
        s if usize::from(s) == SLOTS - 1 => 'ç',
        s => EXTRA.get(usize::from(s) - 96).copied().unwrap_or('_'),
    }
}

/// Nine rows of five dots, as `Bedstead` stores them, in a 6×10 cell.
fn dots(rows: [u8; 9]) -> [u8; 10] {
    let mut out = [0; 10];
    out[1..].copy_from_slice(&rows);
    out
}

/// A letter with two rows of accent above it.
fn accented(letter: u8, accent: [u8; 2]) -> [u8; 10] {
    let mut g = viewdata::source(usize::from(letter - 0x20));
    // The i's dot gives way to its accent.
    g[1] = accent[0];
    g[2] = accent[1];
    g
}

const GRAVE: [u8; 2] = [0b01000, 0b00100];
const ACUTE: [u8; 2] = [0b00010, 0b00100];
const CIRCUMFLEX: [u8; 2] = [0b00100, 0b01010];
const DIAERESIS: [u8; 2] = [0b01010, 0b00000];

/// The dots of a character that isn't a rule.
fn drawn(ch: char) -> [u8; 10] {
    let uk = |code: usize| viewdata::source(code - 0x20);
    match ch {
        '#' => uk(0x5F),
        '↑' => uk(0x5E),
        '←' => uk(0x5B),
        '→' => uk(0x5D),
        '£' => uk(0x23),
        '½' => uk(0x5C),
        '¼' => uk(0x7B),
        '¾' => uk(0x7D),
        '÷' => uk(0x7E),
        '[' => dots([14, 8, 8, 8, 8, 8, 14, 0, 0]),
        ']' => dots([14, 2, 2, 2, 2, 2, 14, 0, 0]),
        '\\' => dots([0, 16, 8, 4, 2, 1, 0, 0, 0]),
        '↓' => dots([0, 4, 4, 21, 14, 4, 0, 0, 0]),
        '°' => dots([6, 9, 9, 6, 0, 0, 0, 0, 0]),
        '±' => dots([4, 4, 31, 4, 4, 0, 31, 0, 0]),
        '§' => dots([14, 16, 14, 17, 14, 1, 14, 0, 0]),
        'Œ' => dots([15, 20, 20, 23, 20, 20, 15, 0, 0]),
        'œ' => dots([0, 0, 10, 21, 23, 20, 11, 0, 0]),
        'ß' => dots([12, 18, 18, 20, 18, 18, 20, 16, 0]),
        'à' => accented(b'a', GRAVE),
        'è' => accented(b'e', GRAVE),
        'ù' => accented(b'u', GRAVE),
        'é' => accented(b'e', ACUTE),
        'â' => accented(b'a', CIRCUMFLEX),
        'ê' => accented(b'e', CIRCUMFLEX),
        'î' => accented(b'i', CIRCUMFLEX),
        'ô' => accented(b'o', CIRCUMFLEX),
        'û' => accented(b'u', CIRCUMFLEX),
        'ä' => accented(b'a', DIAERESIS),
        'ë' => accented(b'e', DIAERESIS),
        'ï' => accented(b'i', DIAERESIS),
        'ö' => accented(b'o', DIAERESIS),
        'ü' => accented(b'u', DIAERESIS),
        'ç' => {
            let mut g = viewdata::source(usize::from(b'c' - 0x20));
            g[8] = 0b00100;
            g[9] = 0b01100;
            g
        }
        c => uk(c as usize),
    }
}

const FULL_ROW: u16 = 0xFFF0;

/// One character at normal size. The rules reach the cell's edges, so
/// they join up.
fn normal(slot: u8) -> Bitmap {
    let row = |from: usize, to: usize| {
        let mut g = [0u16; HEIGHT];
        g[from..to].fill(FULL_ROW);
        g
    };
    match slot {
        0x3F => row(18, 20),
        0x40 => row(9, 11),
        0x5B => [0xC000; HEIGHT],
        0x5C => [0x0600; HEIGHT],
        0x5D => [0x0030; HEIGHT],
        0x5E => row(0, 2),
        0x5F => [FULL_ROW; HEIGHT],
        s => viewdata::rounded(drawn(char_of(s))),
    }
}

/// The cell-sized piece `part` of `g` stretched to its size.
fn piece(g: &Bitmap, part: usize) -> Bitmap {
    let tall = matches!(part, 1 | 2 | 5..=8);
    let wide = part >= 3;
    let bottom = matches!(part, 2 | 7 | 8);
    let right = matches!(part, 4 | 6 | 8);
    let mut out = [0u16; HEIGHT];
    for (y, row) in out.iter_mut().enumerate() {
        let sy = if tall {
            y / 2 + if bottom { HEIGHT / 2 } else { 0 }
        } else {
            y
        };
        for x in 0..WIDTH {
            let sx = if wide {
                x / 2 + if right { WIDTH / 2 } else { 0 }
            } else {
                x
            };
            if g[sy] & (0x8000 >> sx) != 0 {
                *row |= 0x8000 >> x;
            }
        }
    }
    out
}

/// Build the font: characters by part then slot, the same underlined,
/// joined and separated mosaics, then all of it in inverse.
pub fn build() -> BitmapFont {
    let mut glyphs: Vec<Bitmap> = Vec::with_capacity(GLYPHS);
    for underlined in [false, true] {
        let set: Vec<Bitmap> = (0..SLOTS)
            .map(|s| {
                let mut g = normal(s as u8);
                if underlined {
                    g[18] = FULL_ROW;
                    g[19] = FULL_ROW;
                }
                g
            })
            .collect();
        for part in 0..PARTS {
            glyphs.extend(set.iter().map(|g| piece(g, part)));
        }
    }
    for separated in [false, true] {
        glyphs.extend((0..64).map(|m| viewdata::mosaic(m, separated)));
    }
    for i in 0..glyphs.len() {
        glyphs.push(glyphs[i].map(|r| !r & FULL_ROW));
    }
    let data = glyphs
        .iter()
        .flat_map(|g| g.iter().flat_map(|r| r.to_be_bytes()))
        .collect();
    BitmapFont::new(WIDTH as u8, HEIGHT as u8, data)
}

/// Glyph index for a cell written by [`crate::page::Page`].
pub fn glyph_index(cell: &Cell) -> Option<u16> {
    if cell.is_empty() {
        return None;
    }
    let code = cell.code;
    let slot = (code & SLOT_MASK) as usize;
    let mut i = if code & HIDDEN != 0 {
        0
    } else if code & MOSAIC != 0 {
        MOSAIC_BASE + usize::from(code & SEPARATED != 0) * 64 + (slot & 63)
    } else {
        let lined = code & ZONE_LINE != 0 && code & UNDERLINES != 0;
        usize::from(lined) * TEXT + page::part(code).min(8) * SLOTS + slot.min(SLOTS - 1)
    };
    if cell.attrs.contains(Attrs::REVERSE) {
        i += HALF;
    }
    Some(i as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_has_its_own_character_and_shape() {
        let f = build();
        assert_eq!(f.glyph_count(), GLYPHS);
        let look = |s: usize| (0..20).map(|y| f.wide_row(s as u16, y)).collect::<Vec<_>>();
        for s in 0..SLOTS {
            assert_eq!(slot_of(char_of(s as u8)), Some(s as u8), "slot {s}");
            assert_eq!(look(s).iter().all(|&r| r == 0), s == 0, "slot {s}");
            for t in 0..s {
                assert_ne!(
                    look(s),
                    look(t),
                    "{} and {}",
                    char_of(s as u8),
                    char_of(t as u8)
                );
            }
        }
    }

    #[test]
    fn pieces_make_up_the_enlarged_character() {
        let f = build();
        let a = 33; // "A"
        let at = |part: usize, x: u8, y: u8| f.pixel((part * SLOTS + a) as u16, x, y);
        for y in 0..40u8 {
            for x in 0..24u8 {
                let whole = f.pixel(a as u16, x / 2, y / 2);
                let part = 5 + usize::from(x >= 12) + 2 * usize::from(y >= 20);
                assert_eq!(at(part, x % 12, y % 20), whole, "double size {x},{y}");
            }
        }
        assert_eq!(at(1, 3, 10), f.pixel(a as u16, 3, 5));
        assert_eq!(at(2, 3, 10), f.pixel(a as u16, 3, 15));
        assert_eq!(at(3, 10, 5), f.pixel(a as u16, 5, 5));
        assert_eq!(at(4, 10, 5), f.pixel(a as u16, 11, 5));
    }
}
