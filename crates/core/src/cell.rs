//! Screen cells and rows.

use std::ops::BitOr;

/// Cell attribute bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs(u8);

impl Attrs {
    pub const NONE: Attrs = Attrs(0);
    /// Reverse video.
    pub const REVERSE: Attrs = Attrs(1 << 0);
    /// Alternate character set (C64: lower/upper-case set).
    pub const ALT_CHARSET: Attrs = Attrs(1 << 1);
    pub const BLINK: Attrs = Attrs(1 << 2);
    pub const BOLD: Attrs = Attrs(1 << 3);
    pub const UNDERLINE: Attrs = Attrs(1 << 4);
    pub const ITALIC: Attrs = Attrs(1 << 5);

    pub const fn bits(self) -> u8 {
        self.0
    }
    pub const fn contains(self, other: Attrs) -> bool {
        self.0 & other.0 == other.0
    }
    pub fn insert(&mut self, other: Attrs) {
        self.0 |= other.0;
    }
    pub fn remove(&mut self, other: Attrs) {
        self.0 &= !other.0;
    }
    pub fn set(&mut self, other: Attrs, on: bool) {
        if on {
            self.insert(other)
        } else {
            self.remove(other)
        }
    }
}

impl BitOr for Attrs {
    type Output = Attrs;
    fn bitor(self, rhs: Attrs) -> Attrs {
        Attrs(self.0 | rhs.0)
    }
}

/// Background index meaning "use the screen's background colour".
pub const DEFAULT_BG: u8 = 0xFF;

/// One character cell.
///
/// `code` is machine-specific (for the C64 it is the PETSCII byte as
/// received). `code == 0` means an empty cell that was never written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub code: u32,
    pub fg: u8,
    pub bg: u8,
    pub attrs: Attrs,
}

impl Cell {
    pub const EMPTY: Cell = Cell {
        code: 0,
        fg: 0,
        bg: DEFAULT_BG,
        attrs: Attrs::NONE,
    };

    pub const fn is_empty(&self) -> bool {
        self.code == 0
    }
}

impl Default for Cell {
    fn default() -> Self {
        Cell::EMPTY
    }
}

/// A row of cells. Rows are variable length: cells are only materialised up
/// to the right-most column that was written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub cells: Vec<Cell>,
    /// Set on the row where a clear-screen happened in scrollback mode; the
    /// renderer draws it as a separator line instead of text.
    pub separator: bool,
}
