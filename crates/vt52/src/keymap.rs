//! Host keyboard → VT52 / ADM-3A codes.
//!
//! Printable characters come from the host layout (text input). The arrows
//! send `ESC A`–`ESC D` on a VT52 and the ADM-3A's Ctrl-K / Ctrl-J / Ctrl-H /
//! Ctrl-L for CP/M.

use nightcarrier_core::{Key, KeyEvent};

use crate::interp::Flavour;

/// A key event's bytes, if it sends any.
pub fn translate(flavour: Flavour, ev: &KeyEvent) -> Option<Vec<u8>> {
    if !ev.pressed {
        return None;
    }
    let arrow = |vt52: u8, adm: u8, msx: u8| match flavour {
        Flavour::Dec | Flavour::AtariSt => vec![0x1B, vt52],
        Flavour::Kaypro => vec![adm],
        Flavour::Msx => vec![msx],
    };
    Some(match ev.logical {
        Key::Enter | Key::NumpadEnter => vec![0x0D],
        Key::Escape => vec![0x1B],
        Key::Tab => vec![0x09],
        Key::Backspace => vec![0x08],
        Key::Delete => vec![0x7F],
        Key::ArrowUp => arrow(b'A', 0x0B, 0x1E),
        Key::ArrowDown => arrow(b'B', 0x0A, 0x1F),
        Key::ArrowRight => arrow(b'C', 0x0C, 0x1C),
        Key::ArrowLeft => arrow(b'D', 0x08, 0x1D),
        Key::Letter(l) if ev.mods.ctrl => vec![l - b'A' + 1],
        Key::BracketLeft if ev.mods.ctrl => vec![0x1B],
        Key::Backslash if ev.mods.ctrl => vec![0x1C],
        Key::BracketRight if ev.mods.ctrl => vec![0x1D],
        Key::Digit(6) if ev.mods.ctrl => vec![0x1E],
        Key::Minus if ev.mods.ctrl => vec![0x1F],
        Key::Digit(2) | Key::Space if ev.mods.ctrl => vec![0x00],
        _ => return None,
    })
}

/// Typed text → ASCII. Anything else sends nothing.
pub fn translate_text(ch: char) -> Option<u8> {
    matches!(ch, ' '..='~').then_some(ch as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::Mods;

    #[test]
    fn keys() {
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        let k = |f, key, mods| translate(f, &KeyEvent::down(key, mods));
        assert_eq!(
            k(Flavour::Dec, Key::ArrowUp, Mods::default()),
            Some(b"\x1bA".to_vec())
        );
        assert_eq!(
            k(Flavour::Kaypro, Key::ArrowUp, Mods::default()),
            Some(vec![0x0B])
        );
        assert_eq!(
            k(Flavour::Kaypro, Key::ArrowRight, Mods::default()),
            Some(vec![0x0C])
        );
        assert_eq!(k(Flavour::Dec, Key::Letter(b'C'), ctrl), Some(vec![0x03]));
        assert_eq!(k(Flavour::Dec, Key::Letter(b'C'), Mods::default()), None);
        assert_eq!(translate_text('a'), Some(b'a'));
        assert_eq!(translate_text('é'), None);
    }
}
