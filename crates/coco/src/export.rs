//! Selection export and the no-font fallback characters.

use nightcarrier_core::{Cell, Row};

use crate::COLS;

/// The sixteen block shapes, by their four low bits.
const BLOCKS: [char; 16] = [
    ' ', '▗', '▖', '▄', '▝', '▐', '▞', '▟', '▘', '▚', '▌', '▙', '▀', '▜', '▛', '█',
];

pub fn fallback_char(cell: &Cell) -> char {
    match cell.code {
        0 => ' ',
        c @ 0x20..=0x7E => char::from(c as u8),
        c => BLOCKS[(c & 0x0F) as usize],
    }
}

/// Plain text: one line per row, trailing blanks trimmed.
pub fn to_text(rows: &[Row]) -> String {
    let mut s = String::new();
    for row in rows {
        let line: String = row.cells.iter().map(fallback_char).collect();
        s.push_str(line.trim_end());
        s.push('\n');
    }
    s
}

/// The bytes that draw these rows. Rows end with CR LF, except full ones
/// (the cursor has already wrapped) and the last.
pub fn to_stream(rows: &[Row]) -> Vec<u8> {
    let length = |r: &Row| {
        r.cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |i| i + 1)
    };
    let used = rows
        .iter()
        .rposition(|r| length(r) > 0)
        .map_or(0, |i| i + 1);
    let mut out = Vec::new();
    for (i, row) in rows[..used].iter().enumerate() {
        let len = length(row);
        out.extend(row.cells[..len].iter().map(|c| match c.code {
            0 => b' ',
            code => code as u8,
        }));
        if i + 1 < used && len < COLS {
            out.extend(b"\r\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ROWS, interp::Interpreter};
    use nightcarrier_core::Screen;

    fn screen(bytes: &[u8]) -> Vec<Row> {
        let mut s = Screen::new(COLS, ROWS, true);
        Interpreter::new(9).feed(bytes, &mut s);
        s.viewport_rows()
    }

    #[test]
    fn stream_reproduces_the_screen() {
        let mut input = b"Hello\r\n\r\n".to_vec();
        input.extend(0x80..=0xFF);
        input.extend(b"after\r\nend");
        let rows = screen(&input);
        assert_eq!(screen(&to_stream(&rows)), rows);
    }

    #[test]
    fn text() {
        let rows = screen(b"Hi ^_ \x86\xff  \r\nok");
        assert_eq!(to_text(&rows[..2]), "Hi ^_ ▞█\nok\n");
    }
}
