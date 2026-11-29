//! Host text → ATASCII for "Paste to BBS".

use crate::atascii::EOL;
use crate::export::char_atascii;

/// Returns the bytes and how many characters had no ATASCII equivalent.
/// Line endings become EOL; graphics from *Copy as text* map back.
pub fn to_atascii(text: &str) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(text.len());
    let mut skipped = 0;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let b = match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                Some(EOL)
            }
            '\n' => Some(EOL),
            '\t' | '\u{a0}' => Some(b' '),
            '“' | '”' => Some(b'"'),
            '‘' | '’' | '`' => Some(b'\''),
            '–' | '—' => Some(b'-'),
            '{' => Some(b'('),
            '}' => Some(b')'),
            '~' => Some(b'-'),
            '…' => {
                out.extend_from_slice(b"..");
                Some(b'.')
            }
            // Characters the editor would obey: keep the visible ones out.
            '↰' | '◀' | '▶' | '␛' | '↑' | '↓' | '←' | '→' => None,
            _ => char_atascii(ch),
        };
        match b {
            Some(b) => out.push(b),
            None => skipped += 1,
        }
    }
    (out, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_line_endings() {
        assert_eq!(to_atascii("Hi\r\nthere\n").0, b"Hi\x9bthere\x9b");
    }

    #[test]
    fn graphics_map_back_and_unknowns_are_counted() {
        let (b, skipped) = to_atascii("♥━ “x” €");
        assert_eq!(b, b"\x00\x12 \"x\" ");
        assert_eq!(skipped, 1);
    }

    #[test]
    fn control_lookalikes_are_not_sent() {
        let (b, skipped) = to_atascii("a↑b");
        assert_eq!((b, skipped), (b"ab".to_vec(), 1));
    }
}
