//! The character palette (KEY-04): Alt+G or View opens it, each character
//! says its key, and a click sends its byte to the board.

use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::features::board_with;
use super::keys::call;
use super::support::{app, click_item, press, shows_containing, wait_for};
use crate::app::App;

/// The palette button whose name contains `text`.
fn character<'h>(h: &'h Harness<'static, App>, text: &'h str) -> egui_kittest::Node<'h> {
    h.get_by_label_contains(text)
}

fn received(board: &super::support::FakeBoard, h: &mut Harness<'static, App>, want: &[u8]) {
    wait_for(h, 3.0, "the board to get the byte", |_| {
        board.received().ends_with(want)
    });
}

#[test]
fn the_palette_sends_what_it_shows() {
    let (s, board, config) = board_with("c64", b"Ready.\r");
    s.save(&config);
    let mut h = app(&s.config_path());

    // Off line it opens, says how to use it, and sends nothing.
    press(&mut h, Modifiers::ALT, Key::G);
    assert!(shows_containing(&h, "Call a board to send these"));
    character(&h, "byte 193 ($C1), key Shift+A").click();
    h.run_steps(2);
    assert!(h.state().session.is_none());
    // Alt+G closes it again.
    press(&mut h, Modifiers::ALT, Key::G);
    assert!(h.query_by_label_contains("Character Palette").is_none());

    call(&mut h, "Test board", "Ready.");
    board.clear();
    click_item(&mut h, "View");
    click_item(&mut h, "Character Palette");
    assert!(shows_containing(&h, "Click a character to send it"));

    // Pointing at ♠ tells its key; clicking sends it.
    character(&h, "byte 193 ($C1), key Shift+A").hover();
    h.run_steps(2);
    assert!(shows_containing(&h, "Byte 193 ($C1): Shift+A"));
    character(&h, "byte 193 ($C1), key Shift+A").click();
    received(&board, &mut h, &[0xC1]);

    // A character no key types is still there to click.
    let keyless = h
        .state_mut()
        .palette_entries()
        .iter()
        .find(|e| e.key.is_none())
        .map(|e| e.byte)
        .expect("a character with no key");
    let name = format!("byte {keyless} (${keyless:02X}), no key");
    character(&h, &name).hover();
    h.run_steps(2);
    assert!(shows_containing(&h, "no key types it"));
    character(&h, &name).click();
    received(&board, &mut h, &[keyless]);

    // The C= graphics: the palette's key for ┌ is the one that sends it.
    board.clear();
    character(&h, "byte 176 ($B0), key Ctrl+A").click();
    received(&board, &mut h, &[0xB0]);
}

/// Another machine, another palette: the Atari's, with its own keys.
#[test]
fn each_machine_has_its_own_palette() {
    let (s, _board, config) = board_with("atari", b"READY\x9b");
    s.save(&config);
    let mut h = app(&s.config_path());
    // Open before the call, on the machine NightCarrier starts with...
    press(&mut h, Modifiers::ALT, Key::G);
    assert!(h.query_by_label_contains("($C1), key Shift+A").is_some());
    // ...and calling an Atari board brings the Atari's.
    call(&mut h, "Test board", "READY");
    h.run_steps(2);
    assert!(
        h.query_by_label_contains("Character Palette: Atari")
            .is_some()
    );
    character(&h, "byte 0 ($00), key Ctrl+,");
    assert!(h.query_by_label_contains("($C1), key Shift+A").is_none());
}

/// The glyph the palette shows for `byte` and the one the live screen
/// shows just left of the cursor.
fn palette_and_screen_glyph(h: &mut Harness<'static, App>, byte: u8) -> (Option<u16>, Option<u16>) {
    let cell = h
        .state_mut()
        .palette_entries()
        .iter()
        .find(|e| e.byte == byte)
        .expect("the byte is in the palette")
        .cell;
    let app = h.state();
    let (row, col) = app.screen.cursor();
    let live = app.screen.row(app.screen.top() + row).unwrap().cells[col - 1];
    (app.machine.glyph(&cell), app.machine.glyph(&live))
}

/// When the board switches the C64 to lower case, the palette draws what
/// the screen draws (found by the independent review of wave 3).
#[test]
fn the_palette_follows_the_c64s_case() {
    let (s, board, config) = board_with("c64", b"Ready.\r\x0eA");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    press(&mut h, Modifiers::ALT, Key::G);
    let (palette, screen) = palette_and_screen_glyph(&mut h, b'A');
    assert_eq!(
        palette, screen,
        "lower case: the palette's A isn't the screen's"
    );
    // And back to upper case.
    board.send(b"\x8eA");
    wait_for(&mut h, 3.0, "the second A", |h| {
        h.state().screen.cursor().1 == 2
    });
    let (palette, screen) = palette_and_screen_glyph(&mut h, b'A');
    assert_eq!(
        palette, screen,
        "upper case again: the palette didn't follow"
    );
}
