//! Bigger ANSI screens per entry (TERM-22): chosen in the editor, built
//! at that size, and reported to the board over Telnet (NAWS), SSH (the
//! pty request) and the cursor-position probe Synchronet uses.

use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::keys::{call, open_and_connect};
use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, click_button, press, shows, wait_for,
};
use crate::app::App;
use crate::ssh::test_board::{Board, start_board};
use nightcarrier_book::{Entry, Protocol};

/// A board that asks for the window size (Telnet DO NAWS) and then for
/// the cursor position after moving as far as it can, as Synchronet
/// does to learn the screen's size.
const PROBE: &[u8] = b"\xff\xfd\x1f\x1b[255;255H\x1b[6n\x1b[HREADY";

fn naws(cols: u8, rows: u8) -> Vec<u8> {
    vec![255, 250, 31, 0, cols, 0, rows, 255, 240]
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Open the combo box showing `value`, as a click would.
fn open_combo(h: &mut Harness<'static, App>, value: &str) {
    use egui_kittest::kittest::by;
    let find = |value: String| {
        by().predicate(move |n| {
            n.role() == eframe::egui::accesskit::Role::ComboBox
                && n.value().as_deref() == Some(value.as_str())
        })
    };
    h.get(find(value.to_string())).scroll_to_me();
    h.run_steps(2);
    h.get(find(value.to_string())).click();
    h.run_steps(2);
}

fn size(h: &Harness<'static, App>) -> (usize, usize) {
    (h.state().screen.cols(), h.state().screen.height())
}

fn hang_up(h: &mut Harness<'static, App>) {
    press(h, Modifiers::ALT, Key::H);
    wait_for(h, 3.0, "the hang-up", |h| h.state().session.is_none());
}

/// Choose 132 × 37 in the editor: the board learns the size both ways
/// and the screen is built at it; another board with no choice gets
/// 80 × 25 again, and so does art opened afterwards.
#[test]
fn a_chosen_screen_size_is_built_and_reported() {
    let s = Scratch::new("screens");
    let board = FakeBoard::start(Behaviour::Answer(PROBE.to_vec()));
    let mut config = s.config();
    let mut big = board.entry("Big board", "ansi");
    big.set_protocol(Protocol::Telnet);
    let mut usual = board.entry("Usual board", "ansi");
    usual.set_protocol(Protocol::Telnet);
    config.address_book = vec![big, usual];
    s.save(&config);
    let mut h = app(&s.config_path());

    press(&mut h, Modifiers::ALT, Key::D);
    click_button(&mut h, "Big board");
    h.get_all_by_label("Edit").last().unwrap().click();
    h.run_steps(3);
    open_combo(&mut h, "80 × 25");
    click(&mut h, "132 × 37");
    click(&mut h, "Save");
    assert_eq!(h.state().config.address_book[0].screen_size, "132x37");
    h.run_steps(2);
    assert!(shows(&h, "132 × 37"), "the details show the size");
    press(&mut h, Modifiers::NONE, Key::Escape);
    h.run_steps(2);

    call(&mut h, "Big board", "READY");
    assert_eq!(size(&h), (132, 37));
    wait_for(&mut h, 3.0, "the size at the board", |_| {
        contains(&board.received(), b"\x1b[37;132R")
    });
    assert!(
        contains(&board.received(), &naws(132, 37)),
        "{:?}",
        board.received()
    );
    hang_up(&mut h);

    board.clear();
    call(&mut h, "Usual board", "READY");
    assert_eq!(size(&h), (80, 25));
    wait_for(&mut h, 3.0, "the size at the board", |_| {
        contains(&board.received(), b"\x1b[25;80R")
    });
    assert!(contains(&board.received(), &naws(80, 25)));
    hang_up(&mut h);

    // Art after a big call is drawn at the usual size.
    call(&mut h, "Big board", "READY");
    hang_up(&mut h);
    let art = s.dir.join("art.ans");
    std::fs::write(&art, b"\x1b[2JHello art").unwrap();
    h.state_mut().open_art(&art);
    assert_eq!(size(&h), (80, 25));
}

/// Over SSH the size goes in the terminal request.
#[test]
fn ssh_asks_for_the_chosen_size() {
    let s = Scratch::new("screenssh");
    let ssh = Board::new(None);
    let term = ssh.term.clone();
    let port = start_board(ssh);
    let mut e = Entry::new("SSH board", "127.0.0.1", port);
    e.machine = "ansi".into();
    e.set_protocol(Protocol::Ssh);
    e.ssh_user = "guest".into();
    e.screen_size = "80x50".into();
    let mut config = s.config();
    config.address_book = vec![e];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "SSH board");
    wait_for(&mut h, 5.0, "the host-key question", |h| {
        h.state().windows.prompt.is_some()
    });
    h.run_steps(2);
    click(&mut h, "Trust and connect");
    wait_for(&mut h, 5.0, "the terminal request", |_| {
        !term.lock().unwrap().is_empty()
    });
    assert!(
        term.lock().unwrap().ends_with(" 80x50"),
        "{}",
        term.lock().unwrap()
    );
    assert_eq!(size(&h), (80, 50));
}
