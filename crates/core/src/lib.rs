#![forbid(unsafe_code)]
//! Machine-independent building blocks for NightCarrier.
//!
//! * [`Screen`] — an unlimited-scrollback grid of [`Row`]s of [`Cell`]s, with a
//!   viewport of `height` rows at the bottom inside which cursor control
//!   acts, or an optional fixed-size mode that behaves like the
//!   real machine's screen.
//! * [`Machine`] — the plug-in interface each retro platform (C64, Atari, ANSI…)
//!   implements: byte interpreter, keymap, palette, font and export formats.
//! * [`KeyEvent`] — a host-independent physical key event.

pub mod cell;
pub mod font;
pub mod key;
pub mod machine;
pub mod palette;
pub mod paths;
pub mod screen;
pub mod selection;

pub use cell::{Attrs, Cell, DEFAULT_BG, Row};
pub use font::BitmapFont;
pub use key::{Key, KeyEvent, Mods};
pub use machine::{
    ColourRole, Cursor, CursorColour, CursorShape, ExportFormat, FontSource, Geometry, Machine,
    NativeFormat, Rgb,
};
pub use screen::Screen;
pub use selection::{Point, Selection};
