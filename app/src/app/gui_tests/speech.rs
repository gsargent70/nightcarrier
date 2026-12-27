//! The screen reader (TERM-26), through the same AccessKit tree a screen
//! reader reads: the terminal's text, and new text announced as the board
//! sends it.

use eframe::egui::{self, Key, Modifiers};
use egui::accesskit::{Live, Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::features::board_with;
use super::keys::call;
use super::support::{app, idle, wait_for};
use crate::app::App;

/// What the live "board says" node says now.
fn said(h: &Harness<'static, App>) -> String {
    let node = h.get_by_role(Role::Status);
    assert_eq!(node.accesskit_node().live(), Live::Polite);
    node.accesskit_node().label().unwrap_or_default()
}

/// Wait until the live node says something new, and return it.
fn next_said(h: &mut Harness<'static, App>, before: &str) -> String {
    let before = before.to_string();
    wait_for(h, 3.0, "something new to be said", |h| said(h) != before);
    said(h)
}

fn alt(h: &mut Harness<'static, App>, key: Key) {
    for pressed in [true, false] {
        h.event(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::ALT,
        });
    }
    h.run_steps(2);
}

#[test]
fn a_screen_reader_hears_the_board() {
    let (s, board, config) = board_with("ansi", b"Welcome to the test board\r\nYour name: ");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Your name:");

    // The board's greeting is read once it stops sending.
    let before = said(&h);
    let first = next_said(&mut h, &before);
    assert!(
        first.contains("Welcome to the test board\nYour name:"),
        "{first:?}"
    );
    // The terminal says what it is, and holds the screen's text.
    let terminal = h.get_by_role(Role::Terminal);
    let ak = terminal.accesskit_node();
    assert_eq!(
        ak.label().as_deref(),
        Some("Terminal, Test board (ANSI / PC)")
    );
    assert!(ak.value().unwrap().contains("Welcome to the test board"));
    // ...and as text runs, which is how AT-SPI hands out a widget's text.
    let runs: String = terminal
        .children()
        .filter(|c| c.accesskit_node().role() == Role::TextRun)
        .filter_map(|c| c.accesskit_node().value())
        .collect();
    assert!(runs.contains("Welcome to the test board"), "{runs:?}");

    // Only what's new is read: the next lines, not the greeting again.
    board.send(b"\r\nHello, caller.\r\nThe time is noon.\r\n");
    let next = next_said(&mut h, &first);
    assert_eq!(next, "Hello, caller.\nThe time is noon.");

    // A cleared and redrawn screen reads the new screen.
    board.send(b"\x1b[2J\x1b[HMain menu\r\n[G]oodbye\r\n");
    let menu = next_said(&mut h, &next);
    assert_eq!(menu, "Main menu\n[G]oodbye");

    // Nothing new, nothing said.
    idle(&mut h, 0.6);
    assert_eq!(said(&h), menu);

    // Alt+L reads the whole screen, and again when asked again.
    alt(&mut h, Key::L);
    let whole = said(&h);
    assert_eq!(whole.trim_end_matches('\u{200B}'), "Main menu\n[G]oodbye");
    alt(&mut h, Key::L);
    let again = said(&h);
    assert_ne!(again, whole, "the same words again must still be announced");
    assert_eq!(again.trim_end_matches('\u{200B}'), "Main menu\n[G]oodbye");
}

/// A flood is read from its newest lines, starting at a whole line, and
/// lines that scrolled off before the board paused are read too.
#[test]
fn a_flood_reads_its_newest_lines() {
    let (s, board, config) = board_with("ansi", b"Ready.");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    let start = next_said(&mut h, "");
    let mut flood = Vec::new();
    for n in 0..400 {
        flood.extend_from_slice(format!("Line number {n} of the long list\r\n").as_bytes());
    }
    board.send(&flood);
    let got = next_said(&mut h, &start);
    assert!(got.ends_with("Line number 399 of the long list"), "{got:?}");
    assert!(got.chars().count() <= 4000);
    assert!(got.starts_with("Line number "), "starts mid-line: {got:?}");
    // Rows that scrolled off the 25-row screen are in it too.
    assert!(got.contains("Line number 300 of"), "{got:?}");
}

/// With View → Fixed screen, a line that scrolls the screen is read on
/// its own, not the whole screen again (found by the wave 3 review).
#[test]
fn a_fixed_screen_reads_only_the_new_line() {
    let (s, board, mut config) = board_with("ansi", b"Ready.");
    config.fixed_screen = true;
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    let mut lines = Vec::new();
    for n in 0..40 {
        lines.extend_from_slice(format!("Line number {n} of the list\r\n").as_bytes());
    }
    board.send(&lines);
    let before = next_said(&mut h, "");
    let before = if before.contains("Line number 39") {
        before
    } else {
        next_said(&mut h, &before)
    };
    assert!(before.contains("Line number 39"), "{before:?}");
    board.send(b"One more line\r\n");
    let got = next_said(&mut h, &before);
    assert_eq!(got.trim_end_matches('\u{200B}'), "One more line");
}

/// A screen reader started part-way through a long session hears the new
/// line and at most the screen, not the old scrollback.
#[test]
fn a_late_screen_reader_skips_the_old_scrollback() {
    let (s, board, config) = board_with("ansi", b"Ready.");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    let mut lines = Vec::new();
    for n in 0..200 {
        lines.extend_from_slice(format!("Line number {n} of the list\r\n").as_bytes());
    }
    board.send(&lines);
    wait_for(&mut h, 3.0, "the list", |h| {
        h.state().screen_text().contains("Line number 199")
    });
    // The screen reader starts now: it has heard nothing yet.
    h.state_mut().speech = Default::default();
    board.send(b"Just this\r\n");
    let got = next_said(&mut h, "");
    assert!(got.contains("Just this"), "{got:?}");
    assert!(
        !got.contains("Line number 100 "),
        "old scrollback read: {got:?}"
    );
}

/// Controls a screen reader can't name, in the window open now.
fn unnamed(h: &Harness<'static, App>) -> Vec<String> {
    fn walk(node: &egui_kittest::Node<'_>, out: &mut Vec<String>) {
        for child in node.children() {
            let ak = child.accesskit_node();
            let interactive = matches!(
                ak.role(),
                Role::Button
                    | Role::CheckBox
                    | Role::RadioButton
                    | Role::TextInput
                    | Role::MultilineTextInput
                    | Role::PasswordInput
                    | Role::ComboBox
                    | Role::SpinButton
                    | Role::Slider
                    | Role::Link
            );
            if interactive && ak.label().is_none_or(|l| l.trim().is_empty()) {
                out.push(format!(
                    "{:?} value={:?} at {:?}",
                    ak.role(),
                    ak.value(),
                    child.rect()
                ));
            }
            walk(&child, out);
        }
    }
    let mut out = Vec::new();
    walk(&h.root(), &mut out);
    out
}

/// Open Offline Mail on the sample packet, a reply being written.
fn script_mail(h: &mut Harness<'static, App>, s: &super::support::Scratch) {
    let file = s.dir.join("VERT.QWK");
    std::fs::write(&file, super::mail::packet()).unwrap();
    h.state_mut().open_packet(&file);
    h.run_steps(3);
    super::support::click(h, "Next Unread");
    super::support::click(h, "Reply");
}

/// Every button, box and field in the main windows has a name a screen
/// reader can say.
#[test]
fn every_control_has_a_name() {
    let (s, _board, mut config) = board_with("ansi", b"Ready.");
    config.address_book[0].notes = "Sysop: Ann".into();
    config.address_book[0].login_steps = vec![nightcarrier_book::LoginStep {
        wait: "name:".into(),
        send: "{user}\n".into(),
    }];
    config.macros = vec!["hello\n".into()];
    s.save(&config);
    let mut h = app(&s.config_path());
    let mut problems = Vec::new();
    let mut check = |h: &mut Harness<'static, App>, window: &str| {
        h.run_steps(3);
        for p in unnamed(h) {
            problems.push(format!("{window}: {p}"));
        }
    };
    check(&mut h, "main window");
    h.state_mut().windows.show_book = true;
    check(&mut h, "address book");
    h.state_mut().begin_edit(Some(0));
    check(&mut h, "entry editor");
    h.state_mut().edit = None;
    h.state_mut().windows.show_book = false;
    h.state_mut().windows.show_settings = true;
    check(&mut h, "settings");
    h.state_mut().windows.show_settings = false;
    h.state_mut().windows.show_keys = true;
    check(&mut h, "keys");
    h.state_mut().windows.show_keys = false;
    h.state_mut().windows.show_about = true;
    check(&mut h, "about");
    h.state_mut().windows.show_about = false;
    h.state_mut().open_find();
    check(&mut h, "find");
    h.state_mut().windows.find = None;
    script_mail(&mut h, &s);
    check(&mut h, "offline mail");
    h.state_mut().windows.mail = None;
    h.state_mut().open_dial_setup();
    check(&mut h, "dial queue");
    h.state_mut().windows.dial_setup = None;
    call(&mut h, "Test board", "Ready.");
    h.state_mut().windows.show_notes = true;
    check(&mut h, "board notes");
    // The check itself must find controls (a filter that finds nothing
    // would pass).
    assert!(h.query_by_label("My notes").is_some());
    h.state_mut().windows.show_notes = false;
    h.state_mut().windows.show_palette = true;
    check(&mut h, "character palette");
    assert!(h.query_by_label_contains("key Shift+A").is_some());
    h.state_mut().windows.show_palette = false;
    h.state_mut().toggle_session_text();
    check(&mut h, "session text");
    assert!(h.query_by_label("Copy all").is_some());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
