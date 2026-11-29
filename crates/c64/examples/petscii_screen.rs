//! Print the screen NightCarrier's PETSCII interpreter produces for a file,
//! as the machine would hold it: per row, screen codes (bit 7 = reverse)
//! and text colours (palette index, +$80 when flashing) in hex, then the cursor row and column. Used by
//! tools/commodore-test/kernal_oracle.py.
//!
//! ```sh
//! cargo run -p nightcarrier-c64 --example petscii_screen -- vic20 FILE
//! ```

use nightcarrier_c64::{C64, chargen::screen_code};
use nightcarrier_core::{Attrs, Machine};

fn main() {
    let mut args = std::env::args().skip(1);
    let model = args
        .next()
        .expect("usage: petscii_screen c64|vic20|plus4|pet|pet80|c128 FILE");
    let path = args
        .next()
        .expect("usage: petscii_screen c64|vic20|plus4|pet|pet80|c128 FILE");
    let data = std::fs::read(&path).expect("read file");
    let mut m = match model.as_str() {
        "vic20" => C64::vic20(),
        "plus4" => C64::plus4(),
        "pet" => C64::pet(),
        "pet80" => C64::pet80(),
        "c128" => C64::c128(),
        _ => C64::new(),
    };
    let mut screen = m.new_screen(true);
    m.feed(&data, &mut screen);
    let cols = m.geometry().cols;
    for row in screen.viewport_rows() {
        let mut codes = String::new();
        let mut colours = String::new();
        for c in 0..cols {
            let (code, fg) = match row.cells.get(c) {
                Some(cell) if !cell.is_empty() => {
                    let mut sc = screen_code(cell.code as u8);
                    if cell.attrs.contains(Attrs::REVERSE) {
                        sc |= 0x80;
                    }
                    let has = |a| cell.attrs.contains(a);
                    let colour = if model == "c128" {
                        // The VDC attribute byte: RGBI colour, flash (bit
                        // 4), underline (bit 5), lower-case set (bit 7).
                        cell.fg
                            | if has(Attrs::BLINK) { 0x10 } else { 0 }
                            | if has(Attrs::UNDERLINE) { 0x20 } else { 0 }
                            | if has(Attrs::ALT_CHARSET) { 0x80 } else { 0 }
                    } else {
                        cell.fg | if has(Attrs::BLINK) { 0x80 } else { 0 }
                    };
                    (sc, colour)
                }
                _ => (0x20, 0),
            };
            codes.push_str(&format!("{code:02x}"));
            colours.push_str(&format!("{fg:02x}"));
        }
        println!("{codes} {colours}");
    }
    let (r, c) = screen.cursor();
    println!("{} {}", r - screen.top(), c);
}
