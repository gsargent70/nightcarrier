//! Boards: failed calls, the dial queue, board notes and full screen.

use std::time::Duration;

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::Queryable;

use super::keys::call;
use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, click_button, field, fill, idle, notifications,
    press, screen_text, set_focused, set_fullscreen, shows, shows_containing, type_key, wait_for,
};

/// Quick connect to `host`:`port` from the address book.
fn quick_connect(h: &mut egui_kittest::Harness<'static, crate::app::App>, host: &str, port: u16) {
    press(h, Modifiers::ALT, Key::D);
    fill(h, |h| field(h, "bbs.example.org"), host);
    fn port_field<'h>(
        h: &'h egui_kittest::Harness<'static, crate::app::App>,
    ) -> egui_kittest::Node<'h> {
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|n| {
                n.value()
                    .is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
            })
            .expect("the port field")
    }
    fill(h, port_field, &port.to_string());
    // The second Connect is Quick connect's (the first is the entry's).
    let connects: Vec<_> = h.get_all_by_label("Connect").collect();
    connects.last().unwrap().click();
    h.run_steps(2);
}

/// A board that doesn't exist and one on a closed port: the notice says
/// what happened in plain words, Try again calls again and Address Book…
/// opens the book.
#[test]
fn failed_calls_explain_and_offer_the_way_on() {
    for (host, port, says) in [
        ("nosuchhost.invalid", 23, "couldn't find nosuchhost.invalid"),
        (
            "127.0.0.1",
            FakeBoard::closed_port(),
            "nothing is taking calls",
        ),
    ] {
        let s = Scratch::new("fail");
        let mut h = app(&s.config_path());
        quick_connect(&mut h, host, port);
        wait_for(&mut h, 10.0, "the failure notice", |h| {
            h.state().windows.failure.is_some()
        });
        h.run_steps(2);
        assert!(shows(&h, &format!("Couldn't connect to {host}")), "{host}");
        assert!(shows_containing(&h, says), "{host}: notice text");

        let calls = h.state().calls_made;
        click(&mut h, "Try again");
        assert_eq!(h.state().calls_made, calls + 1, "Try again calls again");
        wait_for(&mut h, 10.0, "the second failure", |h| {
            h.state().windows.failure.is_some()
        });
        h.run_steps(2);
        click(&mut h, "Address Book…");
        assert!(h.state().windows.failure.is_none());
        assert!(h.state().windows.show_book, "Address Book… opens the book");
    }
}

/// Keep trying on the failed-call notice redials the board until it
/// answers.
#[test]
fn keep_trying_redials_until_the_board_answers() {
    let s = Scratch::new("keeptrying");
    let port = FakeBoard::later_port();
    let mut config = s.config();
    config.dial_pause = 5;
    config.address_book = vec![nightcarrier_book::Entry::new(
        "Late board",
        "127.0.0.1",
        port,
    )];
    s.save(&config);
    let mut h = app(&s.config_path());
    press(&mut h, Modifiers::ALT, Key::D);
    click_button(&mut h, "Late board");
    h.get_all_by_label("Connect").next().unwrap().click();
    wait_for(&mut h, 5.0, "the failure notice", |h| {
        h.state().windows.failure.is_some()
    });
    h.run_steps(2);
    click(&mut h, "Keep trying");
    assert!(h.state().dial.is_some(), "Keep trying starts a dial queue");
    // The board comes up while the queue waits between tries.
    let board = FakeBoard::start_on(port, Behaviour::Answer(b"WELCOME".to_vec()));
    wait_for(&mut h, 20.0, "the redial getting through", |h| {
        h.state().dial.is_none() && h.state().is_connected()
    });
    assert!(board.calls() >= 1);
}

/// The dial queue: the status bar follows along, a refusing and a busy
/// board are skipped, and it stops on the one that answers; in the
/// background, a notification names it.
#[test]
fn dial_queue_skips_busy_boards_and_stops_on_the_answer() {
    let s = Scratch::new("dialq");
    let busy = FakeBoard::start(Behaviour::BusyAfter(
        Duration::from_millis(300),
        b"ALL NODES BUSY".to_vec(),
    ));
    let answer = FakeBoard::start(Behaviour::Answer(b"WELCOME CALLER".to_vec()));
    let mut config = s.config();
    config.dial_rounds = 1;
    config.dial_pause = 5;
    config.address_book = vec![
        nightcarrier_book::Entry::new("Down board", "127.0.0.1", FakeBoard::closed_port()),
        busy.entry("Busy board", "c64"),
        answer.entry("Open board", "c64"),
    ];
    s.save(&config);
    let mut h = app(&s.config_path());
    set_focused(&mut h, false);
    click(&mut h, "Terminal");
    click(&mut h, "Dial queue…");
    click(&mut h, "Tick all shown");
    // Watch the status bar from the click on.
    h.get_by_label("Dial 3 boards").click();
    let mut statuses = Vec::new();
    wait_for(&mut h, 25.0, "the queue to finish", |h| {
        let st = &h.state().status;
        if statuses.last() != Some(st) {
            statuses.push(st.clone());
        }
        h.state().dial.is_none()
    });
    assert!(h.state().is_connected(), "statuses: {statuses:?}");
    assert_eq!(h.state().session.as_ref().unwrap().name, "Open board");
    for name in ["Down board", "Busy board", "Open board"] {
        assert!(
            statuses.iter().any(|s| s.contains(name)),
            "status bar never named {name}: {statuses:?}"
        );
    }
    assert_eq!(busy.calls(), 1);
    assert_eq!(answer.calls(), 1);
    assert!(
        screen_text(h.state())
            .to_lowercase()
            .contains("welcome caller")
    );
    let shown = notifications();
    assert!(
        shown.iter().any(|(t, _)| t == "Open board answered"),
        "{shown:?}"
    );
}

/// Alt+H stops the queue while it's calling and while it waits between
/// rounds.
#[test]
fn alt_h_stops_the_dial_queue() {
    // Calling: an SSH board that accepts the call but never says hello,
    // so the call never gets through. Waiting: a refusing board with two
    // tries, in the pause after the first.
    let silent = FakeBoard::start(Behaviour::Answer(Vec::new()));
    let mut ssh = silent.entry("Board", "ansi");
    ssh.set_protocol(nightcarrier_book::Protocol::Ssh);
    let refused = nightcarrier_book::Entry::new("Board", "127.0.0.1", FakeBoard::closed_port());
    for (entry, phase) in [(ssh, "calling"), (refused, "waiting")] {
        let s = Scratch::new("dialstop");
        let mut config = s.config();
        config.dial_rounds = 2;
        config.dial_pause = 30;
        config.address_book = vec![entry];
        s.save(&config);
        let mut h = app(&s.config_path());
        click(&mut h, "Terminal");
        click(&mut h, "Dial queue…");
        click(&mut h, "Dial 1 board");
        if phase == "waiting" {
            wait_for(&mut h, 5.0, "the pause between rounds", |h| {
                h.state().session.is_none() && h.state().status.to_lowercase().contains("round")
            });
        } else {
            idle(&mut h, 0.5);
            assert!(h.state().session.is_some(), "still calling");
            assert!(!h.state().is_connected(), "not through yet");
        }
        press(&mut h, Modifiers::ALT, Key::H);
        assert!(h.state().dial.is_none(), "{phase}: Alt+H stops the queue");
        assert!(h.state().session.is_none(), "{phase}: and hangs up");
        idle(&mut h, 0.3);
        assert!(h.state().session.is_none(), "{phase}: nothing dials again");
    }
}

/// A board whose "busy" message comes more than 10 seconds after it
/// answers has answered, as far as the queue knows: it stops there.
#[test]
fn a_late_busy_message_counts_as_an_answer() {
    let s = Scratch::new("latebusy");
    let late = FakeBoard::start(Behaviour::BusyAfter(
        Duration::from_secs(12),
        b"ALL NODES BUSY".to_vec(),
    ));
    let other = FakeBoard::start(Behaviour::Answer(b"OTHER".to_vec()));
    let mut config = s.config();
    config.dial_rounds = 1;
    config.dial_pause = 5;
    config.address_book = vec![late.entry("Slow board", "c64"), other.entry("Other", "c64")];
    s.save(&config);
    let mut h = app(&s.config_path());
    click(&mut h, "Terminal");
    click(&mut h, "Dial queue…");
    click(&mut h, "Tick all shown");
    click(&mut h, "Dial 2 boards");
    wait_for(&mut h, 12.0, "the queue to stop", |h| {
        h.state().dial.is_none()
    });
    assert_eq!(h.state().session.as_ref().unwrap().name, "Slow board");
    assert_eq!(other.calls(), 0, "the queue stopped on the slow board");
    // The busy message then arrives and the board hangs up; the queue
    // doesn't start again.
    wait_for(&mut h, 5.0, "the late hang-up", |h| {
        !h.state().is_connected()
    });
    idle(&mut h, 0.5);
    assert!(h.state().dial.is_none());
    assert_eq!(other.calls(), 0);
}

/// My notes typed in the editor and added during a call survive a
/// restart.
#[test]
fn board_notes_survive_a_restart() {
    let s = Scratch::new("notes");
    let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", "c64")];
    s.save(&config);
    {
        let mut h = app(&s.config_path());
        press(&mut h, Modifiers::ALT, Key::D);
        click_button(&mut h, "Test board");
        h.get_all_by_label("Edit").last().unwrap().click();
        h.run_steps(3);
        fill(&mut h, |h| field(h, "handle"), "Handle is NIGHTOWL");
        click(&mut h, "Save");
        call(&mut h, "Test board", "HELLO");
        click(&mut h, "Terminal");
        click(&mut h, "Board notes…");
        let notes = h
            .get_all_by_role(egui::accesskit::Role::MultilineTextInput)
            .next()
            .expect("the notes editor");
        notes.focus();
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::End);
        h.step();
        h.get_all_by_role(egui::accesskit::Role::MultilineTextInput)
            .next()
            .unwrap()
            .type_text("\nDoor 7 is the good one");
        h.run_steps(2);
        // Typing in the notes doesn't go to the board.
        assert_eq!(board.received(), b"");
        // Quit, as the window's close button does.
        h.input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        h.run_steps(2);
    }
    let h = app(&s.config_path());
    let notes = &h.state().config.address_book[0].notes;
    assert!(notes.contains("Handle is NIGHTOWL"), "{notes:?}");
    assert!(notes.contains("Door 7 is the good one"), "{notes:?}");
}

/// F11 on a C64 and an ANSI board: the bars hide, typing still reaches
/// the board, and F11 brings them back.
#[test]
fn f11_hides_the_bars_and_keeps_typing() {
    for machine in ["c64", "ansi"] {
        let s = Scratch::new("f11");
        let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
        let mut config = s.config();
        config.address_book = vec![board.entry("Test board", machine)];
        s.save(&config);
        let mut h = app(&s.config_path());
        call(&mut h, "Test board", "HELLO");
        assert!(shows(&h, "Help"));

        h.key_down(Key::F11);
        h.step();
        assert!(
            super::support::viewport_commands(&h)
                .contains(&egui::ViewportCommand::Fullscreen(true)),
            "{machine}: F11 asks for full screen"
        );
        h.key_up(Key::F11);
        set_fullscreen(&mut h, true);
        h.run_steps(2);
        assert!(!shows(&h, "Help"), "{machine}: the menu bar hides");
        type_key(&mut h, Key::X, "x");
        wait_for(&mut h, 2.0, "typing at the board", |_| {
            !board.received().is_empty()
        });

        h.key_up(Key::F11);
        h.step();
        h.key_down(Key::F11);
        h.step();
        assert!(
            super::support::viewport_commands(&h)
                .contains(&egui::ViewportCommand::Fullscreen(false)),
            "{machine}: F11 again leaves full screen"
        );
        h.key_up(Key::F11);
        set_fullscreen(&mut h, false);
        h.run_steps(2);
        assert!(shows(&h, "Help"), "{machine}: the bars come back");
    }
}

/// Alt+Enter is a full screen key on Windows (TERM-27): it toggles once
/// however long it's held, and the board gets no Enter. Elsewhere it does
/// nothing, and a plain Enter always reaches the board.
#[test]
fn alt_enter_is_full_screen_on_windows_only() {
    let asks = |h: &egui_kittest::Harness<'static, crate::app::App>| {
        super::support::viewport_commands(h)
            .iter()
            .filter(|c| matches!(c, egui::ViewportCommand::Fullscreen(_)))
            .count()
    };
    for windows in [true, false] {
        let s = Scratch::new("alt-enter");
        let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
        let mut config = s.config();
        config.address_book = vec![board.entry("Test board", "ansi")];
        s.save(&config);
        let mut h = app(&s.config_path());
        assert_eq!(h.state().alt_enter, cfg!(windows));
        h.state_mut().alt_enter = windows;
        call(&mut h, "Test board", "HELLO");

        let enter = |repeat| egui::Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat,
            modifiers: egui::Modifiers::ALT,
        };
        h.input_mut().modifiers = egui::Modifiers::ALT;
        h.input_mut().events.push(enter(false));
        h.step();
        assert_eq!(asks(&h), usize::from(windows), "first press");
        for _ in 0..3 {
            h.input_mut().events.push(enter(true));
            h.step();
            assert_eq!(asks(&h), 0, "held");
        }
        h.input_mut().modifiers = egui::Modifiers::NONE;
        super::support::idle(&mut h, 0.2);
        assert!(board.received().is_empty(), "Alt+Enter stays here");

        h.key_press(Key::Enter);
        wait_for(&mut h, 2.0, "Enter at the board", |_| {
            board.received() == b"\r"
        });
    }
}

/// When no board answers, the queue says so in the status bar and, in the
/// background, in a notification, as it does for an answer.
#[test]
fn a_dial_queue_that_gives_up_says_so() {
    let s = Scratch::new("dialgiveup");
    let mut config = s.config();
    config.dial_rounds = 1;
    config.address_book = vec![nightcarrier_book::Entry::new(
        "Down board",
        "127.0.0.1",
        FakeBoard::closed_port(),
    )];
    s.save(&config);
    let mut h = app(&s.config_path());
    set_focused(&mut h, false);
    let ctx = h.ctx.clone();
    h.state_mut().start_dial(&ctx, config.address_book.clone());
    wait_for(&mut h, 10.0, "the queue to give up", |h| {
        h.state().dial.is_none()
    });
    assert_eq!(h.state().status, "Dial queue: no board answered.");
    let shown = notifications();
    assert!(
        shown
            .iter()
            .any(|(t, b)| t == "No board answered" && b.contains("no board answered")),
        "{shown:?}"
    );
}

/// Two copies of the program open at once (SET-23): a board added in one
/// is still there after a call from the other.
#[test]
fn two_open_copies_keep_each_others_boards() {
    let s = Scratch::new("two-copies");
    let board = FakeBoard::start(Behaviour::Answer(b"Hello\r\n".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Called", "ansi")];
    s.save(&config);
    let mut one = app(&s.config_path());
    let mut two = app(&s.config_path());
    let new = nightcarrier_book::Entry::new("New board", "new.example", 23);
    one.state_mut().config.address_book.push(new);
    one.state_mut().save_config();
    super::keys::open_and_connect(&mut two, "Called");
    wait_for(&mut two, 10.0, "the call", |h| h.state().rx > 0);
    drop(two);
    one.state_mut().config.theme = "light".into();
    one.state_mut().save_config();
    drop(one);
    let saved = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    let names: Vec<_> = saved.address_book.iter().map(|e| &e.name[..]).collect();
    assert_eq!(names, ["Called", "New board"]);
    let calls = saved.call_stats("127.0.0.1", board.port).unwrap().calls;
    assert_eq!((calls, saved.theme.as_str()), (1, "light"));
}

/// A board that floods the caller with questions and never reads the
/// answers (CONN-16): the window keeps working, and hangs up when told.
#[test]
fn a_board_that_floods_and_never_reads_can_be_hung_up() {
    use std::io::Write;
    use std::time::Instant;
    let s = Scratch::new("flood");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let ask = b"\x1b[6n".repeat(16 * 1024);
        // Forty megabytes, unless it's hung up.
        for _ in 0..640 {
            if sock.write_all(&ask).is_err() {
                return;
            }
        }
        std::thread::sleep(Duration::from_secs(30));
    });
    let mut config = s.config();
    let mut e = nightcarrier_book::Entry::new("Flood", "127.0.0.1", port);
    e.machine = "ansi".into();
    config.address_book = vec![e];
    s.save(&config);
    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "Flood");
    let refused = "Send failed: the board isn't reading";
    let mut longest = Duration::ZERO;
    let end = Instant::now() + Duration::from_secs(60);
    while h.state().status != refused {
        assert!(Instant::now() < end, "status: {}", h.state().status);
        let start = Instant::now();
        h.step();
        longest = longest.max(start.elapsed());
    }
    // (12 seconds before; this is a slow debug build on a busy machine.)
    assert!(longest < Duration::from_secs(3), "a frame took {longest:?}");
    press(&mut h, Modifiers::ALT, Key::H);
    assert!(h.state().session.is_none());
}

/// A Kermit download offered while a paste is being typed waits for it:
/// the paste would go on into the transfer.
#[test]
fn a_kermit_download_waits_for_a_paste() {
    let s = Scratch::new("kermit-paste");
    let board = FakeBoard::start(Behaviour::Answer(b"Ready.".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Files", "ansi")];
    config.paste_char_delay_ms = 200;
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Files", "Ready.");
    let file = nightcarrier_transfer::kermit::OutgoingFile {
        name: "A.TXT".into(),
        data: b"text".to_vec(),
    };
    let (_, first) =
        nightcarrier_transfer::Transfer::kermit_send(vec![file], std::time::Instant::now());
    h.state_mut().start_paste(&"typing ".repeat(50));
    board.send(&first);
    let rx = h.state().rx;
    wait_for(&mut h, 5.0, "the offer", |h| h.state().rx > rx);
    idle(&mut h, 0.3);
    assert!(h.state().transfer.is_none());
    assert!(h.state().paste.is_some());
    // The board asks again once it's done.
    h.state_mut().stop_paste();
    board.send(&first);
    wait_for(&mut h, 5.0, "the download", |h| {
        h.state().transfer.is_some()
    });
}

/// One board kept twice, as a C64 and as a PC: the notes and the preview
/// belong to the entry called, not to the first with its address.
#[test]
fn notes_and_preview_go_to_the_entry_called() {
    let s = Scratch::new("twins");
    let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("As C64", "c64"), board.entry("As PC", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "As PC", "HELLO");
    click(&mut h, "Terminal");
    click(&mut h, "Board notes…");
    assert!(h.query_by_label("Notes: As PC").is_some());
    h.state_mut().windows.show_notes = false;
    h.state_mut().session.as_mut().unwrap().ahead = Duration::from_secs(60);
    press(&mut h, Modifiers::ALT, Key::H);
    h.run_steps(2);
    // Moved in the list meanwhile.
    h.state_mut().config.address_book.reverse();
    click(&mut h, "Use it");
    let book = &h.state().config.address_book;
    assert_eq!(
        (book[0].name.as_str(), book[1].name.as_str()),
        ("As PC", "As C64")
    );
    assert!(!book[0].screenshot.is_empty());
    assert!(book[1].screenshot.is_empty());
    // Renamed: still found, by its machine; alone at its address, too.
    let mut call = book[0].clone();
    call.name = "Old name".into();
    assert_eq!(h.state().entry_index(&call), Some(0));
    call.machine = "c64".into();
    assert_eq!(h.state().entry_index(&call), Some(1));
    call.machine = "amiga".into();
    assert!(h.state().entry_index(&call).is_some());
    call.port += 1;
    assert_eq!(h.state().entry_index(&call), None);
}
