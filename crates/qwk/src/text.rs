//! Mail text: the PC character set (or UTF-8) to and from Rust strings,
//! without the colour codes boards put in messages.

use nightcarrier_ansi::cp437;

/// A header field or file line as text.
pub(crate) fn decode(bytes: &[u8], utf8: bool) -> String {
    if utf8 {
        return String::from_utf8_lossy(bytes)
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect();
    }
    bytes
        .iter()
        .filter(|&&b| b >= 0x20 || b == b'\n')
        .map(|&b| match b {
            b'\n' => '\n',
            b => cp437::TABLE[usize::from(b)],
        })
        .collect()
}

/// Text in the PC character set, a `?` for each character it lacks.
pub(crate) fn encode(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            // Look-alikes the PC set has no own code for.
            '\u{2018}' | '\u{2019}' => b'\'',
            '\u{201C}' | '\u{201D}' => b'"',
            '\u{2013}' | '\u{2014}' => b'-',
            '\u{2026}' => b'.',
            '\t' => b' ',
            // The PC set's pi is the code that ends a line in a packet.
            'π' => b'p',
            // The PC set draws pictures for the control codes; sent in a
            // message they'd be the codes (a bell, an end of file, the
            // start of a colour code), so those go as look-alikes too.
            '•' | '○' | '◘' | '◙' | '☼' => b'*',
            '→' | '►' => b'>',
            '←' | '◄' => b'<',
            '↑' | '▲' => b'^',
            '↓' | '▼' => b'v',
            '↔' => b'-',
            '↕' | '↨' => b'|',
            '‼' => b'!',
            c => match cp437::from_char(c) {
                Some(b) if b >= b' ' => b,
                _ => b'?',
            },
        })
        .collect()
}

/// A message body or bulletin as plain lines: line ends made `\n`
/// (`newline` is the packet's own, besides CR and LF), ANSI and Ctrl-A
/// colour codes and other control codes taken out, the padding and the
/// spaces at line ends dropped.
pub(crate) fn clean(bytes: &[u8], newline: Option<u8>, utf8: bool) -> String {
    let mut plain = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        match b {
            b if Some(b) == newline => plain.push(b'\n'),
            b'\r' => {
                if bytes.get(i) == Some(&b'\n') {
                    i += 1;
                }
                plain.push(b'\n');
            }
            b'\n' => plain.push(b'\n'),
            b'\t' => plain.push(b' '),
            // An ANSI sequence: to its final letter.
            0x1B if bytes.get(i) == Some(&b'[') => {
                i += 1;
                while i < bytes.len() && !(0x40..=0x7E).contains(&bytes[i]) {
                    i += 1;
                }
                i += 1;
            }
            // Synchronet's Ctrl-A and the code after it.
            0x01 => i += 1,
            0..0x20 => {}
            b => plain.push(b),
        }
    }
    let text = decode(&plain, utf8);
    let mut lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_codes_and_padding_go() {
        let raw = b"\x1b[1;33mHello\x1b[0m \x01hthere\x01n  \xE3\xE3second \x82\xE3   \0\0";
        assert_eq!(clean(raw, Some(0xE3), false), "Hello there\n\nsecond é");
        // UTF-8 mail ends its lines with LF, and $E3 is part of a letter.
        let raw = "caf\u{e9} \u{3042}\r\nline two\n\n".as_bytes();
        assert_eq!(clean(raw, None, true), "café あ\nline two");
        // A sequence cut short by the end of the text.
        assert_eq!(clean(b"ok\x1b[3", Some(0xE3), false), "ok");
        assert_eq!(clean(b"ok\x01", Some(0xE3), false), "ok");
    }

    #[test]
    fn text_becomes_pc_characters() {
        assert_eq!(encode("café “x” – ok… ✓"), b"caf\x82 \"x\" - ok. ?");
        assert!(!encode("2πr").contains(&crate::NEWLINE));
        // Never a control code, whatever is typed or pasted.
        assert_eq!(
            encode("• a → b ← ☺ ♪ § ¶ ◙ \u{1}\u{1b}"),
            b"* a > b < ? ? ? ? * ??"
        );
        let all: String = (0..=0x2FFFu32).filter_map(char::from_u32).collect();
        assert!(encode(&all).iter().all(|&b| b >= b' '));
        assert_eq!(decode(b"caf\x82\x07!", false), "café!");
    }
}
