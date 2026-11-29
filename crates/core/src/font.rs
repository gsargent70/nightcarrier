//! Monochrome bitmap fonts (character ROM style).

/// A fixed-size monochrome bitmap font, at most 16 pixels wide.
///
/// Fonts up to 8 pixels wide use one byte per pixel row: glyph `i` occupies
/// `height` consecutive bytes starting at `i * height`, most significant bit
/// leftmost (the layout of Commodore/Atari character ROMs). Wider fonts use
/// two bytes per row, big-endian, so each row is a `u16` with bit 15
/// leftmost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitmapFont {
    pub width: u8,
    pub height: u8,
    pub data: Vec<u8>,
}

impl BitmapFont {
    pub fn new(width: u8, height: u8, data: Vec<u8>) -> Self {
        assert!(
            (1..=16).contains(&width) && height > 0,
            "unsupported glyph size"
        );
        BitmapFont {
            width,
            height,
            data,
        }
    }

    /// Bytes per pixel row: 1 up to 8 pixels wide, else 2.
    pub fn stride(&self) -> usize {
        if self.width > 8 { 2 } else { 1 }
    }

    pub fn glyph_count(&self) -> usize {
        self.data.len() / (self.height as usize * self.stride())
    }

    /// Pixel row `y` of glyph `glyph` (0 if out of range). For fonts wider
    /// than 8 pixels this is the row's left byte; use [`BitmapFont::wide_row`].
    pub fn row(&self, glyph: u16, y: u8) -> u8 {
        let i = (glyph as usize * self.height as usize + y as usize) * self.stride();
        self.data.get(i).copied().unwrap_or(0)
    }

    /// Pixel row `y` of glyph `glyph` as 16 bits, bit 15 leftmost.
    pub fn wide_row(&self, glyph: u16, y: u8) -> u16 {
        let i = (glyph as usize * self.height as usize + y as usize) * self.stride();
        let hi = self.data.get(i).copied().unwrap_or(0);
        let lo = if self.stride() == 2 {
            self.data.get(i + 1).copied().unwrap_or(0)
        } else {
            0
        };
        u16::from_be_bytes([hi, lo])
    }

    pub fn pixel(&self, glyph: u16, x: u8, y: u8) -> bool {
        self.wide_row(glyph, y) & (0x8000 >> x) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_and_wide_rows() {
        let narrow = BitmapFont::new(8, 2, vec![0x80, 0x01, 0xFF, 0x00]);
        assert_eq!(narrow.glyph_count(), 2);
        assert!(narrow.pixel(0, 0, 0) && narrow.pixel(0, 7, 1) && !narrow.pixel(0, 1, 0));
        assert_eq!(narrow.row(1, 0), 0xFF);
        let wide = BitmapFont::new(12, 1, vec![0x80, 0x10, 0x00, 0x00]);
        assert_eq!(wide.glyph_count(), 2);
        assert!(wide.pixel(0, 0, 0) && wide.pixel(0, 11, 0) && !wide.pixel(0, 10, 0));
        assert_eq!(wide.wide_row(0, 0), 0x8010);
    }
}
