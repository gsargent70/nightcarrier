//! The Commodore machines that share the PETSCII interpreter.

use nightcarrier_core::Rgb;

use crate::colors::{
    C128_CODE_COLOURS, COLODORE, PET_PHOSPHORS, PLUS4_CODE_COLOURS, TED_COLODORE, VDC_RGBI,
    VIC20_COLODORE,
};

const IDENTITY: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    #[default]
    C64,
    /// VIC-20: 22×23 screen, 8 text colours on 16 backgrounds.
    Vic20,
    /// Plus/4 (and C16): TED colours (16 hues × 8 luminances), flashing.
    Plus4,
    /// PET with the 40-column BASIC 4 editor (4032): monochrome.
    Pet,
    /// PET 8032: 80 columns, monochrome, with extra editor codes.
    Pet80,
    /// C128 in 80-column mode (VDC): RGBI colours, underline, flash.
    C128,
}

impl Model {
    pub fn id(self) -> &'static str {
        match self {
            Model::C64 => "c64",
            Model::Vic20 => "vic20",
            Model::Plus4 => "plus4",
            Model::Pet => "pet",
            Model::Pet80 => "pet80",
            Model::C128 => "c128",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::C64 => "Commodore 64",
            Model::Vic20 => "Commodore VIC-20",
            Model::Plus4 => "Commodore Plus/4",
            Model::Pet => "Commodore PET (40 columns)",
            Model::Pet80 => "Commodore PET 8032 (80 columns)",
            Model::C128 => "Commodore 128 (80 columns)",
        }
    }

    /// Text screen `(columns, rows)`.
    pub fn size(self) -> (usize, usize) {
        match self {
            Model::C64 | Model::Plus4 | Model::Pet => (40, 25),
            Model::Vic20 => (22, 23),
            Model::Pet80 | Model::C128 => (80, 25),
        }
    }

    pub fn palette(self) -> &'static [Rgb] {
        match self {
            Model::C64 => &COLODORE,
            Model::Vic20 => &VIC20_COLODORE,
            Model::Plus4 => &TED_COLODORE,
            Model::Pet | Model::Pet80 => &PET_PHOSPHORS,
            Model::C128 => &VDC_RGBI,
        }
    }

    /// The palette index each of the 16 PETSCII colour codes selects (in
    /// [`crate::colors::colour_for_code`] order).
    pub fn code_colours(self) -> &'static [u8; 16] {
        match self {
            Model::Plus4 => &PLUS4_CODE_COLOURS,
            Model::C128 => &C128_CODE_COLOURS,
            _ => &IDENTITY,
        }
    }

    /// Whether the PETSCII colour codes change the text colour (the PET is
    /// monochrome: they print nothing and change nothing).
    pub fn has_colour_codes(self) -> bool {
        !self.is_pet()
    }

    /// A PET: monochrome, with the BASIC 4 editor's tab codes.
    pub fn is_pet(self) -> bool {
        matches!(self, Model::Pet | Model::Pet80)
    }

    /// Whether the 8032 editor's line codes work: `$15` delete line, `$16`
    /// erase to end of line, `$19` scroll up.
    pub fn has_line_codes(self) -> bool {
        self == Model::Pet80
    }

    /// The colour code (0–15) for palette index `c`, if a code selects it.
    pub fn code_for_palette(self, c: u8) -> Option<u8> {
        if !self.has_colour_codes() {
            return None;
        }
        self.code_colours()
            .iter()
            .position(|&p| p == c)
            .map(|i| i as u8)
    }

    /// The codes that turn flashing text on and off, if any: `$82` / `$84`
    /// on the Plus/4, `$0F` / `$8F` on the C128.
    pub fn flash_codes(self) -> Option<(u8, u8)> {
        match self {
            Model::Plus4 => Some((0x82, 0x84)),
            Model::C128 => Some((0x0F, 0x8F)),
            _ => None,
        }
    }

    /// Whether `$02` / `$82` turn underline on and off (C128).
    pub fn has_underline(self) -> bool {
        self == Model::C128
    }

    /// Whether the screen editor obeys ESC sequences (ESC Q, ESC D, …).
    pub fn has_escape_codes(self) -> bool {
        matches!(self, Model::Plus4 | Model::C128)
    }

    /// The code that sets or clears a tab stop, where TAB (`$09`) works:
    /// `$89` on the PET, `$18` on the C128.
    pub fn tab_set_code(self) -> Option<u8> {
        match self {
            Model::Pet | Model::Pet80 => Some(0x89),
            Model::C128 => Some(0x18),
            _ => None,
        }
    }

    /// The tab stops at power-on, one bit per column (C128: every 8).
    pub fn default_tabs(self) -> u128 {
        match self {
            Model::C128 => (0..80).step_by(8).fold(0, |t, c| t | 1 << c),
            _ => 0,
        }
    }

    /// Whether switching the character set changes only new characters
    /// (the VDC keeps the set in each cell's attribute) rather than the
    /// whole screen.
    pub fn charset_per_cell(self) -> bool {
        self == Model::C128
    }

    /// A valid text colour (palette index) for `fg`.
    pub fn text_colour(self, fg: u8) -> u8 {
        match self {
            Model::C64 | Model::C128 => fg & 15,
            Model::Vic20 => fg % 8,
            Model::Plus4 => fg & 0x7F,
            // Green, white or amber phosphor.
            Model::Pet | Model::Pet80 => match fg {
                1..=3 => fg,
                _ => 1,
            },
        }
    }

    /// How many of the colour codes text can use (the VIC-20's colour RAM
    /// holds 3 bits, so only the first 8; backgrounds use all 16).
    pub fn text_colours(self) -> u8 {
        match self {
            Model::C64 | Model::Plus4 | Model::C128 => 16,
            Model::Vic20 => 8,
            Model::Pet | Model::Pet80 => 0,
        }
    }

    /// What the character ROM is called, for messages.
    pub fn rom_kind(self) -> &'static str {
        match self {
            Model::C64 => "C64 character ROM",
            Model::Vic20 => "VIC-20 character ROM",
            Model::Plus4 => "Plus/4 KERNAL ROM",
            Model::Pet | Model::Pet80 => "PET character ROM",
            Model::C128 => "C128 character ROM",
        }
    }

    /// VICE's folder for this machine and its character ROM file names.
    pub(crate) fn vice_rom(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Model::C64 => ("C64", &["chargen-901225-01.bin", "chargen"]),
            // 901460-03 is the English ROM (-02 is Japanese).
            Model::Vic20 => ("VIC20", &["chargen-901460-03.bin", "chargen"]),
            // The Plus/4's characters are inside its KERNAL ROM (PAL, NTSC).
            Model::Plus4 => (
                "PLUS4",
                &["kernal-318004-05.bin", "kernal-318005-05.bin", "kernal"],
            ),
            // 901447-10 is the BASIC 2 / 4 ROM (-08, for the first PETs,
            // has the two cases swapped).
            Model::Pet | Model::Pet80 => ("PET", &["characters-2.901447-10.bin", "chargen"]),
            // The US ROM: the C64's set, then the C128's own.
            Model::C128 => ("C128", &["chargen-390059-01.bin", "chargen"]),
        }
    }

    /// The name its character ROM is configured under (both PETs share one).
    pub fn rom_id(self) -> &'static str {
        match self {
            Model::Pet80 => "pet",
            m => m.id(),
        }
    }
}
