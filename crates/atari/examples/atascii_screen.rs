//! Print the 40×24 screen NightCarrier's ATASCII interpreter produces for a
//! file, as Atari screen RAM would hold it (internal codes, bit 7 = inverse),
//! followed by the cursor row and column. Used by tools/atari-test/e_oracle.py.
//!
//! ```sh
//! cargo run -p nightcarrier-atari --example atascii_screen -- FILE
//! ```

use nightcarrier_atari::{Atari, font::internal_code};
use nightcarrier_core::{Attrs, Machine};

fn main() {
    let path = std::env::args().nth(1).expect("usage: atascii_screen FILE");
    let data = std::fs::read(&path).expect("read file");
    let mut atari = Atari::new();
    let mut screen = atari.new_screen(true);
    atari.feed(&data, &mut screen);
    let mut out = String::new();
    for row in screen.viewport_rows() {
        for c in 0..40 {
            let b = match row.cells.get(c) {
                Some(cell) if !cell.is_empty() => {
                    let inv = if cell.attrs.contains(Attrs::REVERSE) {
                        0x80
                    } else {
                        0
                    };
                    internal_code(cell.code as u8) | inv
                }
                _ => 0,
            };
            out.push_str(&format!("{b:02x}"));
        }
        out.push('\n');
    }
    let (r, c) = screen.cursor();
    println!("{out}{} {}", r - screen.top(), c);
}
