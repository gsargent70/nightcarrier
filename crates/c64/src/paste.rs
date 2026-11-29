//! Host text → PETSCII for "Paste to BBS".
//!
//! The inverse of the text export and of the on-screen
//! fallback glyphs, so text copied out of NightCarrier pastes back as the
//! same PETSCII. Letter case follows the character set currently shown:
//! in lower/upper-case mode `a`→`$41` and `A`→`$C1`; in upper-case/graphics
//! mode both become `$41`, because the shifted codes would be graphics.

/// Convert `text` to PETSCII. Returns the bytes and how many characters
/// had no PETSCII equivalent and were left out.
pub fn to_petscii(text: &str, lower: bool) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(text.len());
    let mut skipped = 0;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            // CR, LF and CRLF all end a line with one RETURN.
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(0x0D);
            }
            '\n' => out.push(0x0D),
            '\t' | '\u{a0}' => out.push(b' '),
            'a'..='z' => out.push(ch.to_ascii_uppercase() as u8),
            'A'..='Z' if lower => out.push(ch as u8 + 0x80),
            'A'..='Z' => out.push(ch as u8),
            _ => match symbol(ch) {
                Some(s) => out.extend_from_slice(s),
                None => skipped += 1,
            },
        }
    }
    (out, skipped)
}

fn symbol(ch: char) -> Option<&'static [u8]> {
    Some(match ch {
        ' ' => b" ",
        '!' => b"!",
        '"' | '“' | '”' | '„' => b"\"",
        '#' => b"#",
        '$' => b"$",
        '%' => b"%",
        '&' => b"&",
        '\'' | '‘' | '’' | '`' | '´' => b"'",
        '(' => b"(",
        ')' => b")",
        '*' => b"*",
        '+' => b"+",
        ',' => b",",
        '-' | '‐' | '–' | '—' | '−' => b"-",
        '.' => b".",
        '/' => b"/",
        '0' => b"0",
        '1' => b"1",
        '2' => b"2",
        '3' => b"3",
        '4' => b"4",
        '5' => b"5",
        '6' => b"6",
        '7' => b"7",
        '8' => b"8",
        '9' => b"9",
        ':' => b":",
        ';' => b";",
        '<' => b"<",
        '=' => b"=",
        '>' => b">",
        '?' => b"?",
        '@' => b"@",
        '[' | '{' => b"[",
        ']' | '}' => b"]",
        '£' | '\\' => b"\x5c",
        '↑' | '^' => b"\x5e",
        '←' | '_' => b"\x5f",
        '…' => b"...",
        // Graphics that the fallback renderer and text export produce.
        '─' => b"\xc0",
        '│' | '|' => b"\xdd",
        '┼' => b"\xdb",
        '▒' => b"\xa6",
        '▌' => b"\xa1",
        '▄' => b"\xa2",
        '▔' => b"\xa3",
        '▁' => b"\xa4",
        '▏' => b"\xa5",
        '▕' => b"\xa7",
        '◤' => b"\xa9",
        '├' => b"\xab",
        '▗' => b"\xac",
        '└' => b"\xad",
        '┐' => b"\xae",
        '┌' => b"\xb0",
        '┴' => b"\xb1",
        '┬' => b"\xb2",
        '┤' => b"\xb3",
        '▖' => b"\xbb",
        '▝' => b"\xbe",
        '▘' => b"\xbc",
        '┘' => b"\xbd",
        '▚' => b"\xbf",
        'π' => b"\xff",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::to_text;
    use crate::petscii::Interpreter;
    use nightcarrier_core::Screen;

    #[test]
    fn letters_follow_the_charset() {
        assert_eq!(to_petscii("Hi", true).0, b"\xc8I");
        assert_eq!(to_petscii("Hi", false).0, b"HI");
    }

    #[test]
    fn line_endings_become_one_return() {
        assert_eq!(to_petscii("a\nb\r\nc\rd", true).0, b"A\rB\rC\rD");
    }

    #[test]
    fn typographic_punctuation_is_simplified() {
        assert_eq!(to_petscii("“It’s” – ok…", false).0, b"\"IT'S\" - OK...");
    }

    #[test]
    fn unmappable_characters_are_counted() {
        let (bytes, skipped) = to_petscii("a€b😀", true);
        assert_eq!(bytes, b"AB");
        assert_eq!(skipped, 2);
    }

    #[test]
    fn copied_text_pastes_back_identically() {
        // Mixed case and punctuation in the lower/upper-case set.
        let src = b"\x0e\xc8ELLO, \xd7ORLD! 1+1=2 (\xcf\xcb?)\r";
        let mut i = Interpreter::new(15);
        let mut s = Screen::new(40, 25, false);
        i.feed(src, &mut s);
        let text = to_text(&s.viewport_rows()[..1]);
        let (bytes, skipped) = to_petscii(&text, true);
        assert_eq!(skipped, 0);
        assert_eq!(bytes, &src[1..]);
    }
}
