//! The character palette (KEY-04): every character a machine shows for a
//! single byte, and the key on the host keyboard that sends it.
//!
//! Both come from asking fresh copies of the machine, the way the app
//! would: each byte is fed to an empty screen, and each key (alone, with
//! Shift, Ctrl or both) is pressed as the app presses it, a key event and
//! then the typed character. Nothing here knows any machine's tables.

use crate::{Cell, Key, KeyEvent, Machine, Mods};

/// One character the machine can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The byte that shows it, and that the palette sends.
    pub byte: u8,
    /// The cell the machine puts on the screen for it.
    pub cell: Cell,
    /// The host key that sends exactly this byte, if any.
    pub key: Option<Press>,
}

/// A key on the host keyboard with Shift and Ctrl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub key: Key,
    pub mods: Mods,
}

impl Press {
    /// How the user presses it: "A", "Shift+A", "Ctrl+Shift+1", "Space".
    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.mods.ctrl {
            s.push_str("Ctrl+");
        }
        if self.mods.shift {
            s.push_str("Shift+");
        }
        s.push_str(&key_name(self.key));
        s
    }
}

/// The keys probed, in the order a shorter answer is preferred.
const KEYS: &[Key] = &[
    Key::Space,
    Key::Backquote,
    Key::Minus,
    Key::Equal,
    Key::BracketLeft,
    Key::BracketRight,
    Key::Backslash,
    Key::Semicolon,
    Key::Quote,
    Key::Comma,
    Key::Period,
    Key::Slash,
];

fn all_keys() -> impl Iterator<Item = Key> {
    (b'A'..=b'Z')
        .map(Key::Letter)
        .chain((0..=9).map(Key::Digit))
        .chain(KEYS.iter().copied())
}

/// The modifier combinations, plainest first.
const MODS: [Mods; 4] = [
    Mods {
        shift: false,
        ctrl: false,
        alt: false,
    },
    Mods {
        shift: true,
        ctrl: false,
        alt: false,
    },
    Mods {
        shift: false,
        ctrl: true,
        alt: false,
    },
    Mods {
        shift: true,
        ctrl: true,
        alt: false,
    },
];

fn key_name(key: Key) -> String {
    match key {
        Key::Letter(c) => (c as char).to_string(),
        Key::Digit(d) => d.to_string(),
        Key::Space => "Space".into(),
        k => us_char(k, false).map_or_else(|| format!("{k:?}"), |c| c.to_string()),
    }
}

/// The character a US keyboard types for `key` (the text the app sees
/// after the key event).
fn us_char(key: Key, shift: bool) -> Option<char> {
    let (plain, shifted) = match key {
        Key::Letter(c) => ((c as char).to_ascii_lowercase(), c as char),
        Key::Digit(d) => ((b'0' + d) as char, b")!@#$%^&*("[d as usize % 10] as char),
        Key::Space => (' ', ' '),
        Key::Backquote => ('`', '~'),
        Key::Minus => ('-', '_'),
        Key::Equal => ('=', '+'),
        Key::BracketLeft => ('[', '{'),
        Key::BracketRight => (']', '}'),
        Key::Backslash => ('\\', '|'),
        Key::Semicolon => (';', ':'),
        Key::Quote => ('\'', '"'),
        Key::Comma => (',', '<'),
        Key::Period => ('.', '>'),
        Key::Slash => ('/', '?'),
        _ => return None,
    };
    Some(if shift { shifted } else { plain })
}

/// What pressing `press` on a fresh machine sends, as the app does it: the
/// key event, then (without Ctrl) the character it types.
pub fn bytes_for(machine: &mut dyn Machine, press: Press) -> Vec<u8> {
    let mut screen = machine.new_screen(false);
    let mut out = machine
        .key(&KeyEvent::down(press.key, press.mods), &mut screen)
        .unwrap_or_default();
    if !press.mods.ctrl
        && let Some(ch) = us_char(press.key, press.mods.shift)
        && let Some(typed) = machine.text_input(ch, &mut screen)
    {
        out.extend(typed);
    }
    machine.key(&KeyEvent::up(press.key, press.mods), &mut screen);
    out
}

/// The cell `byte` puts on an empty screen, if it shows a character (the
/// cursor moves one place right); control codes give `None`.
pub fn cell_for(machine: &mut dyn Machine, byte: u8) -> Option<Cell> {
    let mut screen = machine.new_screen(false);
    // A machine's page may not start at the top (the Minitel's doesn't).
    machine.feed(&[], &mut screen);
    let (row, col) = screen.cursor();
    let at = screen.top() + row;
    machine.feed(&[byte], &mut screen);
    if screen.cursor() != (row, col + 1) {
        return None;
    }
    let cell = *screen.row(at)?.cells.get(col)?;
    (!cell.is_empty()).then_some(cell)
}

/// Every character a single byte shows on the machine `make` builds, in
/// byte order, each with the plainest key that sends it. A character more
/// than one byte shows (PETSCII's $61 and $C1) is listed once, under a
/// byte a key sends if there is one, else the lowest. `make` must give a
/// fresh machine set up as the user's (keymap, character set).
pub fn characters(make: &dyn Fn() -> Box<dyn Machine>) -> Vec<Entry> {
    let mut keys: [Option<Press>; 256] = [None; 256];
    for mods in MODS {
        for key in all_keys() {
            let press = Press { key, mods };
            if let [b] = bytes_for(make().as_mut(), press)[..] {
                keys[b as usize].get_or_insert(press);
            }
        }
    }
    let looks = make();
    let mut entries: Vec<(Look, Entry)> = Vec::new();
    for byte in 0..=255u8 {
        let Some(cell) = cell_for(make().as_mut(), byte) else {
            continue;
        };
        let entry = Entry {
            byte,
            cell,
            key: keys[byte as usize],
        };
        let look = look(looks.as_ref(), &cell);
        match entries.iter_mut().find(|(l, _)| *l == look) {
            Some((_, seen)) if seen.key.is_none() && entry.key.is_some() => *seen = entry,
            Some(_) => {}
            None => entries.push((look, entry)),
        }
    }
    let mut entries: Vec<Entry> = entries.into_iter().map(|(_, e)| e).collect();
    entries.sort_by_key(|e| e.byte);
    entries
}

/// How a cell is drawn: its glyph in the machine's font (or, with none,
/// the character standing in for it) and its attributes.
pub type Look = (Option<u16>, char, crate::Attrs);

/// How `machine` draws `cell`; two cells with the same look are the same
/// character to the eye.
pub fn look(machine: &dyn Machine, cell: &Cell) -> Look {
    match machine.glyph(cell) {
        Some(g) => (Some(g), ' ', cell.attrs),
        None => (None, machine.fallback_char(cell), cell.attrs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        let p = |key, shift, ctrl| Press {
            key,
            mods: Mods {
                shift,
                ctrl,
                alt: false,
            },
        };
        assert_eq!(p(Key::Letter(b'A'), false, false).label(), "A");
        assert_eq!(p(Key::Letter(b'A'), true, false).label(), "Shift+A");
        assert_eq!(p(Key::Digit(1), true, true).label(), "Ctrl+Shift+1");
        assert_eq!(p(Key::Space, false, false).label(), "Space");
        assert_eq!(p(Key::Backslash, false, true).label(), "Ctrl+\\");
        assert_eq!(p(Key::Quote, true, false).label(), "Shift+'");
    }

    #[test]
    fn us_keyboard() {
        assert_eq!(us_char(Key::Digit(0), true), Some(')'));
        assert_eq!(us_char(Key::Digit(9), true), Some('('));
        assert_eq!(us_char(Key::Letter(b'Q'), false), Some('q'));
        assert_eq!(us_char(Key::F(1), false), None);
    }
}
