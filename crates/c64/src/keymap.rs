//! C64 keyboard: host key → C64 keyboard-matrix key → PETSCII.

use nightcarrier_core::{Key, KeyEvent};

/// Matrix index meaning "no key".
pub const NO_KEY: u8 = 64;
pub const KEY_LSHIFT: u8 = 15;
pub const KEY_RSHIFT: u8 = 52;
pub const KEY_CTRL: u8 = 58;
pub const KEY_CBM: u8 = 61;

/// C64 modifier state used to index [`MATRIX_PETSCII`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C64Mod {
    None = 0,
    Shift = 1,
    Ctrl = 2,
    Cbm = 3,
}

const X: u16 = 0xFFFF;

/// PETSCII produced by each matrix key (`row*8 + col`, VICE numbering) for
/// `[none, SHIFT, CTRL, C=]`. `0xFFFF` = nothing. (Spec appendix A.)
#[rustfmt::skip]
pub const MATRIX_PETSCII: [[u16; 4]; 64] = [
    [0x14, 0x94,    X, 0x94], //  0 DEL
    [0x0D, 0x8D,    X, 0x8D], //  1 RETURN
    [0x1D, 0x9D,    X,    X], //  2 CRSR-RT
    [0x88, 0x8C,    X,    X], //  3 F7
    [0x85, 0x89,    X,    X], //  4 F1
    [0x86, 0x8A,    X,    X], //  5 F3
    [0x87, 0x8B,    X,    X], //  6 F5
    [0x11, 0x91,    X,    X], //  7 CRSR-DN
    [0x33, 0x23, 0x1C, 0x96], //  8 3
    [0x57, 0xD7, 0x17, 0xB3], //  9 W
    [0x41, 0xC1, 0x01, 0xB0], // 10 A
    [0x34, 0x24, 0x9F, 0x97], // 11 4
    [0x5A, 0xDA, 0x1A, 0xAD], // 12 Z
    [0x53, 0xD3, 0x13, 0xAE], // 13 S
    [0x45, 0xC5, 0x05, 0xB1], // 14 E
    [   X,    X,    X,    X], // 15 LSHIFT
    [0x35, 0x25, 0x9C, 0x98], // 16 5
    [0x52, 0xD2, 0x12, 0xB2], // 17 R
    [0x44, 0xC4, 0x04, 0xAC], // 18 D
    [0x36, 0x26, 0x1E, 0x99], // 19 6
    [0x43, 0xC3, 0x03, 0xBC], // 20 C
    [0x46, 0xC6, 0x06, 0xBB], // 21 F
    [0x54, 0xD4, 0x14, 0xA3], // 22 T
    [0x58, 0xD8, 0x18, 0xBD], // 23 X
    [0x37, 0x27, 0x1F, 0x9A], // 24 7
    [0x59, 0xD9, 0x19, 0xB7], // 25 Y
    [0x47, 0xC7, 0x07, 0xA5], // 26 G
    [0x38, 0x28, 0x9E, 0x9B], // 27 8
    [0x42, 0xC2, 0x02, 0xBF], // 28 B
    [0x48, 0xC8, 0x08, 0xB4], // 29 H
    [0x55, 0xD5, 0x15, 0xB8], // 30 U
    [0x56, 0xD6, 0x16, 0xBE], // 31 V
    [0x39, 0x29, 0x12,    X], // 32 9
    [0x49, 0xC9, 0x09, 0xA2], // 33 I
    [0x4A, 0xCA, 0x0A, 0xB5], // 34 J
    [0x30,    X, 0x92,    X], // 35 0
    [0x4D, 0xCD, 0x0D, 0xA7], // 36 M
    [0x4B, 0xCB, 0x0B, 0xA1], // 37 K
    [0x4F, 0xCF, 0x0F, 0xB9], // 38 O
    [0x4E, 0xCE, 0x0E, 0xAA], // 39 N
    [0x2B, 0xDB,    X, 0xA6], // 40 +
    [0x50, 0xD0, 0x10, 0xAF], // 41 P
    [0x4C, 0xCC, 0x0C, 0xB6], // 42 L
    [0x2D, 0xDD,    X, 0xDC], // 43 -
    [0x2E, 0x3E,    X,    X], // 44 .
    [0x3A, 0x5B, 0x1B,    X], // 45 :
    [0x40, 0xBA, 0x00, 0xA4], // 46 @
    [0x2C, 0x3C,    X,    X], // 47 ,
    [0x5C, 0xA9, 0x1C, 0xA8], // 48 £
    [0x2A, 0xC0,    X, 0xDF], // 49 *
    [0x3B, 0x5D, 0x1D,    X], // 50 ;
    [0x13, 0x93,    X,    X], // 51 CLR/HOME
    [   X,    X,    X,    X], // 52 RSHIFT
    [0x3D,    X, 0x1F, 0x3D], // 53 =
    [0x5E, 0xDE, 0x1E,    X], // 54 ↑
    [0x2F, 0x3F,    X,    X], // 55 /
    [0x31, 0x21, 0x90, 0x81], // 56 1
    [0x5F, 0x5F,    X, 0x5F], // 57 ←
    [   X,    X,    X,    X], // 58 CTRL
    [0x32, 0x22, 0x05, 0x95], // 59 2
    [0x20, 0xA0,    X,    X], // 60 SPACE
    [   X,    X,    X,    X], // 61 C=
    [0x51, 0xD1, 0x11, 0xAB], // 62 Q
    [0x03, 0x83,    X,    X], // 63 RUN/STOP
];

/// Which host→C64 mapping to use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keymap {
    /// Keys by position, like VICE's default positional map.
    #[default]
    Positional,
    /// Letters/digits by position, punctuation by US symbol.
    Hybrid,
}

/// Result of translating a key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyResult {
    Send(u8),
    /// SHIFT+C= — toggle the character set locally.
    ToggleCharset,
    Nothing,
}

/// Keyboard state that persists between events.
#[derive(Clone, Debug, Default)]
pub struct KeyState {
    /// Host Tab is held — acts as the C64 CTRL key.
    pub ctrl_held: bool,
}

/// Matrix index for letters `A..=Z`.
#[rustfmt::skip]
const LETTERS: [u8; 26] = [
    10, 28, 20, 18, 14, 21, 26, 29, 33, 34, 37, 42, 36,
    39, 38, 41, 62, 17, 13, 22, 30, 31, 9, 23, 25, 12,
];
/// Matrix index for digits `0..=9`.
const DIGITS: [u8; 10] = [35, 56, 59, 8, 11, 16, 19, 24, 27, 32];

/// Positional mapping: key → (matrix key, forced modifier). Spec appendix B,
/// plus explicit entries for navigation keys (which on Windows share the
/// keypad scancodes).
pub fn positional(key: Key) -> Option<(u8, Option<C64Mod>)> {
    use C64Mod::Shift;
    let plain = |m: u8| Some((m, None));
    match key {
        Key::Escape => plain(63),
        Key::Digit(d) if d <= 9 => plain(DIGITS[d as usize]),
        Key::Minus => plain(40),    // +
        Key::Equal => plain(43),    // -
        Key::Backspace => plain(0), // DEL
        Key::Letter(c @ b'A'..=b'Z') => plain(LETTERS[(c - b'A') as usize]),
        Key::BracketLeft => plain(46),  // @
        Key::BracketRight => plain(49), // *
        Key::Enter | Key::NumpadEnter => plain(1),
        Key::ControlLeft => plain(KEY_CBM),
        Key::Semicolon => plain(45), // :
        Key::Quote => plain(50),     // ;
        Key::Backquote => plain(57), // ←
        Key::ShiftLeft => plain(KEY_LSHIFT),
        Key::Backslash => plain(53), // =
        Key::Comma => plain(47),
        Key::Period => plain(44),
        Key::Slash => plain(55),
        Key::ShiftRight => plain(KEY_RSHIFT),
        Key::Space => plain(60),
        Key::F(1) => plain(4),
        Key::F(2) => Some((4, Some(Shift))),
        Key::F(3) => plain(5),
        Key::F(4) => Some((5, Some(Shift))),
        Key::F(5) => plain(6),
        Key::F(6) => Some((6, Some(Shift))),
        Key::F(7) => plain(3),
        Key::F(8) => Some((3, Some(Shift))),
        Key::Numpad(7) | Key::Home => plain(51), // CLR/HOME
        Key::Numpad(8) | Key::ArrowUp => Some((7, Some(Shift))),
        Key::Numpad(4) | Key::ArrowLeft => Some((2, Some(Shift))),
        Key::Numpad(6) | Key::ArrowRight => plain(2),
        Key::Numpad(2) | Key::ArrowDown => plain(7),
        Key::Numpad(1) | Key::End => plain(57),       // ←
        Key::Numpad(3) | Key::PageDown => plain(54),  // ↑
        Key::Numpad(0) | Key::Insert => plain(48),    // £
        Key::NumpadDecimal | Key::Delete => plain(0), // DEL
        _ => None,
    }
}

/// Hybrid (symbolic) mapping: a character typed in the user's own keyboard
/// layout → the PETSCII byte that shows the same character.
/// `None` = no PETSCII equivalent (the character is swallowed).
pub fn hybrid_char(ch: char) -> Option<u8> {
    Some(match ch {
        'a'..='z' => ch.to_ascii_uppercase() as u8, // PETSCII unshifted letters
        'A'..='Z' => ch as u8 + 0x80,               // PETSCII shifted letters
        '!'..='?' | '@' | '[' | ']' => ch as u8,
        '£' | '\\' => 0x5C,
        '^' | '↑' => 0x5E,
        '_' | '`' | '←' => 0x5F,
        '{' => b'[',
        '}' => b']',
        '|' => 0xDD,
        'π' => 0xFF,
        _ => return None,
    })
}

/// Keys whose printable output arrives as text input in Hybrid mode.
fn produces_text(key: Key) -> bool {
    matches!(
        key,
        Key::Letter(_)
            | Key::Digit(_)
            | Key::Minus
            | Key::Equal
            | Key::BracketLeft
            | Key::BracketRight
            | Key::Backslash
            | Key::Semicolon
            | Key::Quote
            | Key::Comma
            | Key::Period
            | Key::Slash
            | Key::Backquote
    )
}

/// Text input for the Hybrid keymap. While CTRL (Tab) is held the character
/// is consumed but not sent — the key event produces the CTRL code instead.
pub fn translate_text(map: Keymap, state: &KeyState, ch: char) -> Option<Option<u8>> {
    match map {
        Keymap::Positional => None,
        Keymap::Hybrid if state.ctrl_held || ch == ' ' => Some(None),
        Keymap::Hybrid => Some(hybrid_char(ch)),
    }
}

/// Translate one host key event.
///
/// Host conventions (both maps): Shift = SHIFT, **left Ctrl = C=**,
/// **Tab held = CTRL**, Ctrl+Shift = SHIFT+C= (charset toggle).
pub fn translate(map: Keymap, state: &mut KeyState, ev: &KeyEvent) -> KeyResult {
    // Hybrid follows the user's layout; Positional uses physical positions.
    let key = match map {
        Keymap::Positional => ev.key,
        Keymap::Hybrid => ev.logical,
    };
    if key == Key::Tab {
        state.ctrl_held = ev.pressed;
        return KeyResult::Nothing;
    }
    if !ev.pressed {
        return KeyResult::Nothing;
    }
    if ev.mods.shift && ev.mods.ctrl {
        return if ev.repeat {
            KeyResult::Nothing
        } else {
            KeyResult::ToggleCharset
        };
    }
    let modifier_mode = || {
        if state.ctrl_held {
            C64Mod::Ctrl
        } else if ev.mods.shift {
            C64Mod::Shift
        } else if ev.mods.ctrl {
            C64Mod::Cbm
        } else {
            C64Mod::None
        }
    };

    // In Hybrid mode printable keys arrive via `translate_text` instead,
    // except with C= (Ctrl) or CTRL (Tab), which produce no host text.
    if map == Keymap::Hybrid && !ev.mods.ctrl && !state.ctrl_held && produces_text(key) {
        return KeyResult::Nothing;
    }
    let (matrix, mode) = match positional(key) {
        Some((m, forced)) => (m, forced.unwrap_or_else(modifier_mode)),
        None => return KeyResult::Nothing,
    };
    match MATRIX_PETSCII
        .get(matrix as usize)
        .map(|row| row[mode as usize])
    {
        Some(code) if code != X => KeyResult::Send(code as u8),
        _ => KeyResult::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::Mods;

    fn press(map: Keymap, st: &mut KeyState, key: Key, mods: Mods) -> KeyResult {
        translate(map, st, &KeyEvent::down(key, mods))
    }
    const NONE: Mods = Mods {
        shift: false,
        ctrl: false,
        alt: false,
    };
    const SHIFT: Mods = Mods {
        shift: true,
        ctrl: false,
        alt: false,
    };
    const CTRL: Mods = Mods {
        shift: false,
        ctrl: true,
        alt: false,
    };

    #[test]
    fn positional_basics() {
        let mut st = KeyState::default();
        let p = Keymap::Positional;
        assert_eq!(
            press(p, &mut st, Key::Letter(b'A'), NONE),
            KeyResult::Send(0x41)
        );
        assert_eq!(
            press(p, &mut st, Key::Letter(b'A'), SHIFT),
            KeyResult::Send(0xC1)
        );
        assert_eq!(
            press(p, &mut st, Key::Letter(b'A'), CTRL),
            KeyResult::Send(0xB0)
        ); // C=
        assert_eq!(press(p, &mut st, Key::Enter, NONE), KeyResult::Send(0x0D));
        assert_eq!(press(p, &mut st, Key::Escape, NONE), KeyResult::Send(0x03));
        assert_eq!(press(p, &mut st, Key::F(2), NONE), KeyResult::Send(0x89));
        assert_eq!(press(p, &mut st, Key::ArrowUp, NONE), KeyResult::Send(0x91));
        assert_eq!(press(p, &mut st, Key::Minus, NONE), KeyResult::Send(b'+'));
        assert_eq!(press(p, &mut st, Key::ShiftLeft, NONE), KeyResult::Nothing);
    }

    #[test]
    fn tab_acts_as_ctrl_while_held() {
        let mut st = KeyState::default();
        let p = Keymap::Positional;
        translate(p, &mut st, &KeyEvent::down(Key::Tab, NONE));
        assert_eq!(
            press(p, &mut st, Key::Digit(2), NONE),
            KeyResult::Send(0x05)
        ); // white
        translate(p, &mut st, &KeyEvent::up(Key::Tab, NONE));
        assert_eq!(
            press(p, &mut st, Key::Digit(2), NONE),
            KeyResult::Send(b'2')
        );
    }

    #[test]
    fn ctrl_shift_toggles_charset() {
        let mut st = KeyState::default();
        let both = Mods {
            shift: true,
            ctrl: true,
            alt: false,
        };
        assert_eq!(
            press(Keymap::Positional, &mut st, Key::ShiftLeft, both),
            KeyResult::ToggleCharset
        );
    }

    #[test]
    fn hybrid_text_and_keys() {
        let mut st = KeyState::default();
        let h = Keymap::Hybrid;
        let t = |st: &KeyState, c| translate_text(h, st, c);
        assert_eq!(t(&st, '"'), Some(Some(b'"')));
        assert_eq!(t(&st, '@'), Some(Some(b'@')));
        assert_eq!(t(&st, 'q'), Some(Some(b'Q')));
        assert_eq!(t(&st, 'Q'), Some(Some(0xD1)));
        assert_eq!(t(&st, '~'), Some(None));
        assert_eq!(translate_text(Keymap::Positional, &st, 'q'), None);
        // printable keys are left to text input…
        assert_eq!(
            press(h, &mut st, Key::Letter(b'Q'), NONE),
            KeyResult::Nothing
        );
        // …but C= combinations and non-printing keys use the matrix
        assert_eq!(
            press(h, &mut st, Key::Digit(5), CTRL),
            KeyResult::Send(0x98)
        );
        assert_eq!(press(h, &mut st, Key::Enter, NONE), KeyResult::Send(0x0D));
        assert_eq!(press(h, &mut st, Key::Space, SHIFT), KeyResult::Send(0xA0));
        // CTRL (Tab held): text swallowed, key event sends the control code
        translate(h, &mut st, &KeyEvent::down(Key::Tab, NONE));
        assert_eq!(t(&st, 'r'), Some(None));
        assert_eq!(
            press(h, &mut st, Key::Letter(b'R'), NONE),
            KeyResult::Send(0x12)
        );
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use nightcarrier_core::Mods;

    #[test]
    fn positional_uses_scancode_hybrid_uses_layout() {
        // AZERTY: the key at US position `Q` types `A`.
        let ev = KeyEvent::down(Key::Letter(b'Q'), Mods::default()).with_logical(Key::Letter(b'A'));
        let mut st = KeyState::default();
        assert_eq!(
            translate(Keymap::Positional, &mut st, &ev),
            KeyResult::Send(b'Q')
        );
        // Hybrid takes the character from text input; the key event is ignored.
        assert_eq!(translate(Keymap::Hybrid, &mut st, &ev), KeyResult::Nothing);
        assert_eq!(translate_text(Keymap::Hybrid, &st, 'a'), Some(Some(b'A')));
    }
}
