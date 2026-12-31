//! Save the screen as a PNG in the machine's own colours and font (EDIT-10).
//!
//! The viewport is redrawn here pixel by pixel (the same way the renderer
//! draws it: each cell's background, then its glyph in the text colour,
//! underline as its bottom row if the font has no such glyph), scaled up by whole pixels, and
//! written as an uncompressed PNG, so no image library is needed.

use nightcarrier_core::{DEFAULT_BG, Machine, Screen};

/// An RGB image.
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// The viewport drawn at `scale` pixels per machine pixel. `None` when the
/// machine has no bitmap font (nothing to draw with).
pub fn render(screen: &Screen, machine: &dyn Machine, scale: usize) -> Option<Image> {
    let font = machine.font()?;
    let (gw, gh) = (usize::from(font.width), usize::from(font.height));
    let cols = screen.cols();
    let rows = screen.height();
    let scale = scale.max(1);
    let (width, height) = (cols * gw * scale, rows * gh * scale);
    let palette = machine.palette();
    let colour = |i: u8| palette.get(usize::from(i)).copied().unwrap_or([0, 0, 0]);
    let screen_bg = colour(screen.background());
    let mut rgb = Vec::with_capacity(width * height * 3);
    for _ in 0..width * height {
        rgb.extend_from_slice(&screen_bg);
    }
    let mut plot = |x: usize, y: usize, c: [u8; 3]| {
        for dy in 0..scale {
            for dx in 0..scale {
                let i = ((y * scale + dy) * width + x * scale + dx) * 3;
                rgb[i..i + 3].copy_from_slice(&c);
            }
        }
    };
    for (r, row_index) in screen.viewport().enumerate() {
        let Some(row) = screen.row(row_index) else {
            continue;
        };
        if row.separator {
            continue;
        }
        for (c, cell) in row.cells.iter().enumerate().take(cols) {
            if cell.is_empty() {
                continue;
            }
            let (x0, y0) = (c * gw, r * gh);
            if cell.bg != DEFAULT_BG {
                let bg = colour(cell.bg);
                for y in 0..gh {
                    for x in 0..gw {
                        plot(x0 + x, y0 + y, bg);
                    }
                }
            }
            let fg = colour(cell.fg);
            if let Some(g) = machine.glyph(cell) {
                for y in 0..gh {
                    for x in 0..gw {
                        if font.pixel(g, x as u8, y as u8) {
                            plot(x0 + x, y0 + y, fg);
                        }
                    }
                }
            }
            if crate::machines::needs_underline(machine, cell) {
                for x in 0..gw {
                    plot(x0 + x, y0 + gh - 1, fg);
                }
            }
        }
    }
    Some(Image { width, height, rgb })
}

fn crc32(chunks: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for bytes in chunks {
        for &b in *bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

/// The image as a PNG file (8-bit RGB, zlib "stored" blocks).
pub fn png(img: &Image) -> Vec<u8> {
    // Each scanline starts with filter type 0.
    let mut raw = Vec::with_capacity((img.width * 3 + 1) * img.height);
    for y in 0..img.height {
        raw.push(0);
        raw.extend_from_slice(&img.rgb[y * img.width * 3..(y + 1) * img.width * 3]);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    if blocks.is_empty() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(img.width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(img.height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_png_check_value() {
        assert_eq!(crc32(&[b"123456789"]), 0xCBF4_3926);
        assert_eq!(crc32(&[b"IEND", b""]), 0xAE42_6082);
    }

    #[test]
    fn draws_a_screen() {
        let mut m = crate::machines::new_machine("apple2");
        m.set_font(nightcarrier_apple2::font::builtin().into());
        let mut s = m.new_screen(true);
        m.feed(b"A", &mut s);
        let img = render(&s, m.as_ref(), 2).unwrap();
        let f = m.font().unwrap();
        let (cw, ch) = (usize::from(f.width) * 2, usize::from(f.height) * 2);
        assert_eq!((img.width, img.height), (40 * cw, 24 * ch));
        // Some of the first cell is green text, the rest black.
        let cell: Vec<&[u8]> = (0..ch)
            .flat_map(|y| (0..cw).map(move |x| (y, x)))
            .map(|(y, x)| &img.rgb[(y * img.width + x) * 3..][..3])
            .collect();
        assert!(cell.iter().any(|p| *p == nightcarrier_apple2::PALETTE[2]));
        assert!(cell.iter().any(|p| *p == [0, 0, 0]));
        let file = png(&img);
        assert!(file.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(file.ends_with(&[0xAE, 0x42, 0x60, 0x82]));
    }

    #[test]
    fn a_large_image_spans_several_blocks() {
        let img = Image {
            width: 300,
            height: 300,
            rgb: vec![7; 300 * 300 * 3],
        };
        let file = png(&img);
        // 270,300 bytes of scanlines in 5 stored blocks, plus headers.
        assert!(file.len() > 270_300 && file.len() < 270_500);
    }
}
