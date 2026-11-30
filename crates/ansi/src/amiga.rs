//! The Amiga flavour of ANSI: Latin-1 text, the 8-pen palette, and the
//! Topaz font read from the user's own Kickstart ROM (or an Amiga bitmap
//! font file, or a Latin-1 console font). No Amiga font is bundled; without
//! one, the built-in Latin-1 font ([`builtin`], from Unscii, public domain)
//! is used.
//!
//! See docs/amiga-ansi-spec.md.

use std::path::{Path, PathBuf};

use nightcarrier_core::{Attrs, BitmapFont, Cell, Rgb};

use crate::font::{from_bytes_in, read_maybe_gz};

/// The 8 pens, in ANSI (SGR 30–37) order, as full-intensity 12-bit Amiga
/// colours: black, red, green, yellow, blue, magenta, cyan, white.
pub const PALETTE: [Rgb; 8] = [
    [0x00, 0x00, 0x00],
    [0xFF, 0x00, 0x00],
    [0x00, 0xFF, 0x00],
    [0xFF, 0xFF, 0x00],
    [0x00, 0x00, 0xFF],
    [0xFF, 0x00, 0xFF],
    [0x00, 0xFF, 0xFF],
    [0xFF, 0xFF, 0xFF],
];

/// Characters for each Latin-1 byte; control codes (which never print)
/// map to `'\u{FFFF}'` so they match no font glyph.
pub fn latin1_table() -> [char; 256] {
    let mut t = ['\u{FFFF}'; 256];
    for (b, slot) in t.iter_mut().enumerate() {
        if is_printable(b as u8) {
            *slot = char::from(b as u8);
        }
    }
    t
}

/// Latin-1 graphic characters: `$20`–`$7E` and `$A0`–`$FF`.
pub fn is_printable(b: u8) -> bool {
    matches!(b, 0x20..=0x7E | 0xA0..=0xFF)
}

pub fn cell_char(cell: &Cell) -> char {
    let b = cell.code as u8;
    if cell.is_empty() || !is_printable(b) {
        ' '
    } else {
        char::from(b)
    }
}

/// Host text → Latin-1 for "Paste to BBS". Returns the bytes and how many
/// characters had no Latin-1 equivalent.
pub fn to_latin1(text: &str) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(text.len());
    let mut skipped = 0;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(0x0D);
            }
            '\n' => out.push(0x0D),
            '\t' => out.push(0x09),
            '“' | '”' => out.push(b'"'),
            '‘' | '’' => out.push(b'\''),
            '–' | '—' => out.push(b'-'),
            '…' => out.extend_from_slice(b"..."),
            _ => match latin1_byte(ch) {
                Some(b) => out.push(b),
                None => skipped += 1,
            },
        }
    }
    (out, skipped)
}

/// The Latin-1 byte for a printable character.
pub fn latin1_byte(ch: char) -> Option<u8> {
    u8::try_from(u32::from(ch))
        .ok()
        .filter(|&b| is_printable(b))
}

// ------------------------------------------------------------------ fonts

/// Glyph variants per style bit: bold, underline, italic.
const STYLES: u16 = 8;

/// Glyph for a cell: the Latin-1 byte, in the variant for its style.
pub fn glyph_index(cell: &Cell) -> Option<u16> {
    if cell.is_empty() {
        return None;
    }
    let mut style = 0;
    if cell.attrs.contains(Attrs::BOLD) {
        style |= 1;
    }
    if cell.attrs.contains(Attrs::UNDERLINE) {
        style |= 2;
    }
    if cell.attrs.contains(Attrs::ITALIC) {
        style |= 4;
    }
    Some(style * 256 + u16::from(cell.code as u8))
}

fn invalid(msg: impl Into<String>) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, msg.into())
}

/// Load an Amiga font: a Kickstart ROM (its built-in Topaz 8), an Amiga
/// bitmap font file (e.g. `FONTS:MicroKnight/8`), or a Latin-1 console font
/// (`.psf`/`.psf.gz`). Returns 2048 glyphs: 256 Latin-1 characters in each
/// combination of bold, underline and italic.
pub fn load(path: &Path) -> std::io::Result<BitmapFont> {
    let data = read_maybe_gz(path)?;
    let named = |e: String| invalid(format!("{}: {e}", path.display()));
    if let Some(rom) = kickstart(&data, path).map_err(named)? {
        return topaz_from_rom(&rom).map_err(named);
    }
    if data.starts_with(&[0, 0, 0x03, 0xF3]) {
        return diskfont(&data).map_err(named);
    }
    if data.starts_with(&[0x36, 0x04]) || data.starts_with(&[0x72, 0xB5, 0x4A, 0x86]) {
        let font = from_bytes_in(&data, &latin1_table()).map_err(named)?;
        let h = font.height;
        let baseline = h.saturating_sub(4).max(1);
        return Ok(styled(&font, baseline, h.saturating_sub(2)));
    }
    if data.starts_with(&[0x0F, 0x00]) {
        return Err(named(
            "this is a font's contents file; choose the size file in its folder \
             (e.g. MicroKnight/8)"
                .into(),
        ));
    }
    Err(named(
        "not a Kickstart ROM, Amiga bitmap font or console font".into(),
    ))
}

/// A Kickstart ROM image, decrypted if it's an Amiga Forever one (with
/// `rom.key` next to it). `None` if the data isn't a ROM.
fn kickstart(data: &[u8], path: &Path) -> Result<Option<Vec<u8>>, String> {
    const CLOANTO: &[u8] = b"AMIROMTYPE1";
    if let Some(body) = data.strip_prefix(CLOANTO) {
        let key_path = path.with_file_name("rom.key");
        let key = std::fs::read(&key_path).map_err(|_| {
            "encrypted Amiga Forever ROM; rom.key must be in the same folder".to_string()
        })?;
        if key.is_empty() {
            return Err("rom.key is empty".into());
        }
        let rom: Vec<u8> = body
            .iter()
            .zip(key.iter().cycle())
            .map(|(b, k)| b ^ k)
            .collect();
        return Ok(is_rom(&rom).then_some(rom));
    }
    Ok(is_rom(data).then(|| data.to_vec()))
}

fn is_rom(d: &[u8]) -> bool {
    matches!(d.len(), 262_144 | 524_288) && matches!(d.get(..2), Some([0x11, 0x11 | 0x14]))
}

fn be16(d: &[u8], i: usize) -> Option<u16> {
    d.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn be32(d: &[u8], i: usize) -> Option<u32> {
    d.get(i..i + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The fields of an Amiga `TextFont` NightCarrier needs.
#[derive(Debug)]
struct TextFont {
    y: u16,
    x: u16,
    baseline: u16,
    proportional: bool,
    lo: u8,
    hi: u8,
    chardata: usize,
    modulo: usize,
    charloc: usize,
}

/// Read the `TextFont` at `tf` in `mem`, whose pointers are `base` + offset.
fn text_font(mem: &[u8], tf: usize, base: u32) -> Option<TextFont> {
    let off = |p: u32| {
        p.checked_sub(base)
            .map(|o| o as usize)
            .filter(|&o| o < mem.len())
    };
    let f = TextFont {
        y: be16(mem, tf + 20)?,
        proportional: mem.get(tf + 23)? & 0x20 != 0,
        x: be16(mem, tf + 24)?,
        baseline: be16(mem, tf + 26)?,
        lo: *mem.get(tf + 32)?,
        hi: *mem.get(tf + 33)?,
        chardata: off(be32(mem, tf + 34)?)?,
        modulo: be16(mem, tf + 38)? as usize,
        charloc: off(be32(mem, tf + 40)?)?,
    };
    let sane = (4..=16).contains(&f.y)
        && (4..=8).contains(&f.x)
        && f.lo <= f.hi
        && f.baseline < f.y
        && f.modulo > 0;
    sane.then_some(f)
}

/// Cut the glyphs out of a `TextFont` into 256 Latin-1 slots, each row
/// doubled (Amiga hi-res pixels are twice as tall as wide).
fn glyphs(mem: &[u8], f: &TextFont) -> Result<BitmapFont, String> {
    if f.proportional {
        return Err("proportional fonts aren't supported; choose a fixed-width one".into());
    }
    let h = f.y as usize;
    let mut data = vec![0u8; 256 * h * 2];
    for c in f.lo..=f.hi {
        let i = (c - f.lo) as usize;
        let loc = be32(mem, f.charloc + i * 4).ok_or("truncated character table")?;
        let (start, width) = ((loc >> 16) as usize, (loc & 0xFFFF) as usize);
        for y in 0..h {
            let mut row = 0u8;
            for x in 0..width.min(8) {
                let bit = start + x;
                let byte = mem
                    .get(f.chardata + y * f.modulo + bit / 8)
                    .ok_or("truncated glyph data")?;
                if byte & (0x80 >> (bit % 8)) != 0 {
                    row |= 0x80 >> x;
                }
            }
            let at = c as usize * h * 2 + y * 2;
            data[at] = row;
            data[at + 1] = row;
        }
    }
    let font = BitmapFont::new(8, (h * 2) as u8, data);
    let baseline = (f.baseline * 2 + 1) as u8;
    Ok(styled(&font, baseline, baseline + 1))
}

/// Topaz 8 from a Kickstart ROM: the `TextFont` named `topaz.font` with an
/// 8-pixel height.
pub fn topaz_from_rom(rom: &[u8]) -> Result<BitmapFont, String> {
    let base = 0x0100_0000 - rom.len() as u32;
    let name = b"topaz.font\0";
    let mut found = None;
    let mut at = 0;
    while let Some(i) = find_bytes(&rom[at..], name).map(|i| i + at) {
        let ptr = (base + i as u32).to_be_bytes();
        let mut j = 0;
        while let Some(k) = find_bytes(&rom[j..], &ptr).map(|k| k + j) {
            if k >= 10
                && let Some(f) = text_font(rom, k - 10, base)
                && f.y == 8
            {
                found = Some(f);
                break;
            }
            j = k + 1;
        }
        if found.is_some() {
            break;
        }
        at = i + 1;
    }
    let f = found.ok_or("no Topaz 8 font found in this ROM")?;
    glyphs(rom, &f)
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// An Amiga bitmap font file: a `HUNK_HEADER` executable whose first hunk
/// is `moveq #-1,d0; rts` then a `DiskFontHeader` holding the `TextFont`.
pub fn diskfont(d: &[u8]) -> Result<BitmapFont, String> {
    let bad = || "not an Amiga bitmap font file".to_string();
    let mut i = 4;
    // Resident library names (none in practice), ended by 0.
    while be32(d, i).ok_or_else(bad)? != 0 {
        let n = be32(d, i).ok_or_else(bad)? as usize;
        i += 4 + n * 4;
    }
    i += 4;
    let (first, last) = (
        be32(d, i + 4).ok_or_else(bad)?,
        be32(d, i + 8).ok_or_else(bad)?,
    );
    i += 12 + (last.saturating_sub(first) as usize + 1) * 4;
    let kind = be32(d, i).ok_or_else(bad)? & 0x3FFF_FFFF;
    if kind != 0x3E9 && kind != 0x3EA {
        return Err(bad());
    }
    let len = be32(d, i + 4).ok_or_else(bad)? as usize * 4;
    let hunk = d.get(i + 8..i + 8 + len).ok_or_else(bad)?;
    // DiskFontHeader: 4 (code) + Node 14 + FileID 2 + Revision 2 +
    // Segment 4 + Name 32.
    if be16(hunk, 18) != Some(0x0F80) {
        return Err(bad());
    }
    let f = text_font(hunk, 58, 0).ok_or("unsupported font size or layout")?;
    glyphs(hunk, &f)
}

/// The built-in Latin-1 font (Unscii, public domain): 8 × 8 with each row
/// doubled, like Topaz on the Amiga's tall pixels, plus the styles.
pub fn builtin() -> BitmapFont {
    let data = crate::unscii::LATIN1
        .iter()
        .flat_map(|g| g.iter().flat_map(|&r| [r, r]))
        .collect();
    // Baseline on row 6 of 8, as for Topaz: doubled, 13; underline below.
    styled(&BitmapFont::new(8, 16, data), 13, 14)
}

/// A 256-glyph font (e.g. a PC font for the IBM PC character set) with
/// the Amiga's bold, underline and italic variants added.
pub fn with_styles(font: &BitmapFont) -> BitmapFont {
    let h = font.height;
    styled(font, h.saturating_sub(4).max(1), h.saturating_sub(2))
}

/// Add the bold, underline and italic variants (the Amiga's algorithmic
/// styles): 8 blocks of 256 glyphs.
fn styled(font: &BitmapFont, baseline: u8, underline_row: u8) -> BitmapFont {
    let h = font.height;
    let mut data = Vec::with_capacity(256 * h as usize * STYLES as usize);
    let slant = (h / 4).max(1);
    for style in 0..STYLES {
        for g in 0..256u16 {
            for y in 0..h {
                let mut row = font.row(g, y);
                if style & 1 != 0 {
                    row |= row >> 1; // bold: smear one pixel right
                }
                if style & 4 != 0 && y < baseline {
                    row >>= (baseline - y) / slant; // italic: lean right
                }
                if style & 2 != 0 && y == underline_row.min(h - 1) {
                    row = 0xFF;
                }
                data.push(row);
            }
        }
    }
    BitmapFont::new(8, h, data)
}

/// Folders searched for a Kickstart ROM or font, then Latin-1 console
/// fonts. `$NIGHTCARRIER_AMIGA_FONT` first.
pub fn search_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("NIGHTCARRIER_AMIGA_FONT") {
        v.push(PathBuf::from(p));
    }
    if let Some(data) = nightcarrier_core::paths::data_dir() {
        v.push(data.join("amiga"));
    }
    if let Some(home) = nightcarrier_core::paths::home() {
        for dir in [
            "Documents/WinUAE/Kickstarts",
            "Documents/FS-UAE/Kickstarts",
            "FS-UAE/Kickstarts",
            ".config/fs-uae/Kickstarts",
            ".config/amiberry/kickstarts",
            ".local/share/amiberry/kickstarts",
            "Amiga/Kickstarts",
        ] {
            v.push(home.join(dir));
        }
    }
    if cfg!(windows) {
        return v;
    }
    for dir in ["/usr/share/kbd/consolefonts", "/usr/share/consolefonts"] {
        for name in ["lat1-16.psfu.gz", "lat1-16.psf.gz", "iso01.16.gz"] {
            v.push(PathBuf::from(dir).join(name));
        }
    }
    v
}

/// The first usable font: files directly, or any ROM in a listed folder.
pub fn find() -> Option<(PathBuf, BitmapFont)> {
    for p in search_paths() {
        if p.is_dir() {
            let Ok(entries) = std::fs::read_dir(&p) else {
                continue;
            };
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|f| {
                    f.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("rom") || x == "bin")
                })
                .collect();
            files.sort();
            // Prefer Kickstart 3.x/2.x (Topaz 8 as most Amiga ANSI was drawn).
            files.sort_by_key(|f| {
                let n = f.to_string_lossy();
                !(n.contains("v3") || n.contains("3.1") || n.contains("v2"))
            });
            if let Some(found) = files
                .into_iter()
                .find_map(|f| load(&f).ok().map(|font| (f, font)))
            {
                return Some(found);
            }
        } else if let Ok(font) = load(&p) {
            return Some((p, font));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny fake "ROM" area: a TextFont for chars 'A'..'B', 8 rows,
    /// two 8-pixel glyphs side by side.
    fn fake_font_mem(base: u32) -> (Vec<u8>, usize) {
        let mut mem = vec![0u8; 256];
        let tf = 16;
        let chardata = 128;
        let charloc = 200;
        mem[tf + 20..tf + 22].copy_from_slice(&8u16.to_be_bytes());
        mem[tf + 24..tf + 26].copy_from_slice(&8u16.to_be_bytes());
        mem[tf + 26..tf + 28].copy_from_slice(&6u16.to_be_bytes());
        mem[tf + 32] = b'A';
        mem[tf + 33] = b'B';
        mem[tf + 34..tf + 38].copy_from_slice(&(base + chardata as u32).to_be_bytes());
        mem[tf + 38..tf + 40].copy_from_slice(&2u16.to_be_bytes());
        mem[tf + 40..tf + 44].copy_from_slice(&(base + charloc as u32).to_be_bytes());
        for y in 0..8 {
            mem[chardata + y * 2] = 0x81; // 'A': left and right edge
            mem[chardata + y * 2 + 1] = 0x18; // 'B': middle
        }
        mem[charloc..charloc + 4].copy_from_slice(&0x0000_0008u32.to_be_bytes());
        mem[charloc + 4..charloc + 8].copy_from_slice(&0x0008_0008u32.to_be_bytes());
        (mem, tf)
    }

    #[test]
    fn builtin_font_has_latin1_and_styles() {
        let f = builtin();
        assert_eq!((f.width, f.height, f.glyph_count()), (8, 16, 2048));
        let blank = |g: u16| (0..16).all(|y| f.row(g, y) == 0);
        assert!((0x21..0x7F).chain(0xA1..0x100).all(|g| !blank(g)));
        assert!((0..0x21).chain(0x7F..0xA1).all(blank));
        assert_eq!(
            f.row(u16::from(b'A'), 0),
            f.row(u16::from(b'A'), 1),
            "rows doubled"
        );
        assert_eq!(
            f.row(2 * 256 + u16::from(b'A'), 14),
            0xFF,
            "underlined copy"
        );
    }

    #[test]
    fn text_font_glyphs_are_doubled_and_styled() {
        let (mem, tf) = fake_font_mem(0xF8_0000);
        let f = text_font(&mem, tf, 0xF8_0000).unwrap();
        let font = glyphs(&mem, &f).unwrap();
        assert_eq!((font.width, font.height, font.glyph_count()), (8, 16, 2048));
        assert_eq!((font.row(0x41, 0), font.row(0x41, 1)), (0x81, 0x81));
        assert_eq!(font.row(0x42, 5), 0x18);
        assert_eq!(font.row(0x43, 5), 0, "outside lo..hi is blank");
        // Bold smears right; underline fills the row under the baseline.
        assert_eq!(font.row(256 + 0x42, 5), 0x1C);
        assert_eq!(font.row(512 + 0x42, 14), 0xFF);
        // Italic leans the top right.
        assert_eq!(font.row(1024 + 0x42, 0), 0x18 >> 3);
        assert_eq!(font.row(1024 + 0x42, 15), 0x18);
    }

    #[test]
    fn styles_pick_glyph_blocks() {
        let mut c = Cell {
            code: crate::interp::WRITTEN | 0x41,
            ..Cell::EMPTY
        };
        assert_eq!(glyph_index(&c), Some(0x41));
        c.attrs = Attrs::BOLD | Attrs::ITALIC;
        assert_eq!(glyph_index(&c), Some(5 * 256 + 0x41));
    }

    #[test]
    fn latin1_paste() {
        assert_eq!(
            to_latin1("Grüße\n“é”"),
            (b"Gr\xfc\xdfe\r\"\xe9\"".to_vec(), 0)
        );
        assert_eq!(to_latin1("€✓"), (vec![], 2));
    }

    /// Topaz from the user's ROM, if there is one (not in CI).
    #[test]
    fn kickstart_topaz_if_present() {
        let Some((path, font)) = find() else { return };
        if !path.to_string_lossy().contains("ick") {
            return;
        }
        assert_eq!((font.height, font.glyph_count()), (16, 2048));
        // 'T' has a full-width-ish top bar; space is empty.
        assert!(font.row(u16::from(b'T'), 0).count_ones() >= 4);
        assert!((0..16).all(|y| font.row(0x20, y) == 0));
    }
}
