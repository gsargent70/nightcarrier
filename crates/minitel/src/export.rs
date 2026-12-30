//! Selection export: plain text and the Minitel's own byte stream.

use nightcarrier_core::{Attrs, Cell, Row};
use nightcarrier_viewdata::export::sextant;

use crate::font::char_of;
use crate::keymap;
use crate::page::{
    self, COLS, CONCEALED, DELIMITER, HIDDEN, INVERSE, MOSAIC, ROWS, SEPARATED, SLOT_MASK,
    ZONE_LINE,
};

/// What a cell shows, as Unicode.
pub fn fallback_char(cell: &Cell) -> char {
    let slot = (cell.code & SLOT_MASK) as u8;
    if cell.is_empty() || cell.code & HIDDEN != 0 {
        ' '
    } else if cell.code & MOSAIC != 0 {
        sextant(usize::from(slot & 63))
    } else {
        char_of(slot)
    }
}

/// Plain text: one line per row, trailing blanks trimmed. Enlarged words
/// appear once, on their lower row, without gaps between the letters.
pub fn to_text(rows: &[Row]) -> String {
    let mut s = String::new();
    for row in rows.iter().filter(|r| !r.separator) {
        let line: String = row
            .cells
            .iter()
            .filter_map(|c| match page::part(c.code) {
                0 | 2 | 3 | 7 => Some(fallback_char(c)),
                1 | 5 | 6 => Some(' '),
                _ => None,
            })
            .collect();
        s.push_str(line.trim_end());
        s.push('\n');
    }
    s
}

/// The bytes that draw `rows` again. A whole page keeps its place, row 0
/// included; anything shorter starts on row 1.
pub fn to_stream(rows: &[Row]) -> Vec<u8> {
    let mut out = Vec::new();
    for (n, page) in rows.split(|r| r.separator).enumerate() {
        let mut row_number = usize::from(page.len() < ROWS);
        if n > 0 {
            out.push(0x0C);
        }
        for (i, row) in page.iter().enumerate() {
            if row_number == ROWS {
                out.push(0x0C);
                row_number = 1;
            }
            row_stream(row, page.get(i + 1), row_number as u8, &mut out);
            row_number += 1;
        }
    }
    out
}

fn is_blank(c: &Cell) -> bool {
    c.is_empty()
        || c.code & (MOSAIC | SLOT_MASK | CONCEALED | SEPARATED) == MOSAIC
            && c.bg == 0
            && c.fg == 7
            && c.attrs == Attrs::NONE
}

fn row_stream(row: &Row, below: Option<&Row>, number: u8, out: &mut Vec<u8>) {
    let cells = &row.cells[..row.cells.len().min(COLS)];
    let Some(last) = cells.iter().rposition(|c| !is_blank(c)) else {
        return;
    };
    out.extend([0x1F, 0x40 + number, 0x41]);
    // What the terminal has after US.
    let (mut fg, mut flash, mut inverse, mut size) = (7u8, false, false, 0x4Cu8);
    let (mut mosaic, mut separated, mut bg) = (false, false, 0u8);
    let mut skip = 0;
    for (c, cell) in cells[..=last].iter().enumerate() {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        let part = page::part(cell.code);
        // The top of a tall character comes with its bottom row.
        let has_bottom = |bottom: usize| {
            below
                .and_then(|b| b.cells.get(c))
                .is_some_and(|b| page::part(b.code) == bottom)
        };
        if matches!(part, 1 | 5 | 6) && has_bottom(if part == 1 { 2 } else { part + 2 }) {
            out.push(0x09);
            continue;
        }
        let is_mosaic = cell.is_empty() || cell.code & MOSAIC != 0;
        let inverted = cell.code & INVERSE != 0;
        let (ink, paper) = if inverted {
            (cell.bg, cell.fg)
        } else {
            (cell.fg, cell.bg)
        };
        let (ink, paper) = if cell.is_empty() {
            (7, 0)
        } else {
            (ink, paper)
        };
        if is_mosaic != mosaic {
            out.push(if is_mosaic { 0x0E } else { 0x0F });
            mosaic = is_mosaic;
            separated = false;
            if is_mosaic {
                size = 0x4C;
                inverse = false;
            }
        }
        let mut esc = |b: u8| out.extend([0x1B, b]);
        if ink != fg {
            esc(0x40 + ink);
            fg = ink;
        }
        let blinks = cell.attrs.contains(Attrs::BLINK);
        if blinks != flash {
            esc(if blinks { 0x48 } else { 0x49 });
            flash = blinks;
        }
        if is_mosaic {
            if paper != bg {
                esc(0x50 + paper);
                bg = paper;
            }
            let sep = cell.code & SEPARATED != 0;
            if sep != separated {
                esc(if sep { 0x5A } else { 0x59 });
                separated = sep;
            }
            let bits = (cell.code & 63) as u8;
            out.push(if bits < 32 { bits + 0x20 } else { bits + 0x40 });
            continue;
        }
        let new_size = match part {
            2 => 0x4D,
            3 => 0x4E,
            7 => 0x4F,
            _ => 0x4C,
        };
        if new_size != size {
            esc(new_size);
            size = new_size;
        }
        if inverted != inverse {
            esc(if inverted { 0x5D } else { 0x5C });
            inverse = inverted;
        }
        if matches!(part, 3 | 7) {
            skip = 1;
        }
        if cell.code & DELIMITER != 0 {
            esc(0x50 + paper);
            bg = paper;
            esc(if cell.code & ZONE_LINE != 0 {
                0x5A
            } else {
                0x59
            });
            esc(if cell.code & CONCEALED != 0 {
                0x58
            } else {
                0x5F
            });
            out.push(b' ');
            continue;
        }
        match (cell.code & SLOT_MASK) as u8 {
            slot if slot < 96 => out.push(slot + 0x20),
            slot => out.extend(keymap::encode(char_of(slot)).unwrap_or_else(|| b" ".to_vec())),
        }
    }
}
