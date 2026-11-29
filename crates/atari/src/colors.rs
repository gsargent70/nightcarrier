//! The Atari 256-colour palette (16 hues × 16 luminances).
//!
//! Computed here from the NTSC signal model, not copied from any emulator's
//! palette file: hue 0 is grey; hues 1–15 step round the colour wheel from
//! the colour-burst phase; luminance uses bits 1–3 (8 levels; bit 0 is
//! ignored, as in graphics mode 0). The phase and step were fitted so the
//! hue families land where Atari documentation places them (1 gold,
//! 4 red/pink, 9 blue, 12 green).

use std::sync::LazyLock;

use nightcarrier_core::Rgb;

const PHASE_DEG: f64 = 320.0;
const STEP_DEG: f64 = 26.0;
const SATURATION: f64 = 0.30;

pub static PALETTE: LazyLock<[Rgb; 256]> = LazyLock::new(|| {
    let mut p = [[0u8; 3]; 256];
    for (i, c) in p.iter_mut().enumerate() {
        *c = rgb(i as u8);
    }
    p
});

fn rgb(byte: u8) -> Rgb {
    let hue = byte >> 4;
    let lum = f64::from((byte & 0x0E) >> 1) / 7.0;
    let (y, i, q) = if hue == 0 {
        (lum, 0.0, 0.0)
    } else {
        let a = (PHASE_DEG + f64::from(hue - 1) * STEP_DEG).to_radians();
        (
            lum * 0.92 + 0.04,
            SATURATION * a.cos(),
            SATURATION * a.sin(),
        )
    };
    let r = y + 0.956 * i + 0.621 * q;
    let g = y - 0.272 * i - 0.647 * q;
    let b = y - 1.106 * i + 1.703 * q;
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [c(r), c(g), c(b)]
}

/// Graphics-mode-0 text colour: the background's hue with the foreground's
/// luminance.
pub const fn text_colour(background: u8, foreground: u8) -> u8 {
    (background & 0xF0) | (foreground & 0x0F)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greys_run_black_to_white() {
        assert_eq!(PALETTE[0x00], [0, 0, 0]);
        assert_eq!(PALETTE[0x0E], [255, 255, 255]);
        assert_eq!(PALETTE[0x0F], PALETTE[0x0E], "bit 0 is ignored");
    }

    #[test]
    fn default_screen_is_blue() {
        let [r, g, b] = PALETTE[0x94];
        assert!(b > 150 && b > r + 100 && b > g + 50, "{:?}", PALETTE[0x94]);
        assert_eq!(text_colour(0x94, 0xCA), 0x9A);
    }

    #[test]
    fn hue_families() {
        let [r, g, b] = PALETTE[0xC6];
        assert!(g > r && g > b, "C6 should be green: {:?}", PALETTE[0xC6]);
        let [r, g, b] = PALETTE[0x46];
        assert!(
            r > g && r > 150 && b > g,
            "46 should be pink/red: {:?}",
            PALETTE[0x46]
        );
    }
}
