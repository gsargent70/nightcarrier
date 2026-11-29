//! Host keyboard → ATASCII.
//!
//! Printable characters come from the host layout (text input), so any
//! layout works. Special keys, Ctrl combinations and the Atari's editing
//! keys are key events. F1 toggles inverse video like the Atari's
//! Inverse / Atari-logo key.

use nightcarrier_core::{Key, KeyEvent};

#[derive(Clone, Copy, Debug, Default)]
pub struct KeyState {
    /// Inverse-video typing (the Atari's Inverse key).
    pub inverse: bool,
}

/// A key event's ATASCII byte, if it sends one.
pub fn translate(state: &mut KeyState, ev: &KeyEvent) -> Option<u8> {
    if !ev.pressed {
        return None;
    }
    let (shift, ctrl) = (ev.mods.shift, ev.mods.ctrl);
    let inv = |b: u8| if state.inverse { b | 0x80 } else { b };
    Some(match ev.logical {
        Key::Enter | Key::NumpadEnter => 0x9B,
        Key::Escape => 0x1B,
        Key::ArrowUp => 0x1C,
        Key::ArrowDown => 0x1D,
        Key::ArrowLeft => 0x1E,
        Key::ArrowRight => 0x1F,
        Key::Backspace if shift => 0x9C, // delete line
        Key::Backspace if ctrl => 0xFE,  // delete character
        Key::Backspace => 0x7E,
        Key::Delete if shift => 0x9C,
        Key::Delete => 0xFE,
        Key::Insert if shift => 0x9D, // insert line
        Key::Insert => 0xFF,
        Key::Tab if shift => 0x9F, // set tab
        Key::Tab if ctrl => 0x9E,  // clear tab
        Key::Tab => 0x7F,
        Key::Home => 0x7D, // clear screen
        Key::F(1) => {
            if !ev.repeat {
                state.inverse = !state.inverse;
            }
            return None;
        }
        // Ctrl+letter and friends type the graphics characters.
        Key::Letter(l) if ctrl => inv(l - b'A' + 1),
        Key::Comma if ctrl => inv(0x00),
        Key::Period if ctrl => inv(0x60),
        Key::Semicolon if ctrl => inv(0x7B),
        _ => return None,
    })
}

/// Typed text → ATASCII (with the inverse bit when Inverse is on).
pub fn translate_text(state: &KeyState, ch: char) -> Option<u8> {
    let b = match ch {
        ' '..='_' | 'a'..='z' | '|' => ch as u8,
        _ => return None,
    };
    Some(if state.inverse { b | 0x80 } else { b })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::Mods;

    fn key(k: Key, shift: bool, ctrl: bool) -> KeyEvent {
        KeyEvent::down(
            k,
            Mods {
                shift,
                ctrl,
                alt: false,
            },
        )
    }

    #[test]
    fn editing_keys() {
        let mut st = KeyState::default();
        let t = |st: &mut KeyState, k, s, c| translate(st, &key(k, s, c));
        assert_eq!(t(&mut st, Key::Enter, false, false), Some(0x9B));
        assert_eq!(t(&mut st, Key::Backspace, false, false), Some(0x7E));
        assert_eq!(t(&mut st, Key::Backspace, true, false), Some(0x9C));
        assert_eq!(t(&mut st, Key::Insert, true, false), Some(0x9D));
        assert_eq!(t(&mut st, Key::ArrowLeft, false, false), Some(0x1E));
        assert_eq!(t(&mut st, Key::Home, false, false), Some(0x7D));
        assert_eq!(
            t(&mut st, Key::Letter(b'A'), false, false),
            None,
            "letters are text"
        );
    }

    #[test]
    fn ctrl_graphics_and_inverse() {
        let mut st = KeyState::default();
        assert_eq!(
            translate(&mut st, &key(Key::Letter(b'A'), false, true)),
            Some(0x01)
        );
        assert_eq!(
            translate(&mut st, &key(Key::Comma, false, true)),
            Some(0x00)
        );
        assert_eq!(translate(&mut st, &key(Key::F(1), false, false)), None);
        assert!(st.inverse);
        assert_eq!(
            translate(&mut st, &key(Key::Letter(b'Z'), false, true)),
            Some(0x9A)
        );
        assert_eq!(translate_text(&st, 'a'), Some(0xE1));
        assert_eq!(
            translate(&mut st, &key(Key::Enter, false, false)),
            Some(0x9B),
            "controls never inverse"
        );
    }

    #[test]
    fn text_maps_ascii_only() {
        let st = KeyState::default();
        assert_eq!(translate_text(&st, 'A'), Some(b'A'));
        assert_eq!(
            translate_text(&st, '{'),
            None,
            "$7B is a spade, not a brace"
        );
        assert_eq!(translate_text(&st, '~'), None, "$7E is backspace");
    }
}
