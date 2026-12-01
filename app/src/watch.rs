//! Watching a board's output for text: auto-login prompts (CONN-05) and
//! notification words (TERM-20).
//!
//! Matching works on the raw bytes, the same way for every machine: the top
//! bit is dropped (Apple II high-bit text, Atari inverse, PETSCII shifted
//! letters), letters are compared ignoring case (PETSCII's are swapped
//! against ASCII), control codes such as colour changes are skipped, and
//! so are ANSI escape sequences. That's enough for prompts like `Name:` or
//! `PASSWORD` whichever machine sends them.

/// Bytes of recent text kept for matching across reads.
const KEEP: usize = 256;

#[derive(Default)]
pub struct Watcher {
    /// Recent text, normalised.
    recent: Vec<u8>,
    /// Inside an ANSI escape sequence.
    escape: Escape,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Escape {
    #[default]
    None,
    /// After ESC.
    Esc,
    /// In `ESC [ …` until its final byte.
    Csi,
}

/// The form text is compared in: lower-case ASCII, or `None` for a byte
/// that isn't text.
fn normal(b: u8) -> Option<u8> {
    let c = b & 0x7F;
    (c >= 0x20 && c != 0x7F).then(|| c.to_ascii_lowercase())
}

/// `pattern` in the form text is compared in.
pub fn normalise(pattern: &str) -> Vec<u8> {
    pattern.bytes().filter_map(normal).collect::<Vec<_>>()
}

impl Watcher {
    /// Add received bytes. Returns how many normalised characters were
    /// added, for [`Watcher::found`].
    pub fn feed(&mut self, bytes: &[u8]) -> usize {
        let before = self.recent.len();
        for &b in bytes {
            match self.escape {
                Escape::Esc => {
                    self.escape = if b == b'[' { Escape::Csi } else { Escape::None };
                    continue;
                }
                Escape::Csi => {
                    if (0x40..=0x7E).contains(&b) {
                        self.escape = Escape::None;
                    }
                    continue;
                }
                Escape::None if b == 0x1B => {
                    self.escape = Escape::Esc;
                    continue;
                }
                Escape::None => {}
            }
            if let Some(c) = normal(b) {
                self.recent.push(c);
            }
        }
        let added = self.recent.len() - before;
        if self.recent.len() > KEEP * 2 {
            let cut = self.recent.len() - KEEP;
            self.recent.drain(..cut);
        }
        added.min(self.recent.len())
    }

    /// Whether `pattern` (normalised) ends within the last `added`
    /// characters, i.e. it just arrived.
    pub fn found(&self, pattern: &[u8], added: usize) -> bool {
        let r = &self.recent;
        // Fewer than `added` are kept after a clear.
        let added = added.min(r.len());
        if pattern.is_empty() || added == 0 {
            return false;
        }
        // Every end position among the new characters.
        let first_end = r.len() - added + 1;
        (first_end.max(pattern.len())..=r.len()).any(|end| &r[end - pattern.len()..end] == pattern)
    }

    /// Forget the text so far (after a match is acted on).
    pub fn clear(&mut self) {
        self.recent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_across_machines_and_reads() {
        let pat = normalise("Password:");
        let mut w = Watcher::default();
        // ANSI colours between the letters, split over two reads.
        let n = w.feed(b"\x1b[1;33mPass");
        assert!(!w.found(&pat, n));
        let n = w.feed(b"\x1b[0mword: ");
        assert!(w.found(&pat, n));
        // Not again once it's old.
        let n = w.feed(b"x");
        assert!(!w.found(&pat, n));
        // PETSCII: shifted capitals and a colour code in between.
        let mut w = Watcher::default();
        let n = w.feed(b"\xd0\x05ASSWORD:");
        assert!(w.found(&pat, n));
        // Apple II high-bit text.
        let mut w = Watcher::default();
        let n = w.feed(&b"password:".map(|b| b | 0x80));
        assert!(w.found(&pat, n));
        assert!(!w.found(&[], n));
    }

    #[test]
    fn nothing_matches_after_a_clear() {
        let mut w = Watcher::default();
        let n = w.feed(b"name: ");
        assert!(w.found(&normalise("name"), n));
        w.clear();
        assert!(!w.found(&normalise("name"), n));
        assert!(!w.found(&normalise("e"), n));
    }

    #[test]
    fn keeps_a_bounded_history() {
        let mut w = Watcher::default();
        for _ in 0..100 {
            w.feed(&[b'a'; 100]);
        }
        assert!(w.recent.len() <= KEEP * 2);
        let n = w.feed(b"name:");
        assert!(w.found(&normalise("NAME:"), n));
    }
}
