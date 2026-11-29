//! Print the 80×25 screen NightCarrier's ANSI interpreter produces for a
//! file, as text (CP437 decoded, trailing blanks trimmed), followed by the
//! cursor row and column. Used by tools/ansi-test/tmux_oracle.py.
//!
//! ```sh
//! cargo run -p nightcarrier-ansi --example ansi_screen -- FILE
//! ```

use nightcarrier_ansi::{Ansi, cp437::TABLE};
use nightcarrier_core::Machine;

fn main() {
    let path = std::env::args().nth(1).expect("usage: ansi_screen FILE");
    let data = std::fs::read(&path).expect("read file");
    let mut ansi = Ansi::new();
    let mut screen = ansi.new_screen(true);
    ansi.feed(&data, &mut screen);
    for row in screen.viewport_rows() {
        let line: String = row
            .cells
            .iter()
            .map(|c| {
                if c.is_empty() {
                    ' '
                } else {
                    TABLE[(c.code & 0xFF) as usize]
                }
            })
            .collect();
        println!("{}", line.trim_end());
    }
    let (r, c) = screen.cursor();
    println!("{} {}", r - screen.top(), c);
}
