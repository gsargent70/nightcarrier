//! Selection export: ANSI (SGR + CP437) and plain Unicode text.

use nightcarrier_core::{Attrs, Cell, DEFAULT_BG, Row};

use crate::cp437::TABLE;

pub fn cell_char(cell: &Cell) -> char {
    if cell.is_empty() {
        ' '
    } else {
        TABLE[cell.code as usize & 0xFF]
    }
}

pub fn to_text(rows: &[Row]) -> String {
    to_text_with(rows, cell_char)
}

/// Plain text with a given cell decoder (CP437 or Latin-1).
pub fn to_text_with(rows: &[Row], decode: fn(&Cell) -> char) -> String {
    let mut s = String::new();
    for row in rows {
        let line: String = row.cells.iter().map(decode).collect();
        s.push_str(line.trim_end());
        s.push('\n');
    }
    s
}

/// ANSI bytes that redraw the rows: SGR codes where the colours change,
/// CR LF between rows (the late wrap makes that safe after a full row).
pub fn to_ansi(rows: &[Row], default_fg: u8) -> Vec<u8> {
    let used = rows
        .iter()
        .rposition(|r| r.cells.iter().any(|c| !c.is_empty()))
        .map_or(0, |i| i + 1);
    let mut out = b"\x1b[0m".to_vec();
    let mut state = (default_fg, DEFAULT_BG, false);
    for (i, row) in rows[..used].iter().enumerate() {
        let len = row
            .cells
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |i| i + 1);
        for cell in &row.cells[..len] {
            let want = if cell.is_empty() {
                (state.0, DEFAULT_BG, false)
            } else {
                (cell.fg, cell.bg, cell.attrs.contains(Attrs::BLINK))
            };
            if want != state {
                out.extend_from_slice(&sgr(want));
                state = want;
            }
            out.push(if cell.is_empty() {
                b' '
            } else {
                cell.code as u8
            });
        }
        if i + 1 < used {
            out.extend_from_slice(b"\r\n");
        }
    }
    out
}

fn sgr((fg, bg, blink): (u8, u8, bool)) -> Vec<u8> {
    let mut codes = vec!["0".to_string()];
    if fg >= 8 {
        codes.push("1".into());
    }
    if blink {
        codes.push("5".into());
    }
    codes.push(format!("{}", 30 + (fg & 7)));
    if bg != DEFAULT_BG {
        codes.push(format!(
            "{}",
            if bg >= 8 { 100 + (bg & 7) } else { 40 + bg }
        ));
    }
    format!("\x1b[{}m", codes.join(";")).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interp::Interpreter;
    use nightcarrier_core::Screen;

    fn parse(bytes: &[u8]) -> Screen {
        let mut i = Interpreter::new(7, 0);
        let mut s = Screen::new(80, 25, true);
        i.feed(bytes, &mut s);
        s
    }

    #[test]
    fn ansi_round_trip() {
        let mut src = b"\x1b[1;33;44mTitle\x1b[0m plain \x1b[5;31mblink\r\n".to_vec();
        src.extend_from_slice(&[0xDB; 80]);
        src.extend_from_slice(b"\r\n\x03 end");
        let a = parse(&src);
        let b = parse(&to_ansi(&a.viewport_rows(), 7));
        assert_eq!(a.rows(), b.rows());
    }

    #[test]
    fn text_is_unicode() {
        let s = parse(b"\xc9\xcd\xbb \x03");
        assert_eq!(to_text(&s.viewport_rows()[..1]), "╔═╗ ♥\n");
    }
}
