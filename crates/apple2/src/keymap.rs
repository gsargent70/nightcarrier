//! Host keyboard → the Apple IIe keyboard's codes.
//!
//! Printable characters come from the host layout (text input), so any
//! layout works. Special keys and Ctrl combinations are key events; the
//! arrows send the IIe's own codes.

use nightcarrier_core::{Key, KeyEvent};

/// A key event's byte, if it sends one.
pub fn translate(ev: &KeyEvent) -> Option<u8> {
    if !ev.pressed {
        return None;
    }
    Some(match ev.logical {
        Key::Enter | Key::NumpadEnter => 0x0D,
        Key::Escape => 0x1B,
        Key::Tab => 0x09,
        Key::Backspace => 0x08,
        Key::Delete => 0x7F,
        Key::ArrowLeft => 0x08,
        Key::ArrowRight => 0x15,
        Key::ArrowUp => 0x0B,
        Key::ArrowDown => 0x0A,
        Key::Letter(l) if ev.mods.ctrl => l - b'A' + 1,
        Key::BracketLeft if ev.mods.ctrl => 0x1B,
        Key::Backslash if ev.mods.ctrl => 0x1C,
        Key::BracketRight if ev.mods.ctrl => 0x1D,
        Key::Digit(6) if ev.mods.ctrl => 0x1E,
        Key::Minus if ev.mods.ctrl => 0x1F,
        Key::Digit(2) | Key::Space if ev.mods.ctrl => 0x00,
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
        let k = |key, mods| translate(&KeyEvent::down(key, mods));
        assert_eq!(k(Key::Enter, Mods::default()), Some(0x0D));
        assert_eq!(k(Key::ArrowRight, Mods::default()), Some(0x15));
        assert_eq!(k(Key::ArrowUp, Mods::default()), Some(0x0B));
        assert_eq!(k(Key::Letter(b'C'), ctrl), Some(0x03));
        assert_eq!(k(Key::Letter(b'C'), Mods::default()), None, "text input");
        assert_eq!(translate(&KeyEvent::up(Key::Enter, Mods::default())), None);
        assert_eq!(translate_text('a'), Some(b'a'));
        assert_eq!(translate_text('é'), None);
    }
}
