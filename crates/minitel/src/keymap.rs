//! Host keyboard → Minitel keys. The function keys (Envoi, Suite,
//! Retour, …) send SEP (`$13`) and a letter.

use nightcarrier_core::{Key, KeyEvent};

use crate::protocol::Protocol;

/// Codes of the function keys, after SEP.
pub const ENVOI: u8 = 0x41;
pub const RETOUR: u8 = 0x42;
pub const REPETITION: u8 = 0x43;
pub const GUIDE: u8 = 0x44;
pub const ANNULATION: u8 = 0x45;
pub const SOMMAIRE: u8 = 0x46;
pub const CORRECTION: u8 = 0x47;
pub const SUITE: u8 = 0x48;
pub const CONNEXION_FIN: u8 = 0x49;

/// The bytes a key sends, or `None` when it does nothing here (letters
/// come as text).
pub fn translate(ev: &KeyEvent, p: &Protocol) -> Option<Vec<u8>> {
    if !ev.pressed {
        return None;
    }
    let function = |code: u8| Some(vec![0x13, code]);
    // The cursor keys work once a service turns the full keyboard on.
    let cursor = |letter: u8, code: u8| {
        if !p.extended {
            None
        } else if p.short_codes {
            Some(vec![code])
        } else {
            Some(vec![0x1B, b'[', letter])
        }
    };
    match ev.logical {
        Key::Enter | Key::NumpadEnter if ev.mods.shift => Some(vec![0x0D]),
        Key::Enter | Key::NumpadEnter | Key::F(8) => function(ENVOI),
        Key::Backspace | Key::Delete | Key::F(7) => function(CORRECTION),
        Key::PageDown | Key::F(4) => function(SUITE),
        Key::PageUp | Key::F(3) => function(RETOUR),
        Key::Home | Key::F(2) => function(SOMMAIRE),
        Key::F(1) => function(GUIDE),
        Key::F(5) => function(REPETITION),
        Key::Escape | Key::F(6) => function(ANNULATION),
        Key::End | Key::F(9) => function(CONNEXION_FIN),
        Key::ArrowUp => cursor(b'A', 0x0B),
        Key::ArrowDown => cursor(b'B', 0x0A),
        Key::ArrowRight => cursor(b'C', 0x09),
        Key::ArrowLeft => cursor(b'D', 0x08),
        Key::Letter(l) if ev.mods.ctrl && p.extended => Some(vec![l - b'A' + 1]),
        _ => None,
    }
}

/// The codes for a character, as the keyboard sends them; `None` for one
/// it hasn't got.
pub fn encode(ch: char) -> Option<Vec<u8>> {
    let g2 = |code: u8| Some(vec![0x19, code]);
    let accent = |code: u8, letter: u8| Some(vec![0x19, code, letter]);
    match ch {
        ' '..='~' => Some(vec![ch as u8]),
        '’' | '‘' => Some(vec![b'\'']),
        '£' => g2(0x23),
        '§' => g2(0x27),
        '←' => g2(0x2C),
        '↑' => Some(vec![0x5E]),
        '→' => g2(0x2E),
        '↓' => g2(0x2F),
        '°' => g2(0x30),
        '±' => g2(0x31),
        '÷' => g2(0x38),
        '¼' => g2(0x3C),
        '½' => g2(0x3D),
        '¾' => g2(0x3E),
        'Œ' => g2(0x6A),
        'œ' => g2(0x7A),
        'ß' => g2(0x7B),
        'à' => accent(0x41, b'a'),
        'è' => accent(0x41, b'e'),
        'ù' => accent(0x41, b'u'),
        'é' => accent(0x42, b'e'),
        'â' => accent(0x43, b'a'),
        'ê' => accent(0x43, b'e'),
        'î' => accent(0x43, b'i'),
        'ô' => accent(0x43, b'o'),
        'û' => accent(0x43, b'u'),
        'ä' => accent(0x48, b'a'),
        'ë' => accent(0x48, b'e'),
        'ï' => accent(0x48, b'i'),
        'ö' => accent(0x48, b'o'),
        'ü' => accent(0x48, b'u'),
        'ç' => accent(0x4B, b'c'),
        // There are no accented capitals.
        'À' | 'Â' | 'Ä' => Some(vec![b'A']),
        'È' | 'É' | 'Ê' | 'Ë' => Some(vec![b'E']),
        'Î' | 'Ï' => Some(vec![b'I']),
        'Ô' | 'Ö' => Some(vec![b'O']),
        'Ù' | 'Û' | 'Ü' => Some(vec![b'U']),
        'Ç' => Some(vec![b'C']),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::Mods;

    #[test]
    fn function_keys() {
        let p = Protocol::default();
        let k = |key| translate(&KeyEvent::down(key, Mods::default()), &p);
        for (key, code) in [
            (Key::Enter, 0x41),
            (Key::PageUp, 0x42),
            (Key::F(5), 0x43),
            (Key::F(1), 0x44),
            (Key::Escape, 0x45),
            (Key::Home, 0x46),
            (Key::Backspace, 0x47),
            (Key::PageDown, 0x48),
            (Key::F(9), 0x49),
        ] {
            assert_eq!(k(key), Some(vec![0x13, code]), "{key:?}");
        }
        assert_eq!(k(Key::Letter(b'A')), None, "letters come as text");
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        assert_eq!(
            translate(&KeyEvent::down(Key::Enter, shift), &p),
            Some(vec![0x0D])
        );
        assert_eq!(translate(&KeyEvent::up(Key::Enter, shift), &p), None);
    }

    #[test]
    fn cursor_keys_wait_for_the_service() {
        let mut p = Protocol::default();
        let up = KeyEvent::down(Key::ArrowUp, Mods::default());
        assert_eq!(translate(&up, &p), None);
        p.extended = true;
        assert_eq!(translate(&up, &p), Some(b"\x1b[A".to_vec()));
        p.short_codes = true;
        assert_eq!(translate(&up, &p), Some(vec![0x0B]));
    }
}
