//! SyncTERM's CTerm extensions (TERM-23) in the whole app: a board asks
//! who we are, switches to the Commodore font for some text, and the
//! screen draws that text from the C64 font while the rest stays CP437.

use egui_kittest::Harness;

use super::keys::call;
use super::support::{Behaviour, FakeBoard, Scratch, app, wait_for};
use crate::app::App;
use crate::machines;
use nightcarrier_book::FontChoice;

/// Device attributes, then "AB" in font 32 (C64 upper case), then back to
/// CP437 for "CD", and a sign of life.
const BOARD: &[u8] = b"\x1b[c\x1b[0;32 DAB\x1b[0;0 DCD\x1b[=1n READY";

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The glyph's pixel rows in the font the screen is drawn with.
fn drawn(h: &Harness<'static, App>, col: usize) -> Vec<u8> {
    let app = h.state();
    let cell = app.screen.rows()[app.screen.top()].cells[col];
    let g = app.machine.glyph(&cell).expect("a glyph");
    let font = app.machine.font().expect("a font");
    (0..font.height).map(|y| font.row(g, y)).collect()
}

#[test]
fn a_board_switches_to_the_commodore_font() {
    let s = Scratch::new("cterm");
    let board = FakeBoard::start(Behaviour::Answer(BOARD.to_vec()));
    let mut config = s.config();
    config.set_builtin_font("ansi");
    config.set_builtin_font("c64");
    config.address_book = vec![board.entry("CTerm board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());

    call(&mut h, "CTerm board", "READY");
    wait_for(&mut h, 3.0, "the answers at the board", |_| {
        contains(&board.received(), b"\x1b[=1;46;0;0;0;0;0n")
    });
    assert!(
        contains(&board.received(), b"\x1b[=67;84;101;114;109;"),
        "{:?}",
        board.received()
    );

    // "A" in font 32 is screen code 0x41 of the C64 set, each row doubled
    // to the 8 × 16 cell; "C" is still the CP437 glyph.
    let c64 = machines::load_font("c64", FontChoice::Builtin)
        .font
        .unwrap();
    let doubled: Vec<u8> = (0..8).flat_map(|y| [c64.row(0x41, y); 2]).collect();
    assert_eq!(drawn(&h, 0), doubled);
    let cp437 = machines::load_font("ansi", FontChoice::Builtin)
        .font
        .unwrap();
    let c: Vec<u8> = (0..16).map(|y| cp437.row(u16::from(b'C'), y)).collect();
    assert_eq!(drawn(&h, 2), c);
    assert_ne!(drawn(&h, 0), drawn(&h, 2));
    h.run_steps(2);
    assert!(
        h.state()
            .textures
            .keys()
            .any(|k| k.starts_with("ansi||") && k.ends_with("|1")),
        "the screen is drawn with the new font: {:?}",
        h.state().textures.keys().collect::<Vec<_>>()
    );

    // Choosing another font in Settings drops the old drawings (they were
    // kept before: the cache's keys carry the character set too).
    h.state_mut().reload_font("ansi");
    assert!(!h.state().textures.keys().any(|k| k.starts_with("ansi|")));
}

/// Art opened before any call may switch fonts too.
#[test]
fn art_switches_fonts_too() {
    let s = Scratch::new("ctermart");
    let mut config = s.config();
    config.set_builtin_font("ansi");
    config.set_builtin_font("c64");
    s.save(&config);
    let mut h = app(&s.config_path());
    let art = s.dir.join("fonts.ans");
    std::fs::write(&art, b"\x1b[0;32 DA\x1b[0;0 DA").unwrap();
    h.state_mut().open_art(&art);
    h.run_steps(2);
    let c64 = machines::load_font("c64", FontChoice::Builtin)
        .font
        .unwrap();
    let doubled: Vec<u8> = (0..8).flat_map(|y| [c64.row(0x41, y); 2]).collect();
    assert_eq!(drawn(&h, 0), doubled, "art in the C64 font");
    assert_ne!(drawn(&h, 1), doubled, "and back in CP437");
}
