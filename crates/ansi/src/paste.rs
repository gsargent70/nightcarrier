//! Host text → CP437 for "Paste to BBS".

use crate::cp437;

/// Returns the bytes and how many characters had no CP437 equivalent.
/// Line endings become CR (what the Enter key sends).
pub fn to_cp437(text: &str) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(text.len());
    let mut skipped = 0;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let b = match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                Some(0x0D)
            }
            '\n' => Some(0x0D),
            '\t' => Some(0x09),
            '“' | '”' => Some(b'"'),
            '‘' | '’' => Some(b'\''),
            '–' | '—' => Some(b'-'),
            '…' => {
                out.extend_from_slice(b"..");
                Some(b'.')
            }
            _ => cp437::from_char(ch),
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
    fn converts_and_counts() {
        assert_eq!(to_cp437("Héllo\r\n╔═╗").0, b"H\x82llo\r\xc9\xcd\xbb");
        assert_eq!(to_cp437("a€b").1, 1);
    }
}
