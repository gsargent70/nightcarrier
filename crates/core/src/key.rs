//! Host-independent physical keyboard events.
//!
//! Keys are named by their *position* on a US PC keyboard (like evdev / USB
//! HID usage codes), so positional keymaps work regardless of the user's
//! layout. Symbolic keymaps can derive the US symbol from key + shift.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Escape,
    /// Top-row `` ` `` / `~`.
    Backquote,
    /// Top-row digit 0–9.
    Digit(u8),
    Minus,
    Equal,
    Backspace,
    Tab,
    /// Letter key, `b'A'..=b'Z'`.
    Letter(u8),
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Enter,
    Comma,
    Period,
    Slash,
    Space,
    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    CapsLock,
    /// Function key F1–F24.
    F(u8),
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// Keypad digit 0–9.
    Numpad(u8),
    NumpadDecimal,
    NumpadEnter,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// Physical position (scancode), for positional keymaps.
    pub key: Key,
    /// The same key as interpreted by the user's keyboard layout (e.g. the
    /// key at the US `Q` position is `Letter(b'A')` on AZERTY). Symbolic
    /// keymaps use this. Equal to `key` when the host cannot tell.
    pub logical: Key,
    pub pressed: bool,
    pub repeat: bool,
    pub mods: Mods,
}

impl KeyEvent {
    pub fn down(key: Key, mods: Mods) -> Self {
        KeyEvent {
            key,
            logical: key,
            pressed: true,
            repeat: false,
            mods,
        }
    }
    pub fn up(key: Key, mods: Mods) -> Self {
        KeyEvent {
            pressed: false,
            ..KeyEvent::down(key, mods)
        }
    }
    /// Set the layout-interpreted key.
    pub fn with_logical(mut self, logical: Key) -> Self {
        self.logical = logical;
        self
    }
}
