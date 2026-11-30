//! PC font loading: Linux console fonts (PSF1/PSF2, optionally gzipped)
//! or raw 8×16 / 8×8 dumps, arranged in CP437 order.
//!
//! No font file is bundled. The default is the console font most Linux
//! systems ship (`kbd`'s `default8x16.psfu.gz`); without one, the built-in
//! font ([`builtin`]) is used. It comes from Unscii, which is in the public
//! domain.

use std::io::Read;
use std::path::{Path, PathBuf};

use nightcarrier_core::{BitmapFont, Cell};

use crate::cp437::TABLE;

fn invalid(msg: String) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, msg)
}

/// The built-in 8 × 16 CP437 font (Unscii, public domain).
pub fn builtin() -> BitmapFont {
    BitmapFont::new(8, 16, crate::unscii::CP437.as_flattened().to_vec())
}

pub fn load(path: &Path) -> std::io::Result<BitmapFont> {
    let data = read_maybe_gz(path)?;
    from_bytes(&data).map_err(|e| invalid(format!("{}: {e}", path.display())))
}

/// Parse a PSF1/PSF2 font or a raw 256-glyph dump into a 256-glyph font in
/// CP437 order.
pub fn from_bytes(data: &[u8]) -> Result<BitmapFont, String> {
    from_bytes_in(data, &TABLE)
}

/// Like [`from_bytes`], arranged for another 256-character set (`table[b]`
/// is the character byte `b` shows). Raw dumps are taken as they are.
pub fn from_bytes_in(data: &[u8], table: &[char; 256]) -> Result<BitmapFont, String> {
    let parsed = if data.starts_with(&[0x36, 0x04]) {
        psf1(data)?
    } else if data.starts_with(&[0x72, 0xB5, 0x4A, 0x86]) {
        psf2(data)?
    } else if data.len() == 4096 || data.len() == 2048 {
        let height = (data.len() / 256) as u8;
        return Ok(BitmapFont::new(8, height, data.to_vec()));
    } else {
        return Err("not a PC font (PSF, or a raw 8×16 / 8×8 dump)".into());
    };
    Ok(parsed.into_charset(table))
}

/// Read a file, un-gzipping it if needed.
pub fn read_maybe_gz(path: &Path) -> std::io::Result<Vec<u8>> {
    let data = std::fs::read(path)?;
    if data.starts_with(&[0x1F, 0x8B]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&data[..]).read_to_end(&mut out)?;
        return Ok(out);
    }
    Ok(data)
}

struct Parsed {
    height: u8,
    glyphs: Vec<Vec<u8>>,
    /// Unicode characters each glyph represents (empty: no table).
    unicode: Vec<Vec<char>>,
}

impl Parsed {
    fn into_charset(self, table: &[char; 256]) -> BitmapFont {
        let blank = vec![0; self.height as usize];
        let mut data = Vec::with_capacity(256 * self.height as usize);
        for (b, &ch) in table.iter().enumerate() {
            let index = if self.unicode.is_empty() {
                Some(b)
            } else {
                self.unicode.iter().position(|chars| chars.contains(&ch))
            };
            let glyph = index.and_then(|i| self.glyphs.get(i)).unwrap_or(&blank);
            data.extend_from_slice(glyph);
        }
        BitmapFont::new(8, self.height, data)
    }
}

/// Glyph heights NightCarrier accepts (other values mean a damaged file).
const HEIGHTS: std::ops::RangeInclusive<usize> = 1..=32;

fn psf1(d: &[u8]) -> Result<Parsed, String> {
    let [mode, height] = *d.get(2..4).ok_or("truncated PSF1 header")? else {
        unreachable!()
    };
    let height = height as usize;
    if !HEIGHTS.contains(&height) {
        return Err(format!("PSF1 glyphs {height} pixels tall"));
    }
    let count = if mode & 1 != 0 { 512 } else { 256 };
    let end = 4 + count * height;
    let glyphs = d
        .get(4..end)
        .ok_or("truncated PSF1 font")?
        .chunks(height)
        .map(<[u8]>::to_vec)
        .collect();
    let mut unicode = Vec::new();
    if mode & 0x06 != 0 {
        let mut words = d[end..]
            .chunks_exact(2)
            .map(|w| u16::from_le_bytes([w[0], w[1]]));
        for _ in 0..count {
            let mut chars = Vec::new();
            let mut in_seq = false;
            for w in words.by_ref() {
                match w {
                    0xFFFF => break,
                    0xFFFE => in_seq = true,
                    _ if !in_seq => chars.extend(char::from_u32(u32::from(w))),
                    _ => {}
                }
            }
            unicode.push(chars);
        }
    }
    Ok(Parsed {
        height: height as u8,
        glyphs,
        unicode,
    })
}

fn psf2(d: &[u8]) -> Result<Parsed, String> {
    let word = |i: usize| -> Result<usize, String> {
        d.get(i..i + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| "truncated PSF2 header".to_string())
    };
    let (header, flags, count, size, height, width) = (
        word(8)?,
        word(12)?,
        word(16)?,
        word(20)?,
        word(24)?,
        word(28)?,
    );
    if !HEIGHTS.contains(&height) {
        return Err(format!("PSF2 glyphs {height} pixels tall"));
    }
    if width > 8 || size != height {
        return Err(format!(
            "{width}×{height} glyphs; NightCarrier needs 8 pixels wide"
        ));
    }
    let end = header + count * size;
    let glyphs = d
        .get(header..end)
        .ok_or("truncated PSF2 font")?
        .chunks(size)
        .map(<[u8]>::to_vec)
        .collect();
    let mut unicode = Vec::new();
    if flags & 1 != 0 {
        let mut rest = &d[end..];
        for _ in 0..count {
            let stop = rest.iter().position(|&b| b == 0xFF).unwrap_or(rest.len());
            let entry = &rest[..stop];
            // Single characters come before the first 0xFE (sequences).
            let singles = entry.split(|&b| b == 0xFE).next().unwrap_or(&[]);
            unicode.push(String::from_utf8_lossy(singles).chars().collect());
            rest = rest.get(stop + 1..).unwrap_or(&[]);
        }
    }
    Ok(Parsed {
        height: height as u8,
        glyphs,
        unicode,
    })
}

/// Well-known locations, in search order. `$NIGHTCARRIER_ANSI_FONT` first.
pub fn search_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("NIGHTCARRIER_ANSI_FONT") {
        v.push(PathBuf::from(p));
    }
    if let Some(data) = nightcarrier_core::paths::data_dir() {
        let dir = data.join("ansi");
        v.push(dir.join("font.psf"));
        v.push(dir.join("font.psf.gz"));
    }
    if cfg!(windows) {
        return v;
    }
    for dir in ["/usr/share/kbd/consolefonts", "/usr/share/consolefonts"] {
        for name in [
            "default8x16.psfu.gz",
            "default8x16.psf.gz",
            "default8x16.psfu",
        ] {
            v.push(PathBuf::from(dir).join(name));
        }
    }
    v
}

pub fn find() -> Option<(PathBuf, BitmapFont)> {
    search_paths()
        .into_iter()
        .find_map(|p| load(&p).ok().map(|f| (p, f)))
}

/// Glyph for a cell: the CP437 byte itself.
pub fn glyph_index(cell: &Cell) -> Option<u16> {
    (!cell.is_empty()).then_some(u16::from(cell.code as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_psf_headers_are_refused() {
        // Found by fuzzing: these used to panic.
        assert!(from_bytes(&[0x36, 0x04]).is_err(), "truncated PSF1");
        assert!(from_bytes(&[0x36, 0x04, 0, 0]).is_err(), "zero-height PSF1");
        let mut psf2 = vec![0x72, 0xB5, 0x4A, 0x86, 0, 0, 0, 0, 32, 0, 0, 0, 1, 0, 0, 0];
        psf2.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0]);
        assert!(
            from_bytes(&psf2).is_err(),
            "zero-height PSF2 with 4 billion glyphs"
        );
    }

    #[test]
    fn builtin_font_has_every_character() {
        let f = builtin();
        assert_eq!((f.width, f.height, f.glyph_count()), (8, 16, 256));
        let blank = |g: u16| (0..16).all(|y| f.row(g, y) == 0);
        let blanks: Vec<u16> = (0..256).filter(|&g| blank(g)).collect();
        assert_eq!(blanks, [0x00, 0x20, 0xFF]);
        // Box drawing joins: ─ ┼ │ and ═ ╬ ║ reach the cell's edges.
        for g in [0xC4, 0xC5, 0xCD, 0xCE] {
            assert!((0..16).any(|y| f.row(g, y) & 0x81 == 0x81), "{g:02x}");
        }
        for g in [0xB3, 0xC5, 0xBA, 0xCE] {
            assert!(f.row(g, 0) != 0 && f.row(g, 15) != 0, "{g:02x}");
        }
        assert_eq!(f.row(0xDB, 0), 0xFF);
    }

    #[test]
    fn raw_dumps_by_size() {
        assert_eq!(from_bytes(&[0; 4096]).unwrap().height, 16);
        assert_eq!(from_bytes(&[0; 2048]).unwrap().height, 8);
        assert!(from_bytes(&[0; 100]).is_err());
    }

    #[test]
    fn psf2_with_unicode_table_is_reordered_to_cp437() {
        // Two 8×2 glyphs: glyph 0 is 'A', glyph 1 is '█' (CP437 $DB).
        let mut d = vec![0x72, 0xB5, 0x4A, 0x86];
        for w in [0u32, 32, 1, 2, 2, 2, 8] {
            d.extend_from_slice(&w.to_le_bytes());
        }
        d.extend_from_slice(&[0x11, 0x22, 0xFF, 0xFF]);
        d.extend_from_slice("A".as_bytes());
        d.push(0xFF);
        d.extend_from_slice("█".as_bytes());
        d.push(0xFF);
        let f = from_bytes(&d).unwrap();
        assert_eq!(f.glyph_count(), 256);
        assert_eq!((f.row(0x41, 0), f.row(0x41, 1)), (0x11, 0x22));
        assert_eq!((f.row(0xDB, 0), f.row(0xDB, 1)), (0xFF, 0xFF));
        assert_eq!(f.row(0x42, 0), 0, "missing glyphs are blank");
    }

    #[test]
    fn system_console_font_loads_if_present() {
        let p = Path::new("/usr/share/kbd/consolefonts/default8x16.psfu.gz");
        if p.exists() {
            let f = load(p).unwrap();
            assert_eq!((f.width, f.height, f.glyph_count()), (8, 16, 256));
            assert!((0..16).any(|y| f.row(0xDB, y) == 0xFF), "full block");
        }
    }
}
