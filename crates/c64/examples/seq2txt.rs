//! Render a PETSCII `.seq` file through the C64 interpreter and print the
//! resulting scrollback as plain text (clear-screens shown as dashed lines).
//!
//! `cargo run -p nightcarrier-c64 --example seq2txt -- file.seq [--fixed]`

use nightcarrier_c64::{C64, export};
use nightcarrier_core::Machine;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: seq2txt <file.seq> [--fixed]");
        std::process::exit(2);
    };
    let fixed = args.any(|a| a == "--fixed");
    let data = std::fs::read(&path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let mut c64 = C64::new();
    let mut screen = c64.new_screen(fixed);
    c64.feed(&data, &mut screen);
    for row in screen.rows() {
        if row.separator {
            println!("{}", "- ".repeat(20));
        } else {
            print!("{}", export::to_text(std::slice::from_ref(row)));
        }
    }
}
