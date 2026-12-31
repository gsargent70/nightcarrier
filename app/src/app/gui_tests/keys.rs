//! Keys: the app's own shortcuts never reach the board, and the board's
//! keys never zoom the window.

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::Queryable;

use super::support::{
    Behaviour, FakeBoard, Scratch, app, idle, press, screen_text, type_key, wait_for,
};

/// Call `name` from the address book, as a person would: Alt+D, pick the
/// entry, Connect. Waits until the board's greeting is on screen.
pub fn call(h: &mut egui_kittest::Harness<'static, crate::app::App>, name: &str, greeting: &str) {
    open_and_connect(h, name);
    // PETSCII shows ASCII capitals as lower case: compare without case.
    let greeting = greeting.to_lowercase();
    wait_for(h, 5.0, "the board's greeting", |h| {
        screen_text(h.state()).to_lowercase().contains(&greeting)
    });
}

/// Alt+D, pick the entry `name`, Connect.
pub fn open_and_connect(h: &mut egui_kittest::Harness<'static, crate::app::App>, name: &str) {
    press(h, Modifiers::ALT, Key::D);
    // Kittest's clock only moves with frames: leave a pause, so this
    // click and an earlier one on the entry don't make a double click
    // (which connects by itself).
    h.run_steps(30);
    h.get_by_role_and_label(egui::accesskit::Role::Button, name)
        .click();
    h.step();
    h.get_all_by_label("Connect").next().unwrap().click();
    h.run_steps(2);
}

/// Alt+D opens the address book and Alt+H hangs up, on a C64 board and an
/// ANSI board, and neither key (nor the Alt) reaches the board.
#[test]
fn alt_d_and_alt_h_stay_out_of_the_board() {
    for (machine, greeting) in [("c64", "HELLO C64"), ("ansi", "Hello ANSI")] {
        let s = Scratch::new("altdh");
        let board = FakeBoard::start(Behaviour::Answer(greeting.as_bytes().to_vec()));
        let mut config = s.config();
        config.address_book = vec![board.entry("Test board", machine)];
        s.save(&config);
        let mut h = app(&s.config_path());
        call(&mut h, "Test board", greeting);
        assert!(
            !h.state().windows.show_book,
            "Connect closes the address book"
        );

        // Something typed does reach the board (so the check below means
        // something).
        type_key(&mut h, Key::X, "x");
        wait_for(&mut h, 2.0, "a typed key at the board", |_| {
            !board.received().is_empty()
        });
        board.clear();

        press(&mut h, Modifiers::ALT, Key::D);
        assert!(
            h.state().windows.show_book,
            "{machine}: Alt+D opens the book"
        );
        press(&mut h, Modifiers::NONE, Key::Escape);
        h.state_mut().windows.show_book = false;
        h.step();
        press(&mut h, Modifiers::ALT, Key::H);
        wait_for(&mut h, 2.0, "the hang-up", |h| !h.state().is_connected());
        idle(&mut h, 0.2);
        assert_eq!(
            board.received(),
            b"",
            "{machine}: Alt+D / Alt+H sent bytes to the board"
        );
    }
}

/// Ctrl+Minus, Ctrl+Plus and Ctrl+0 on a board don't zoom the window.
#[test]
fn ctrl_minus_and_plus_dont_zoom() {
    let s = Scratch::new("zoom");
    let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", "c64")];
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "HELLO");
    // Each direction on its own (zooming out then in would end at 100%
    // either way).
    for key in [Key::Minus, Key::Plus, Key::Equals] {
        for _ in 0..2 {
            press(&mut h, Modifiers::CTRL | Modifiers::COMMAND, key);
        }
        assert_eq!(h.ctx.zoom_factor(), 1.0, "Ctrl+{key:?} zoomed");
    }
}

/// Help → Manual opens the manual's web page.
#[test]
fn help_manual_opens_the_manual() {
    let s = Scratch::new("manual");
    let mut h = app(&s.config_path());
    h.get_by_label("Help").click();
    h.step();
    h.get_by_label("Manual").click();
    h.step();
    let url = h
        .output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        });
    assert_eq!(url.as_deref(), Some(crate::app::menus::MANUAL_URL));
}

/// Press Alt+`key` the way a Mac sends Option+`key`: the key, plus the
/// symbol the Mac keyboard types for it, while Option is held. Returns
/// what it put on the clipboard, if anything.
fn option(
    h: &mut egui_kittest::Harness<'static, crate::app::App>,
    key: Key,
    symbol: &str,
) -> Option<String> {
    let input = h.input_mut();
    input.modifiers = Modifiers::ALT;
    let ev = |pressed| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: Modifiers::ALT,
    };
    input.events.push(ev(true));
    input.events.push(egui::Event::Text(symbol.into()));
    input.events.push(ev(false));
    h.step();
    let copied = super::features::copied(h);
    h.input_mut().modifiers = Modifiers::NONE;
    h.step();
    copied.or_else(|| super::features::copied(h))
}

/// Option+A, Option+C and Option+V on a Mac select the screen, copy it and
/// paste: the symbols the Mac types for them (å, ç, √) never reach the
/// board, only the pasted text does.
#[test]
fn option_shortcuts_dont_type_mac_symbols() {
    let s = Scratch::new("option");
    let board = FakeBoard::start(Behaviour::Answer(b"Hello Mac".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", "ansi")];
    config.paste_char_delay_ms = 0;
    config.paste_line_delay_ms = 0;
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Hello Mac");
    board.clear();

    option(&mut h, Key::A, "å");
    assert!(h.state().selection.is_some(), "Option+A selects the screen");
    let text = option(&mut h, Key::C, "ç").expect("Option+C copies");
    assert!(text.contains("Hello Mac"), "{text:?}");
    option(&mut h, Key::V, "√");
    h.event(egui::Event::Paste("pasted".into()));
    wait_for(&mut h, 3.0, "the paste at the board", |h| {
        h.state().paste.is_none() && !board.received().is_empty()
    });
    idle(&mut h, 0.2);
    assert_eq!(String::from_utf8_lossy(&board.received()), "pasted");
}

/// Cmd+C and Cmd+V copy and paste on a Mac, and nothing typed with Cmd
/// reaches the board. Ctrl+C still does.
#[test]
fn mac_command_keys_belong_to_the_app() {
    let s = Scratch::new("command");
    let board = FakeBoard::start(Behaviour::Answer(b"Hello Mac".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", "ansi")];
    config.paste_char_delay_ms = 0;
    config.paste_line_delay_ms = 0;
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Hello Mac");
    press(&mut h, Modifiers::ALT, Key::A);
    board.clear();

    let cmd = Modifiers {
        mac_cmd: true,
        command: true,
        ..Modifiers::NONE
    };
    h.input_mut().modifiers = cmd;
    h.step();
    h.event(egui::Event::Copy);
    h.step();
    let text = super::features::copied(&h).expect("Cmd+C copies");
    assert!(text.contains("Hello Mac"), "{text:?}");
    h.event(egui::Event::Cut);
    h.key_press_modifiers(cmd, Key::Enter);
    h.step();
    // Cmd let go in the same frame.
    h.input_mut().modifiers = cmd;
    h.step();
    h.input_mut().modifiers = Modifiers::NONE;
    h.event(egui::Event::Paste("pasted".into()));
    wait_for(&mut h, 3.0, "the paste at the board", |h| {
        h.state().paste.is_none() && !board.received().is_empty()
    });
    idle(&mut h, 0.2);
    assert_eq!(String::from_utf8_lossy(&board.received()), "pasted");
    // Ctrl+C elsewhere arrives as the same event, without Cmd.
    board.clear();
    h.event(egui::Event::Copy);
    wait_for(&mut h, 3.0, "^C at the board", |_| board.received() == [3]);
}
