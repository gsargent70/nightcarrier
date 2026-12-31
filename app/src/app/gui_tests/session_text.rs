//! View → Session Text (TERM-09): the whole session, scrollback and
//! screen, as plain text to select, copy and save, following the board.

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use super::features::{board_with, copied};
use super::keys::call;
use super::support::{click, idle, press, wait_for};
use crate::dialogs::script;

/// What the board sent, as the lines a reader would expect.
fn lines(from: usize, to: usize) -> String {
    (from..=to)
        .map(|i| format!("Line {i} of the session\n"))
        .collect()
}

fn sent(from: usize, to: usize) -> Vec<u8> {
    lines(from, to).replace('\n', "\r\n").into_bytes()
}

#[test]
fn the_whole_session_as_text() {
    // Sixty lines: more than the 25-row screen holds.
    let (s, board, config) = board_with("ansi", &sent(1, 60));
    s.save(&config);
    let mut h = super::support::app(&s.config_path());
    call(&mut h, "Test board", "Line 60 of the session");

    press(&mut h, Modifiers::ALT, Key::E);
    h.run_steps(2);
    assert!(
        h.query_by_label_contains("Session Text: Test board")
            .is_some()
    );
    let text = |h: &egui_kittest::Harness<'static, crate::app::App>| {
        h.state().windows.session_text.as_ref().unwrap().text()
    };
    // Everything, from the first line, and nothing else.
    assert_eq!(text(&h), lines(1, 60));
    // The lines in view are there as text, for reading and selecting;
    // the newest are in view.
    assert!(h.query_by_label("Line 60 of the session").is_some());

    // It follows the board.
    board.send(&sent(61, 70));
    wait_for(&mut h, 3.0, "the new lines", |h| text(h) == lines(1, 70));

    // Copy all puts the lot on the clipboard.
    click(&mut h, "Copy all");
    // (`click` runs frames after the click; the copy was in the first.)
    assert!(
        h.state().status.contains("Copied 70 lines"),
        "{}",
        h.state().status
    );

    // Save as text writes it, under the board's name.
    let file = s.dir.join("session.txt");
    script::answer(vec![file.clone()]);
    click(&mut h, "Save as text…");
    idle(&mut h, 0.3);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), lines(1, 70));
    let dialog = script::seen().pop().unwrap();
    assert_eq!(dialog.name.as_deref(), Some("Test_board.txt"));
    assert_eq!(dialog.extensions, [vec!["txt".to_string()]]);

    // Alt+E puts it away.
    press(&mut h, Modifiers::ALT, Key::E);
    assert!(h.state().windows.session_text.is_none());
}

/// Copy all copies exactly the text shown.
#[test]
fn copy_all_copies_the_text() {
    let (s, _board, config) = board_with("ansi", &sent(1, 30));
    s.save(&config);
    let mut h = super::support::app(&s.config_path());
    call(&mut h, "Test board", "Line 30 of the session");
    press(&mut h, Modifiers::ALT, Key::E);
    h.run_steps(2);
    h.get_by_label("Copy all").click();
    h.step();
    assert_eq!(copied(&h).as_deref(), Some(lines(1, 30).as_str()));
}

/// A longer art file opened after another shows only its own lines.
#[test]
fn a_new_screen_starts_the_text_again() {
    let s = super::support::Scratch::new("text-art");
    s.save(&s.config());
    let art = |name: &str, lines: usize| {
        let path = s.dir.join(format!("{name}.ans"));
        let text: String = (1..=lines).map(|n| format!("{name} {n}\r\n")).collect();
        std::fs::write(&path, text).unwrap();
        path
    };
    let (one, two) = (art("one", 40), art("two", 100));
    let mut h = super::support::app(&s.config_path());
    h.state_mut().open_art(&one);
    press(&mut h, Modifiers::ALT, Key::E);
    idle(&mut h, 0.4);
    let text = |h: &egui_kittest::Harness<'static, super::super::App>| {
        h.state().windows.session_text.as_ref().unwrap().text()
    };
    assert!(text(&h).starts_with("one 1\n"));
    h.state_mut().open_art(&two);
    idle(&mut h, 0.4);
    let want: String = (1..=100).map(|n| format!("two {n}\n")).collect();
    assert_eq!(text(&h), want);
}
