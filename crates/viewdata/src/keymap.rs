//! Host keyboard → Viewdata keys. A Viewdata keypad has 0–9, `*` and `#`;
//! `#` (also Enter) is sent as 0x5F, the code the UK set shows as `#`.

use nightcarrier_core::{Key, KeyEvent};

/// The "#" / Enter key's code.
pub const HASH: u8 = 0x5F;

/// What a key does: send bytes, or toggle Reveal locally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Send(Vec<u8>),
    Reveal,
}

pub fn translate(ev: &KeyEvent) -> Option<Action> {
    if !ev.pressed {
        return None;
    }
    let send = |b: u8| Some(Action::Send(vec![b]));
    match ev.logical {
        Key::Enter | Key::NumpadEnter => send(HASH),
        Key::Backspace | Key::ArrowLeft => send(0x08),
        Key::ArrowRight => send(0x09),
        Key::ArrowDown => send(0x0A),
        Key::ArrowUp => send(0x0B),
        Key::F(1) => Some(Action::Reveal),
        Key::Letter(l) if ev.mods.ctrl => send(l - b'A' + 1),
        _ => None,
    }
}

/// Typed text: ASCII as is, except `#` → 0x5F and `£` → 0x23.
pub fn translate_text(ch: char) -> Option<u8> {
    match ch {
        '#' => Some(HASH),
        '£' => Some(0x23),
        ' '..='~' => Some(ch as u8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::Mods;

    #[test]
    fn keys() {
        let k = |key| translate(&KeyEvent::down(key, Mods::default()));
        assert_eq!(k(Key::Enter), Some(Action::Send(vec![0x5F])));
        assert_eq!(k(Key::F(1)), Some(Action::Reveal));
        assert_eq!(k(Key::Letter(b'A')), None, "letters come as text");
        assert_eq!(translate_text('#'), Some(0x5F));
        assert_eq!(translate_text('*'), Some(b'*'));
        assert_eq!(translate_text('£'), Some(0x23));
        assert_eq!(translate_text('é'), None);
    }
}
