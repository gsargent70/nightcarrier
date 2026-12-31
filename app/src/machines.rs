//! Machine-profile registry. Adding a platform = one entry in `AVAILABLE`,
//! one arm in `new_machine` and `find_font`, plus a crate implementing
//! `nightcarrier_core::Machine`.

use std::path::{Path, PathBuf};

use nightcarrier_book::FontChoice;
use nightcarrier_core::{BitmapFont, Machine};

/// `(id, display name)` of every available profile.
pub const AVAILABLE: &[(&str, &str)] = &[
    ("c64", "Commodore 64"),
    ("vic20", "Commodore VIC-20"),
    ("plus4", "Commodore Plus/4"),
    ("pet", "Commodore PET (40 columns)"),
    ("pet80", "Commodore PET 8032 (80 columns)"),
    ("c128", "Commodore 128 (80 columns)"),
    ("atari", "Atari 8-bit"),
    ("atarist", "Atari ST"),
    ("apple2", "Apple II (40 columns)"),
    ("apple2-80", "Apple II (80 columns)"),
    ("ansi", "ANSI / PC"),
    ("vt52", "VT52"),
    ("cpm", "CP/M (ADM-3A / Kaypro)"),
    ("msx", "MSX (40 columns)"),
    ("msx-80", "MSX (80 columns)"),
    ("amiga", "Amiga ANSI"),
    ("viewdata", "Viewdata"),
    ("minitel", "Minitel"),
    ("coco", "Tandy Color Computer"),
];

/// The profile id actually used for `id` (unknown ids fall back to the C64).
pub fn resolve(id: &str) -> &'static str {
    AVAILABLE
        .iter()
        .find(|(known, _)| *known == id)
        .map_or("c64", |(known, _)| known)
}

pub fn display_name(id: &str) -> &'static str {
    AVAILABLE
        .iter()
        .find(|(known, _)| *known == resolve(id))
        .map_or("Commodore 64", |(_, n)| n)
}

/// Starting text and background colours for a new entry on machine `id`.
pub fn default_colours(id: &str) -> (u8, u8) {
    match resolve(id) {
        "atari" => (0x0A, 0x94), // the Atari's own blue screen
        "apple2" | "apple2-80" => (nightcarrier_apple2::DEFAULT_FG, 0), // green screen
        "ansi" => (7, 0),        // light grey on black
        "vt52" | "cpm" | "atarist" => (nightcarrier_vt52::default_fg(vt52_flavour(id)), 0),
        "msx" | "msx-80" => nightcarrier_vt52::MSX_COLOURS, // white on dark blue
        "amiga" => (7, 0),                                  // white on black
        "viewdata" | "minitel" => (7, 0),                   // white on black
        "coco" => nightcarrier_coco::DEFAULT_COLOURS,       // dark green on green
        "vic20" => (1, 0),         // white on black (BBSes send white text)
        "plus4" => (0x71, 0),      // white on black
        "pet" | "pet80" => (1, 0), // green phosphor
        "c128" => (15, 0),         // white on black
        _ => (15, 0),              // C64: light grey on black
    }
}

/// The VT52 crate's flavour for `id`.
fn vt52_flavour(id: &str) -> nightcarrier_vt52::Flavour {
    match resolve(id) {
        "cpm" => nightcarrier_vt52::Flavour::Kaypro,
        "atarist" => nightcarrier_vt52::Flavour::AtariSt,
        "msx" | "msx-80" => nightcarrier_vt52::Flavour::Msx,
        _ => nightcarrier_vt52::Flavour::Dec,
    }
}

/// Short tag for lists ("C64", "Atari").
pub fn short_name(id: &str) -> &'static str {
    match resolve(id) {
        "vt52" => "VT52",
        "cpm" => "CP/M",
        "atarist" => "Atari ST",
        "msx" => "MSX",
        "msx-80" => "MSX 80",
        "atari" => "Atari",
        "apple2" => "Apple II",
        "apple2-80" => "Apple 80",
        "ansi" => "ANSI",
        "amiga" => "Amiga",
        "viewdata" => "Viewdata",
        "minitel" => "Minitel",
        "coco" => "CoCo",
        "vic20" => "VIC-20",
        "plus4" => "Plus/4",
        "pet" => "PET",
        "pet80" => "PET 80",
        "c128" => "C128",
        _ => "C64",
    }
}

/// A profile with no font loaded (cheap; for palettes and previews).
pub fn new_machine(id: &str) -> Box<dyn Machine> {
    match resolve(id) {
        "atari" => Box::new(nightcarrier_atari::Atari::new()),
        "apple2" => Box::new(nightcarrier_apple2::Apple2::new()),
        "apple2-80" => Box::new(nightcarrier_apple2::Apple2::columns80()),
        "ansi" => Box::new(nightcarrier_ansi::Ansi::new()),
        "vt52" => Box::new(nightcarrier_vt52::Vt52::new()),
        "cpm" => Box::new(nightcarrier_vt52::Vt52::cpm()),
        "atarist" => Box::new(nightcarrier_vt52::Vt52::atari_st()),
        "msx" => Box::new(nightcarrier_vt52::Vt52::msx()),
        "msx-80" => Box::new(nightcarrier_vt52::Vt52::msx80()),
        "amiga" => Box::new(nightcarrier_ansi::Ansi::amiga()),
        "viewdata" => Box::new(nightcarrier_viewdata::Viewdata::new()),
        "minitel" => Box::new(nightcarrier_minitel::Minitel::new()),
        "coco" => Box::new(nightcarrier_coco::Coco::new()),
        "vic20" => Box::new(nightcarrier_c64::C64::vic20()),
        "plus4" => Box::new(nightcarrier_c64::C64::plus4()),
        "pet" => Box::new(nightcarrier_c64::C64::pet()),
        "pet80" => Box::new(nightcarrier_c64::C64::pet80()),
        "c128" => Box::new(nightcarrier_c64::C64::c128()),
        _ => Box::new(nightcarrier_c64::C64::new()),
    }
}

/// Construct a profile and load its font, as chosen in Settings.
pub fn create(id: &str, choice: FontChoice) -> (Box<dyn Machine>, FontInfo) {
    let info = load_font(id, choice);
    let mut m = new_machine(id);
    m.set_font(info.font.clone());
    (m, info)
}

/// The fonts an ANSI board may switch to with SyncTERM's CTerm font
/// numbers (TERM-23), from the profiles that have them, each loaded as
/// Settings chooses for that profile: 32–35 Commodore 64 and 128 upper and
/// lower case, 36 Atari, 40 and 42 Topaz (the Amiga font), 43 Prestel
/// (Viewdata) and 44 Atari ST. Each is laid out in the order bytes are
/// drawn: Commodore and Prestel by screen code, Atari by ATASCII.
pub fn font_source(config: &nightcarrier_book::Config) -> nightcarrier_core::FontSource {
    let choices: Vec<(&'static str, Choice)> = ["c64", "c128", "atari", "amiga", "atarist"]
        .into_iter()
        .map(|id| (id, Choice::from(config.font_choice(id))))
        .collect();
    std::sync::Arc::new(move |number| {
        let font = |id: &str| {
            let c = &choices.iter().find(|c| c.0 == id)?.1;
            load_font(id, c.as_choice()).font
        };
        match number {
            32 | 33 => slice(&font("c64")?, usize::from(number - 32) * 256),
            34 | 35 => slice(&font("c128")?, usize::from(number - 34) * 256),
            36 => {
                use nightcarrier_atari::font::internal_code;
                let f = font("atari")?;
                Some(pick(&f, |b| {
                    Some((u16::from(internal_code(b & 0x7F)), b & 0x80 != 0))
                }))
            }
            40 | 42 => slice(&font("amiga")?, 0),
            43 => {
                use nightcarrier_viewdata::font::mosaic_bits;
                let f = nightcarrier_viewdata::font::build();
                // 0x20–0x7F letters; with bit 7 set, the contiguous mosaics.
                Some(pick(&f, |b| {
                    let c = b & 0x7F;
                    let mosaic = b & 0x80 != 0 && !(0x40..0x60).contains(&c);
                    match c {
                        0..0x20 => None,
                        _ if mosaic => Some(((96 * 3 + mosaic_bits(c)) as u16, false)),
                        _ => Some((u16::from(c - 0x20), false)),
                    }
                }))
            }
            44 => slice(&font("atarist")?, 0),
            _ => None,
        }
    })
}

/// A font choice that can be kept (a [`FontChoice`] borrows the config).
enum Choice {
    Auto,
    Builtin,
    File(PathBuf),
}

impl From<FontChoice<'_>> for Choice {
    fn from(c: FontChoice) -> Self {
        match c {
            FontChoice::Auto => Choice::Auto,
            FontChoice::Builtin => Choice::Builtin,
            FontChoice::File(p) => Choice::File(p.to_path_buf()),
        }
    }
}

impl Choice {
    fn as_choice(&self) -> FontChoice<'_> {
        match self {
            Choice::Auto => FontChoice::Auto,
            Choice::Builtin => FontChoice::Builtin,
            Choice::File(p) => FontChoice::File(p),
        }
    }
}

/// Glyphs `from..from + 256` of `font`; `None` if it has fewer.
fn slice(font: &BitmapFont, from: usize) -> Option<BitmapFont> {
    (font.glyph_count() >= from + 256)
        .then(|| pick(font, |b| Some(((from + usize::from(b)) as u16, false))))
}

/// A 256-glyph font: byte `b` draws `font`'s glyph `map(b)`, inverted
/// when asked; `None` is blank.
fn pick(font: &BitmapFont, map: impl Fn(u8) -> Option<(u16, bool)>) -> BitmapFont {
    let mut data = Vec::with_capacity(256 * font.height as usize * font.stride());
    let full: u16 = if font.width >= 16 {
        0xFFFF
    } else {
        !(0xFFFF >> font.width)
    };
    for b in 0..=255u8 {
        let m = map(b);
        for y in 0..font.height {
            let mut bits = match m {
                Some((g, _)) if (g as usize) < font.glyph_count() => {
                    if font.stride() == 2 {
                        font.wide_row(g, y)
                    } else {
                        u16::from(font.row(g, y)) << 8
                    }
                }
                _ => 0,
            };
            if m.is_some_and(|m| m.1) {
                bits = !bits & full;
            }
            if font.stride() == 2 {
                data.extend_from_slice(&bits.to_be_bytes());
            } else {
                data.push((bits >> 8) as u8);
            }
        }
    }
    BitmapFont::new(font.width, font.height, data)
}

/// Which font a machine ended up with, and why.
#[derive(Clone, Debug, Default)]
pub struct FontInfo {
    pub font: Option<BitmapFont>,
    /// The file it came from.
    pub path: Option<PathBuf>,
    /// The built-in font's name, if that's what is used.
    pub builtin: Option<&'static str>,
    /// Why the configured file couldn't be used (the search was used instead).
    pub problem: Option<String>,
    /// What the font is called for this machine ("character ROM", …).
    pub kind: &'static str,
}

impl FontInfo {
    /// Status-bar text: file name only.
    pub fn short_note(&self) -> String {
        let mut s = match &self.path {
            Some(p) => format!(
                "font: {}",
                p.file_name()
                    .map_or(p.to_string_lossy(), |f| f.to_string_lossy())
            ),
            None if self.builtin.is_some() => "font: built-in".into(),
            None => format!("no {} — text fallback", self.kind),
        };
        if self.problem.is_some() {
            s.push_str(" — chosen file failed, see Settings");
        }
        s
    }

    /// Hover text: full path and any problem.
    pub fn long_note(&self) -> String {
        let mut s = match (&self.path, self.builtin) {
            (Some(p), _) => format!("{}: {}", self.kind, p.display()),
            (None, Some(name)) => format!("Built-in font: {name}"),
            (None, None) => format!("No {} found; drawing approximate characters.", self.kind),
        };
        if let Some(e) = &self.problem {
            s.push_str(&format!("\nChosen file not used: {e}"));
        }
        s
    }
}

type LoadFn = fn(&Path) -> std::io::Result<BitmapFont>;
type FindFn = fn() -> Option<(PathBuf, BitmapFont)>;

/// Load the font for profile `id`. A chosen file comes first; if it fails,
/// or none is chosen, the machine's well-known locations; then the built-in
/// font, where there is one.
pub fn load_font(id: &str, choice: FontChoice) -> FontInfo {
    if let Some(name) = builtin_only(id) {
        return FontInfo {
            font: Some(match resolve(id) {
                "minitel" => nightcarrier_minitel::font::build(),
                "coco" => nightcarrier_coco::font::build(),
                _ => nightcarrier_viewdata::font::build(),
            }),
            builtin: Some(name),
            kind: if resolve(id) == "coco" {
                "CoCo font"
            } else {
                "teletext font"
            },
            ..FontInfo::default()
        };
    }
    let (kind, load, find): (&'static str, LoadFn, FindFn) = match resolve(id) {
        "atari" => (
            "Atari character set",
            nightcarrier_atari::font::load,
            nightcarrier_atari::font::find,
        ),
        "msx" | "msx-80" => (
            "MSX BIOS ROM",
            nightcarrier_vt52::msx::load,
            nightcarrier_vt52::msx::find,
        ),
        "atarist" => (
            "Atari ST TOS ROM",
            nightcarrier_vt52::st::load,
            nightcarrier_vt52::st::find,
        ),
        "apple2" | "apple2-80" => (
            "Apple II video ROM",
            nightcarrier_apple2::font::load,
            nightcarrier_apple2::font::find,
        ),
        "ansi" | "vt52" | "cpm" => (
            "PC font",
            nightcarrier_ansi::font::load,
            nightcarrier_ansi::font::find,
        ),
        "amiga" => (
            "Amiga font",
            nightcarrier_ansi::amiga::load,
            nightcarrier_ansi::amiga::find,
        ),
        "vic20" => (
            "VIC-20 character ROM",
            nightcarrier_c64::chargen::load,
            nightcarrier_c64::chargen::find_vic20,
        ),
        "plus4" => (
            "Plus/4 KERNAL ROM",
            nightcarrier_c64::chargen::load_plus4,
            nightcarrier_c64::chargen::find_plus4,
        ),
        "pet" | "pet80" => (
            "PET character ROM",
            nightcarrier_c64::chargen::load_pet,
            nightcarrier_c64::chargen::find_pet,
        ),
        "c128" => (
            "C128 character ROM",
            nightcarrier_c64::chargen::load_c128,
            nightcarrier_c64::chargen::find_c128,
        ),
        _ => (
            "C64 character ROM",
            nightcarrier_c64::chargen::load,
            nightcarrier_c64::chargen::find,
        ),
    };
    let mut info = FontInfo {
        kind,
        ..FontInfo::default()
    };
    if let FontChoice::File(p) = choice {
        match load(p) {
            Ok(font) => {
                info.font = Some(font);
                info.path = Some(p.to_path_buf());
                return info;
            }
            Err(e) => info.problem = Some(e.to_string()),
        }
    }
    let builtin = builtin_font(id);
    let want_builtin = choice == FontChoice::Builtin && builtin.is_some();
    if !want_builtin && let Some((path, font)) = find() {
        info.font = Some(font);
        info.path = Some(path);
    } else if let Some((name, font)) = builtin {
        info.font = Some(font);
        info.builtin = Some(name);
    }
    info
}

/// The machine whose font setting `id` uses (both PETs share one ROM, and
/// so do both Apple IIs).
pub fn font_owner(id: &str) -> &'static str {
    match resolve(id) {
        "pet80" => "pet",
        "apple2-80" => "apple2",
        "msx-80" => "msx",
        // Plain ASCII: the ANSI / PC profile's font.
        "vt52" | "cpm" => "ansi",
        other => other,
    }
}

/// The built-in font machine `id` can use in place of a file, and its name.
/// They are made from Unscii, which is in the public domain.
pub fn builtin_font(id: &str) -> Option<(&'static str, BitmapFont)> {
    use nightcarrier_c64::{Model, chargen::builtin};
    let commodore = |m| Some(("Commodore (Unscii, public domain)", builtin(m)));
    match resolve(id) {
        "c64" => commodore(Model::C64),
        "vic20" => commodore(Model::Vic20),
        "plus4" => commodore(Model::Plus4),
        "pet" => commodore(Model::Pet),
        "pet80" => commodore(Model::Pet80),
        "c128" => commodore(Model::C128),
        "atari" => Some((
            "Atari (Unscii, public domain)",
            nightcarrier_atari::font::builtin(),
        )),
        "msx" | "msx-80" => Some((
            "MSX (Unscii, public domain)",
            nightcarrier_vt52::msx::builtin(),
        )),
        "atarist" => Some((
            "Atari ST (Unscii, public domain)",
            nightcarrier_vt52::st::builtin(),
        )),
        "apple2" | "apple2-80" => Some((
            "Apple II (Unscii, public domain)",
            nightcarrier_apple2::font::builtin(),
        )),
        "ansi" | "vt52" | "cpm" => Some((
            "PC CP437 (Unscii, public domain)",
            nightcarrier_ansi::font::builtin(),
        )),
        "amiga" => Some((
            "Latin-1 (Unscii, public domain)",
            nightcarrier_ansi::amiga::builtin(),
        )),
        _ => None,
    }
}

/// The name of machine `id`'s font when it's always the built-in one
/// (Viewdata's SAA5050 set comes from the CC0 Bedstead font, and so do
/// the Minitel's letters; the CoCo's own are inside its video chip).
pub fn builtin_only(id: &str) -> Option<&'static str> {
    match resolve(id) {
        "viewdata" => Some("built-in SAA5050 (Bedstead, CC0)"),
        "minitel" => Some("built-in Minitel set (Bedstead, CC0)"),
        "coco" => Some("built-in CoCo set (Unscii, public domain)"),
        _ => None,
    }
}

/// Character sets machine `id` offers, as `(id, label)` (empty: no choice).
pub fn charsets(id: &str) -> &'static [(&'static str, &'static str)] {
    new_machine(id).charsets()
}

/// Label for an entry's character set ("" means the machine's default).
pub fn charset_label(machine: &str, charset: &str) -> &'static str {
    let sets = charsets(machine);
    sets.iter()
        .find(|(id, _)| *id == charset)
        .or(sets.first())
        .map_or("", |(_, label)| label)
}

/// Validate a font file for `id` without changing anything.
pub fn check_font(id: &str, path: &Path) -> Result<(), String> {
    match resolve(id) {
        "atari" => nightcarrier_atari::font::load(path).map(drop),
        "apple2" | "apple2-80" => nightcarrier_apple2::font::load(path).map(drop),
        "atarist" => nightcarrier_vt52::st::load(path).map(drop),
        "msx" | "msx-80" => nightcarrier_vt52::msx::load(path).map(drop),
        "ansi" | "vt52" | "cpm" => nightcarrier_ansi::font::load(path).map(drop),
        "amiga" => nightcarrier_ansi::amiga::load(path).map(drop),
        "viewdata" | "minitel" | "coco" => {
            return Err(format!("{} uses its built-in font", display_name(id)));
        }
        "plus4" => nightcarrier_c64::chargen::load_plus4(path).map(drop),
        "pet" | "pet80" => nightcarrier_c64::chargen::load_pet(path).map(drop),
        "c128" => nightcarrier_c64::chargen::load_c128(path).map(drop),
        _ => nightcarrier_c64::chargen::load(path).map(drop),
    }
    .map_err(|e| e.to_string())
}

/// Font search locations for `id`, for the Settings hover text.
pub fn font_search_paths(id: &str) -> Vec<PathBuf> {
    match resolve(id) {
        "atari" => nightcarrier_atari::font::search_paths(),
        "apple2" | "apple2-80" => nightcarrier_apple2::font::search_paths(),
        "atarist" => nightcarrier_vt52::st::search_paths(),
        "msx" | "msx-80" => nightcarrier_vt52::msx::search_paths(),
        "ansi" | "vt52" | "cpm" => nightcarrier_ansi::font::search_paths(),
        "amiga" => nightcarrier_ansi::amiga::search_paths(),
        "viewdata" | "minitel" | "coco" => Vec::new(),
        "vic20" => nightcarrier_c64::chargen::search_paths_for(nightcarrier_c64::Model::Vic20),
        "plus4" => nightcarrier_c64::chargen::search_paths_for(nightcarrier_c64::Model::Plus4),
        "pet" | "pet80" => {
            nightcarrier_c64::chargen::search_paths_for(nightcarrier_c64::Model::Pet)
        }
        "c128" => nightcarrier_c64::chargen::search_paths_for(nightcarrier_c64::Model::C128),
        _ => nightcarrier_c64::chargen::search_paths(),
    }
}

/// Whether `cell`'s underline has to be drawn: some machines' fonts have
/// underlined characters of their own.
pub fn needs_underline(machine: &dyn Machine, cell: &nightcarrier_core::Cell) -> bool {
    use nightcarrier_core::Attrs;
    if !cell.attrs.contains(Attrs::UNDERLINE) {
        return false;
    }
    let mut plain = *cell;
    plain.attrs.set(Attrs::UNDERLINE, false);
    machine.glyph(cell).is_none() || machine.glyph(cell) == machine.glyph(&plain)
}

/// Whether nothing shows in `cell`: what ends a word.
pub fn is_blank(machine: &dyn Machine, cell: &nightcarrier_core::Cell) -> bool {
    cell.is_empty() || matches!(machine.fallback_char(cell), ' ' | '\u{A0}')
}

/// Show `bytes` on `screen` in pieces, as they'd come from a board. A
/// machine drops old history only after each piece, so a big file of
/// clear-screen codes given whole could fill the memory (CONN-16).
pub fn feed(machine: &mut dyn Machine, bytes: &[u8], screen: &mut nightcarrier_core::Screen) {
    for piece in bytes.chunks(crate::line::PIECE) {
        machine.feed(piece, screen);
    }
}

#[cfg(test)]
mod tests {
    /// Double-click takes one word, on every machine (EDIT-01).
    #[test]
    fn a_word_ends_at_a_space_on_every_machine() {
        use nightcarrier_core::{ExportFormat, Selection};
        for (id, _) in super::AVAILABLE {
            let mut m = super::new_machine(id);
            let mut s = m.new_screen(false);
            m.feed(b"ABC DEF GHI", &mut s);
            // (Minitel keeps the top row for itself.)
            let row = s.cursor().0;
            let word = |col| Selection::word_at(&s, row, col, |c| super::is_blank(m.as_ref(), c));
            let rows = word(5).expect(id).extract(&s);
            let text = String::from_utf8(m.export(&rows, ExportFormat::Text)).unwrap();
            assert_eq!(text.trim_end().to_uppercase(), "DEF", "{id}");
            assert!(word(3).is_none(), "{id}");
        }
    }

    use super::*;

    /// BOOK-17: the starter boards are on real machines, in each one's
    /// usual colours, and cover the machines most boards are for.
    #[test]
    fn cterm_fonts_in_byte_order() {
        let mut config = nightcarrier_book::Config::default();
        for id in ["c64", "c128", "atari", "amiga", "atarist"] {
            config.set_builtin_font(id);
        }
        let source = font_source(&config);
        for n in [32, 33, 34, 35, 36, 40, 42, 43, 44] {
            let f = source(n).unwrap_or_else(|| panic!("font {n}"));
            assert_eq!(f.glyph_count(), 256, "font {n}");
        }
        for n in [0, 1, 26, 37, 38, 39, 41, 45, 46, 255] {
            assert!(source(n).is_none(), "font {n}");
        }
        // Commodore: screen code 1 is "A", the same glyph as in the C64
        // font; 33 is the lower-case half.
        let c64 = load_font("c64", FontChoice::Builtin).font.unwrap();
        let rows = |f: &BitmapFont, g: u16| (0..f.height).map(|y| f.row(g, y)).collect::<Vec<_>>();
        assert_eq!(rows(&source(32).unwrap(), 1), rows(&c64, 1));
        assert_eq!(rows(&source(33).unwrap(), 1), rows(&c64, 257));
        assert_ne!(rows(&c64, 1), rows(&c64, 257));
        // Atari: ATASCII "A" (0x41) is internal code 0x21; 0xC1 is it inverted.
        let atari = load_font("atari", FontChoice::Builtin).font.unwrap();
        let a = source(36).unwrap();
        assert_eq!(rows(&a, 0x41), rows(&atari, 0x21));
        let inverted: Vec<u8> = rows(&atari, 0x21).iter().map(|r| !r).collect();
        assert_eq!(rows(&a, 0xC1), inverted);
        // Prestel: 0x41 is "A"; 0xFF is the full mosaic block.
        let p = source(43).unwrap();
        let vd = nightcarrier_viewdata::font::build();
        assert_eq!(p.wide_row(0x41, 5), vd.wide_row(0x21, 5));
        assert_eq!(p.wide_row(0xFF, 5), vd.wide_row((96 * 3 + 63) as u16, 5));
        assert_ne!(p.wide_row(0xFF, 5), 0);
    }

    #[test]
    fn starter_boards_use_each_machines_colours() {
        let book = nightcarrier_book::default_book();
        for e in &book {
            assert!(
                AVAILABLE.iter().any(|&(id, _)| id == e.machine),
                "{}: no machine {}",
                e.name,
                e.machine
            );
            assert_eq!(
                (e.foreground, e.background),
                default_colours(&e.machine),
                "{}",
                e.name
            );
            assert!(e.validate().is_ok(), "{}", e.name);
        }
        for m in [
            "c64",
            "ansi",
            "atari",
            "amiga",
            "apple2-80",
            "atarist",
            "viewdata",
            "minitel",
            "coco",
        ] {
            assert!(
                book.iter().any(|e| e.machine == m),
                "no starter board for {m}"
            );
        }
    }

    #[test]
    fn each_machine_rings_its_own_bell() {
        for &(id, _) in AVAILABLE {
            let mut m = new_machine(id);
            let mut s = m.new_screen(false);
            let bell: &[u8] = match id {
                "atari" => &[0xFD],
                "viewdata" => &[], // no bell; $07 is alphanumeric white
                _ => &[0x07],
            };
            m.feed(b"hello", &mut s);
            assert!(!m.take_bell(), "{id}: text rang the bell");
            m.feed(&[0x07, 0xFD], &mut s);
            let rang = m.take_bell();
            assert_eq!(rang, !bell.is_empty(), "{id}");
            if !bell.is_empty() {
                m.feed(bell, &mut s);
                assert!(m.take_bell(), "{id}");
                assert!(!m.take_bell(), "{id}: the bell is taken once");
            }
        }
    }

    #[test]
    fn unknown_ids_fall_back_to_the_c64() {
        assert_eq!(resolve("atari"), "atari");
        assert_eq!(resolve("ti99"), "c64");
        assert_eq!(new_machine("ti99").id(), "c64");
        assert_eq!(new_machine("vic20").id(), "vic20");
        assert_eq!(new_machine("plus4").id(), "plus4");
        assert_eq!(new_machine("pet").id(), "pet");
        assert_eq!(new_machine("pet80").geometry().cols, 80);
        assert_eq!(font_owner("pet80"), "pet");
        assert_eq!(new_machine("c128").geometry().cols, 80);
        assert_eq!(new_machine("amiga").id(), "amiga");
        assert_eq!(new_machine("atari").id(), "atari");
        assert_eq!(new_machine("apple2").geometry().cols, 40);
        assert_eq!(new_machine("apple2-80").geometry().cols, 80);
        assert_eq!(font_owner("apple2-80"), "apple2");
        assert_eq!(new_machine("viewdata").id(), "viewdata");
    }

    #[test]
    fn fonts_that_are_always_built_in() {
        for (id, glyphs, size) in [
            ("viewdata", nightcarrier_viewdata::font::GLYPHS, (12, 20)),
            ("minitel", nightcarrier_minitel::font::GLYPHS, (12, 20)),
            ("coco", 256, (8, 12)),
        ] {
            let info = load_font(id, FontChoice::File(Path::new("/nonexistent")));
            let font = info.font.unwrap();
            assert_eq!((font.width, font.height), size, "{id}");
            assert_eq!(font.glyph_count(), glyphs, "{id}");
            assert!(info.problem.is_none());
            assert!(check_font(id, Path::new("/x")).is_err());
        }
    }

    #[test]
    fn every_machine_has_a_built_in_font() {
        for id in [
            "c64",
            "vic20",
            "plus4",
            "pet",
            "pet80",
            "c128",
            "atari",
            "apple2",
            "apple2-80",
            "ansi",
            "amiga",
        ] {
            let info = load_font(id, FontChoice::Builtin);
            assert!(info.font.is_some() && info.path.is_none(), "{id}");
            assert_eq!(info.short_note(), "font: built-in");
            // A bad file still leaves a usable font, and says why.
            let bad = load_font(id, FontChoice::File(Path::new("/nonexistent")));
            assert!(bad.font.is_some() && bad.problem.is_some(), "{id}");
            assert!(load_font(id, FontChoice::Auto).font.is_some(), "{id}");
        }
        assert!(builtin_font("viewdata").is_none(), "its own, always");
    }

    #[test]
    fn notes() {
        let info = FontInfo {
            path: Some("/usr/share/vice/C64/chargen-901225-01.bin".into()),
            problem: Some("bad".into()),
            kind: "C64 character ROM",
            ..FontInfo::default()
        };
        assert_eq!(
            info.short_note(),
            "font: chargen-901225-01.bin — chosen file failed, see Settings"
        );
        let none = FontInfo {
            kind: "Atari character set",
            ..FontInfo::default()
        };
        assert_eq!(none.short_note(), "no Atari character set — text fallback");
    }
}
