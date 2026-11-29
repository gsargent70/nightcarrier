//! Host keyboard → bytes for an ANSI BBS (SyncTERM-style key codes).

use nightcarrier_core::{Key, KeyEvent};

use crate::cp437;

/// A key event's bytes, if it sends any.
pub fn translate(ev: &KeyEvent) -> Option<Vec<u8>> {
    if !ev.pressed {
        return None;
    }
    let seq = |s: &str| Some(s.as_bytes().to_vec());
    match ev.logical {
        Key::Enter | Key::NumpadEnter => Some(vec![0x0D]),
        Key::Backspace => Some(vec![0x08]),
        Key::Delete => Some(vec![0x7F]),
        Key::Tab => Some(vec![0x09]),
        Key::Escape => Some(vec![0x1B]),
        Key::ArrowUp => seq("\x1b[A"),
        Key::ArrowDown => seq("\x1b[B"),
        Key::ArrowRight => seq("\x1b[C"),
        Key::ArrowLeft => seq("\x1b[D"),
        Key::Home => seq("\x1b[H"),
        Key::End => seq("\x1b[K"),
        Key::PageUp => seq("\x1b[V"),
        Key::PageDown => seq("\x1b[U"),
        Key::Insert => seq("\x1b[@"),
        Key::F(n @ 1..=4) => Some(vec![0x1B, b'O', b'P' + n - 1]),
        Key::Letter(l) if ev.mods.ctrl => Some(vec![l - b'A' + 1]),
        _ => None,
    }
}

/// Typed text → CP437 (characters without a CP437 form send nothing).
pub fn translate_text(ch: char) -> Option<u8> {
    cp437::from_char(ch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::Mods;

    fn key(k: Key, ctrl: bool) -> KeyEvent {
        KeyEvent::down(
            k,
            Mods {
                shift: false,
                ctrl,
                alt: false,
            },
        )
    }

    #[test]
    fn keys() {
        assert_eq!(translate(&key(Key::Enter, false)), Some(vec![13]));
        assert_eq!(
            translate(&key(Key::ArrowUp, false)),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(translate(&key(Key::Letter(b'C'), true)), Some(vec![3]));
        assert_eq!(translate(&key(Key::F(2), false)), Some(b"\x1bOQ".to_vec()));
        assert_eq!(
            translate(&key(Key::Letter(b'C'), false)),
            None,
            "letters are text"
        );
        assert_eq!(translate_text('é'), Some(0x82));
    }
}
