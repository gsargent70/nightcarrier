//! egui key → NightCarrier physical key.

use eframe::egui::Key as E;
use nightcarrier_core::Key as K;

pub fn map(k: E) -> K {
    match k {
        E::Escape => K::Escape,
        E::Tab => K::Tab,
        E::Backspace => K::Backspace,
        E::Enter => K::Enter,
        E::Space => K::Space,
        E::Insert => K::Insert,
        E::Delete => K::Delete,
        E::Home => K::Home,
        E::End => K::End,
        E::PageUp => K::PageUp,
        E::PageDown => K::PageDown,
        E::ArrowUp => K::ArrowUp,
        E::ArrowDown => K::ArrowDown,
        E::ArrowLeft => K::ArrowLeft,
        E::ArrowRight => K::ArrowRight,
        E::Minus => K::Minus,
        E::Equals => K::Equal,
        E::OpenBracket => K::BracketLeft,
        E::CloseBracket => K::BracketRight,
        E::Backslash => K::Backslash,
        E::Semicolon => K::Semicolon,
        E::Quote => K::Quote,
        E::Comma => K::Comma,
        E::Period => K::Period,
        E::Slash => K::Slash,
        E::Backtick => K::Backquote,
        // Shifted symbols egui reports as their own keys → their US base key
        E::Colon => K::Semicolon,
        E::Questionmark => K::Slash,
        E::Exclamationmark => K::Digit(1),
        E::Pipe => K::Backslash,
        E::Plus => K::Equal,
        E::OpenCurlyBracket => K::BracketLeft,
        E::CloseCurlyBracket => K::BracketRight,
        other => {
            let name = other.name();
            let b = name.as_bytes();
            if b.len() == 1 && b[0].is_ascii_uppercase() {
                K::Letter(b[0])
            } else if b.len() == 1 && b[0].is_ascii_digit() {
                K::Digit(b[0] - b'0')
            } else if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse().ok()) {
                K::F(n)
            } else {
                K::Other
            }
        }
    }
}
