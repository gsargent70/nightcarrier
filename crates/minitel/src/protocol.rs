//! The "Protocole" commands a service sends to set the terminal up and
//! ask about it, and the terminal's answers: `ESC 9` (one byte follows),
//! `ESC :` (two) and `ESC ;` (three).

/// The terminal's identity: maker, model and software version of a
/// Minitel 1B with the fuller character set.
pub const IDENTITY: [u8; 5] = [0x01, b'C', b'u', b'<', 0x04];

const SEP: u8 = 0x13;

/// The connections between modules a service can open and close that
/// matter here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Local echo.
    KeyboardToScreen,
    /// Typing reaches the service.
    KeyboardToModem,
}

const SCREEN: usize = 0;
const KEYBOARD: usize = 1;
const MODEM: usize = 2;
const SOCKET: usize = 3;

/// The state the commands change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protocol {
    /// Roll mode: the page scrolls at its ends instead of wrapping.
    pub roll: bool,
    /// The keyboard types small letters; at first it types capitals.
    pub small_letters: bool,
    /// The cursor and Ctrl keys work.
    pub extended: bool,
    /// The cursor keys send single control codes, not CSI sequences.
    pub short_codes: bool,
    /// `[receiver][sender]`; the diagonal is whether a module works.
    links: [[bool; 4]; 4],
    /// Bytes still to let past unread.
    skipping: u8,
    /// Answers for the service.
    pub reply: Vec<u8>,
}

impl Default for Protocol {
    fn default() -> Self {
        let mut links = [[false; 4]; 4];
        for (receiver, sender) in [
            (SCREEN, SCREEN),
            (KEYBOARD, KEYBOARD),
            (MODEM, MODEM),
            (SOCKET, SOCKET),
            (SCREEN, MODEM),
            (MODEM, KEYBOARD),
            (MODEM, SOCKET),
            (SOCKET, MODEM),
        ] {
            links[receiver][sender] = true;
        }
        Protocol {
            roll: false,
            small_letters: false,
            extended: false,
            short_codes: false,
            links,
            skipping: 0,
            reply: Vec::new(),
        }
    }
}

impl Protocol {
    pub fn linked(&self, link: Link) -> bool {
        let to = match link {
            Link::KeyboardToScreen => SCREEN,
            Link::KeyboardToModem => MODEM,
        };
        self.links[to][KEYBOARD] && self.links[KEYBOARD][KEYBOARD]
    }

    /// Whether `b` is one of the bytes a service asked to be let past.
    pub fn skip(&mut self, b: u8) -> bool {
        if self.skipping == 0 {
            return false;
        }
        // Padding doesn't count.
        if b != 0 {
            self.skipping -= 1;
        }
        true
    }

    /// Act on a command: its one, two or three bytes after `ESC 9`,
    /// `ESC :` or `ESC ;`. True when it's the reset, which the page has
    /// a part in too.
    pub fn command(&mut self, c: &[u8]) -> bool {
        match *c {
            [0x7B] => self.reply.extend(IDENTITY),
            // Connected, receiving at the fast rate.
            [0x70] => self.answer(&[0x71, 0x4A]),
            [0x72] => self.answer_modes(),
            // 1200 baud both ways.
            [0x74] | [0x6B, _] => self.answer(&[0x75, 0x64]),
            [0x76] => self.answer(&[0x77, 0x43]),
            [0x7F] => {
                let reply = std::mem::take(&mut self.reply);
                *self = Protocol {
                    reply,
                    ..Protocol::default()
                };
                self.reply.extend([SEP, 0x5E]);
                return true;
            }
            [on @ (0x69 | 0x6A), mode] => {
                match mode {
                    0x43 => self.roll = on == 0x69,
                    0x45 => self.small_letters = on == 0x69,
                    // Error correction isn't offered: the answer says so.
                    0x44 => {}
                    _ => return false,
                }
                self.answer_modes();
            }
            [0x66, n] => {
                self.skipping = n;
                self.reply.extend([SEP, 0x57]);
            }
            [0x62, module] => self.answer_links(module),
            [0x72, 0x59] => self.answer_keyboard(),
            [on @ (0x69 | 0x6A), 0x59, mode] => {
                match mode {
                    0x41 => self.extended = on == 0x69,
                    0x43 => self.short_codes = on == 0x69,
                    _ => return false,
                }
                self.answer_keyboard();
            }
            [on @ (0x60 | 0x61), to @ 0x58..=0x5B, from @ 0x50..=0x53] => {
                let (r, s) = (usize::from(to - 0x58), usize::from(from - 0x50));
                // The screen always shows what the service sends, so a
                // broken service can't leave it dead.
                if (r, s) != (SCREEN, SCREEN) && (r, s) != (SCREEN, MODEM) {
                    self.links[r][s] = on == 0x61;
                }
                self.answer_links(to);
            }
            _ => {}
        }
        false
    }

    /// `ESC :` and two bytes.
    fn answer(&mut self, bytes: &[u8; 2]) {
        self.reply.extend([0x1B, 0x3A]);
        self.reply.extend(bytes);
    }

    fn answer_modes(&mut self) {
        let status = 0x40 | u8::from(self.small_letters) << 3 | u8::from(self.roll) << 1;
        self.answer(&[0x73, status]);
    }

    fn answer_keyboard(&mut self) {
        let status = 0x40 | u8::from(self.short_codes) << 2 | u8::from(self.extended);
        self.reply.extend([0x1B, 0x3B, 0x73, 0x59, status]);
    }

    /// What a module takes from the others ($58–$5B) or gives them
    /// ($50–$53).
    fn answer_links(&mut self, module: u8) {
        let m = usize::from(module & 3);
        let on: [bool; 4] = match module {
            0x58..=0x5B => self.links[m],
            0x50..=0x53 => std::array::from_fn(|to| self.links[to][m]),
            _ => return,
        };
        let status = (0..4).fold(0x40, |s, i| s | u8::from(on[i]) << i);
        self.reply.extend([0x1B, 0x3B, 0x63, module, status]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(p: &mut Protocol, c: &[u8]) -> Vec<u8> {
        p.command(c);
        std::mem::take(&mut p.reply)
    }

    #[test]
    fn answers() {
        let mut p = Protocol::default();
        assert_eq!(ask(&mut p, &[0x7B]), b"\x01Cu<\x04");
        assert_eq!(ask(&mut p, &[0x70]), b"\x1b:\x71\x4a");
        assert_eq!(ask(&mut p, &[0x72]), b"\x1b:s@");
        assert_eq!(ask(&mut p, b"iE"), b"\x1b:s\x48", "small letters");
        assert_eq!(ask(&mut p, b"iC"), b"\x1b:s\x4a", "and roll");
        assert_eq!(ask(&mut p, b"jC"), b"\x1b:s\x48");
        assert_eq!(ask(&mut p, b"iD"), b"\x1b:s\x48", "no error correction");
        assert_eq!(ask(&mut p, b"iYA"), b"\x1b;sY\x41");
        assert_eq!(ask(&mut p, b"iYC"), b"\x1b;sY\x45");
        assert_eq!(ask(&mut p, b"rY"), b"\x1b;sY\x45");
        assert_eq!(ask(&mut p, b"zz"), b"", "unknown: no answer");
        assert!(p.command(&[0x7F]), "reset");
        assert_eq!(std::mem::take(&mut p.reply), b"\x13\x5e");
        assert_eq!(p, Protocol::default());
    }

    #[test]
    fn links() {
        let mut p = Protocol::default();
        assert!(p.linked(Link::KeyboardToModem) && !p.linked(Link::KeyboardToScreen));
        assert_eq!(ask(&mut p, b"aXQ"), b"\x1b;cX\x47", "echo on");
        assert!(p.linked(Link::KeyboardToScreen));
        assert_eq!(ask(&mut p, b"`XQ"), b"\x1b;cX\x45", "echo off");
        assert_eq!(ask(&mut p, b"`YQ"), b"\x1b;cY\x40", "keyboard locked");
        assert!(!p.linked(Link::KeyboardToModem));
        assert_eq!(ask(&mut p, b"aYQ"), b"\x1b;cY\x42");
        assert!(p.linked(Link::KeyboardToModem));
        assert_eq!(ask(&mut p, &[0x62, 0x51]), b"\x1b;cQ\x46", "keyboard gives");
        assert_eq!(ask(&mut p, b"`XR"), b"\x1b;cX\x45", "the screen stays on");
    }
}
