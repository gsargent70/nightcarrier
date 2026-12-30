//! Host keyboard → the codes the CoCo's keyboard gives in Color BASIC.
//!
//! Printable characters come from the host layout (text input).

use nightcarrier_core::{Key, KeyEvent};

/// A key event's byte, if it sends one.
pub fn translate(ev: &KeyEvent) -> Option<u8> {
    if !ev.pressed {
        return None;
    }
    Some(match ev.logical {
        Key::Enter | Key::NumpadEnter => 0x0D,
        Key::Escape => 0x03,
        Key::Home => 0x0C,
        Key::ArrowLeft if ev.mods.shift => 0x15,
        Key::Backspace | Key::ArrowLeft => 0x08,
        Key::Tab | Key::ArrowRight => 0x09,
        Key::ArrowDown => 0x0A,
        Key::ArrowUp => 0x5E,
        Key::Letter(l) if ev.mods.ctrl => l - b'A' + 1,
        Key::BracketLeft if ev.mods.ctrl => 0x1B,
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
        let none = Mods::default();
        let ctrl = Mods { ctrl: true, ..none };
        let shift = Mods {
            shift: true,
            ..none
        };
        let k = |key, mods| translate(&KeyEvent::down(key, mods));
        for (key, mods, byte) in [
            (Key::Enter, none, 0x0D),
            (Key::Escape, none, 0x03),
            (Key::Home, none, 0x0C),
            (Key::Backspace, none, 0x08),
            (Key::ArrowLeft, none, 0x08),
            (Key::ArrowLeft, shift, 0x15),
            (Key::ArrowRight, none, 0x09),
            (Key::ArrowDown, none, 0x0A),
            (Key::ArrowUp, none, b'^'),
            (Key::Letter(b'S'), ctrl, 0x13),
            (Key::BracketLeft, ctrl, 0x1B),
        ] {
            assert_eq!(k(key, mods), Some(byte), "{key:?}");
        }
        assert_eq!(k(Key::Letter(b'S'), none), None, "text input");
        assert_eq!(translate(&KeyEvent::up(Key::Enter, none)), None);
        assert_eq!(translate_text('a'), Some(b'a'));
        assert_eq!(translate_text('é'), None);
    }
}
