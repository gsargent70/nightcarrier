//! Everyday features through the whole app: Apple II keys and copy and
//! paste, the bell, Find, session logs, macros, notifications, the cursor,
//! address-book files, board status, the modem speed and art files.

use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::keys::{call, open_and_connect};
use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, click_button, click_item, idle, notifications,
    press, screen_text, set_focused, shows_containing, wait_for,
};
use super::transfers::lrzsz;
use crate::app::App;
use crate::dialogs::script;

/// A key as the keyboard sends it, with modifiers (no text: Ctrl and the
/// arrows make none).
fn key_with(h: &mut Harness<'static, App>, mods: Modifiers, key: Key) {
    for pressed in [true, false] {
        h.event(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: mods,
        });
    }
    h.run_steps(2);
}

/// The text the app put on the clipboard in the last frame, if any.
pub(super) fn copied(h: &Harness<'static, App>) -> Option<String> {
    h.output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
}

pub(super) fn board_with(
    machine: &str,
    greeting: &[u8],
) -> (Scratch, FakeBoard, nightcarrier_book::Config) {
    let s = Scratch::new(machine);
    let board = FakeBoard::start(Behaviour::Answer(greeting.to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", machine)];
    config.paste_char_delay_ms = 0;
    config.paste_line_delay_ms = 0;
    (s, board, config)
}

/// Apple II keys send what an Apple II sends: the arrows $08 $15 $0B $0A,
/// Backspace the left arrow ($08), Delete $7F, Ctrl+letter the control
/// code.
#[test]
fn apple2_keys_send_apple_codes() {
    for machine in ["apple2", "apple2-80"] {
        let (s, board, config) = board_with(machine, b"HELLO APPLE\r");
        s.save(&config);
        let mut h = app(&s.config_path());
        call(&mut h, "Test board", "HELLO APPLE");
        for (mods, key) in [
            (Modifiers::NONE, Key::ArrowLeft),
            (Modifiers::NONE, Key::ArrowRight),
            (Modifiers::NONE, Key::ArrowUp),
            (Modifiers::NONE, Key::ArrowDown),
            (Modifiers::NONE, Key::Backspace),
            (Modifiers::NONE, Key::Delete),
            (Modifiers::NONE, Key::Enter),
            (Modifiers::NONE, Key::Escape),
            (Modifiers::CTRL, Key::A),
            (Modifiers::CTRL, Key::Z),
        ] {
            key_with(&mut h, mods, key);
        }
        let want = [0x08, 0x15, 0x0B, 0x0A, 0x08, 0x7F, 0x0D, 0x1B, 0x01, 0x1A];
        wait_for(&mut h, 2.0, "the keys at the board", |_| {
            board.received().len() >= want.len()
        });
        assert_eq!(board.received(), want, "{machine}");
    }
}

/// Select the screen, Copy as text, then Paste to BBS: the board gets the
/// same text back, with Apple II line ends (CR).
#[test]
fn apple2_copy_then_paste_to_the_board() {
    let (s, board, config) = board_with("apple2", b"HELLO APPLE\rSECOND LINE\r");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "SECOND LINE");
    click(&mut h, "Edit");
    click_item(&mut h, "Select screen");
    click(&mut h, "Edit");
    h.get_by_label_contains("Copy as text").click();
    h.step();
    let mut text = copied(&h);
    if text.is_none() {
        h.step();
        text = copied(&h);
    }
    let text = text.expect("Copy as text puts text on the clipboard");
    assert!(text.contains("HELLO APPLE\nSECOND LINE"), "{text:?}");
    click(&mut h, "Edit");
    click_item(&mut h, "Paste to BBS");
    // The desktop answers the paste request with the clipboard's text.
    h.event(egui::Event::Paste(text));
    wait_for(&mut h, 5.0, "the paste at the board", |h| {
        h.state().paste.is_none() && !board.received().is_empty()
    });
    let got = String::from_utf8_lossy(&board.received()).into_owned();
    assert!(got.starts_with("HELLO APPLE\rSECOND LINE"), "{got:?}");
    assert!(
        !got.contains('\n'),
        "Apple II line ends are CR only: {got:?}"
    );
}

/// The bell flashes the screen and, in the background, asks the taskbar
/// for attention; Off in Settings stops both.
#[test]
fn the_bell_flashes_and_asks_for_attention_until_turned_off() {
    let (s, board, config) = board_with("ansi", b"Ready.");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    set_focused(&mut h, false);
    board.send(b"\x07");
    let mut attention = false;
    let mut flashed = false;
    wait_for(&mut h, 3.0, "the bell", |h| {
        attention |= h.output().viewport_output.values().any(|v| {
            v.commands
                .iter()
                .any(|c| matches!(c, egui::ViewportCommand::RequestUserAttention(_)))
        });
        flashed |= h
            .state()
            .bell_flash_until
            .is_some_and(|t| Instant::now() < t);
        h.state().bells == 1 && attention && flashed
    });

    set_focused(&mut h, true);
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Off").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Off");
    assert_eq!(h.state().config.bell, "off");
    h.state_mut().windows.show_settings = false;
    h.state_mut().bell_flash_until = None;
    set_focused(&mut h, false);
    board.send(b"\x07");
    let mut asked = false;
    wait_for(&mut h, 3.0, "the second bell", |h| {
        asked |= h.output().viewport_output.values().any(|v| {
            v.commands
                .iter()
                .any(|c| matches!(c, egui::ViewportCommand::RequestUserAttention(_)))
        });
        assert!(
            h.state().bell_flash_until.is_none(),
            "flashed with the bell off"
        );
        h.state().bells == 2
    });
    idle(&mut h, 0.3);
    assert!(!asked, "asked for attention with the bell off");
}

/// The bell beeps once for a burst of bells, and not at all when its
/// sound, or the bell, is off (TERM-28).
#[test]
fn the_bell_beeps_once_a_burst_until_turned_off() {
    let (s, board, config) = board_with("ansi", b"Ready.");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    let beeps = |h: &Harness<'static, App>| h.state().audio.played.len();
    let mut rung = 0;
    let mut ring = |h: &mut Harness<'static, App>| {
        rung += 1;
        board.send(b"\x07\x07\x07");
        wait_for(h, 3.0, "the bell", |h| h.state().bells >= rung);
        rung = h.state().bells;
    };
    ring(&mut h);
    ring(&mut h);
    assert_eq!(beeps(&h), 1, "a burst is one beep");
    assert_eq!(
        h.state().audio.played[0],
        (
            nightcarrier_sound::Channel::Bell,
            nightcarrier_sound::bell()
        )
    );
    idle(&mut h, 0.5);
    ring(&mut h);
    assert_eq!(beeps(&h), 2, "a later bell beeps again");

    // Showing the session again doesn't ring its old bells.
    let bells = h.state().bells;
    h.state_mut().rerender_active();
    idle(&mut h, 0.5);
    assert_eq!((h.state().bells, beeps(&h)), (bells, 2));

    // Its sound off: it only flashes.
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Beep when the board rings it")
        .scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Beep when the board rings it");
    let saved = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    assert!(!saved.bell_sound);
    click(&mut h, "Test");
    assert_eq!(beeps(&h), 3, "Test plays whatever the bell does");
    h.state_mut().windows.show_settings = false;
    h.state_mut().bell_flash_until = None;
    idle(&mut h, 0.5);
    ring(&mut h);
    assert!(h.state().bell_flash_until.is_some());
    assert_eq!(beeps(&h), 3);

    // The bell off: nothing, though its sound is on.
    h.state_mut().config.bell_sound = true;
    h.state_mut().config.bell = "off".into();
    idle(&mut h, 0.5);
    ring(&mut h);
    assert_eq!(beeps(&h), 3);
}

/// ANSI music (MACH-21): a tune plays after the one before it and isn't
/// shown; the status bar, hanging up and Settings each stop it.
#[test]
fn ansi_music_plays_until_stopped() {
    use nightcarrier_sound::{Channel, length};
    let (s, board, config) = board_with("ansi", b"Ready.");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    let played = |h: &Harness<'static, App>| h.state().audio.played.len();
    let playing = |h: &Harness<'static, App>| h.state().audio.playing(Channel::Music);
    assert!(!playing(&h) && h.query_by_label("♪ Stop music").is_none());

    // One tune in two strings: the second keeps the first's tempo.
    board.send(b"\x1b[MFT60O2L1A\x0eOne\x1b[|AA\x0eTwo");
    wait_for(&mut h, 3.0, "the tune", |h| played(h) == 2);
    assert!(screen_text(h.state()).contains("OneTwo"));
    let lengths: Vec<f32> = h
        .state()
        .audio
        .played
        .iter()
        .map(|(c, steps)| {
            assert_eq!(*c, Channel::Music);
            length(steps)
        })
        .collect();
    assert_eq!(lengths, [4.0, 8.0]);
    let left = h.state().audio.left(Channel::Music);
    assert!((10.0..=12.0).contains(&left), "{left}");

    // Showing the session again doesn't play it again.
    h.state_mut().rerender_active();
    h.run_steps(3);
    assert_eq!(played(&h), 2);

    click(&mut h, "♪ Stop music");
    assert!(!playing(&h) && h.query_by_label("♪ Stop music").is_none());

    // A flood plays five minutes at most.
    board.send(&b"\x1b[|T32L1CCCCCCCCCC\x0e".repeat(20));
    wait_for(&mut h, 3.0, "the flood", |h| {
        h.state().audio.left(Channel::Music) > 290.0
    });
    idle(&mut h, 0.3);
    assert!(h.state().audio.left(Channel::Music) <= 300.0);

    // Turned off in Settings: it stops, and later tunes are only hidden.
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Play the tunes boards send").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Play the tunes boards send");
    assert!(!playing(&h));
    h.state_mut().windows.show_settings = false;
    let before = played(&h);
    board.send(b"\x1b[MFCDE\x0eThree");
    wait_for(&mut h, 3.0, "the text after", |h| {
        screen_text(h.state()).contains("Three")
    });
    assert!(!screen_text(h.state()).contains("FCDE"));
    assert_eq!(played(&h), before);

    // Hanging up stops a tune; a board that hangs up plays its goodbye.
    h.state_mut().config.ansi_music = true;
    board.send(b"\x1b[|L1AAAA\x0e");
    wait_for(&mut h, 3.0, "another tune", playing);
    h.state_mut().hang_up();
    assert!(!playing(&h));
}

/// Sound that failed stopped the queue: nothing is left to wait for, and
/// the next bell doesn't bring the old tune's button back.
#[test]
fn a_sound_failure_forgets_what_was_waiting() {
    use nightcarrier_sound::Channel;
    let (s, _board, config) = board_with("ansi", b"Ready.");
    s.save(&config);
    let mut h = app(&s.config_path());
    let audio = &mut h.state_mut().audio;
    let note = nightcarrier_sound::bell();
    audio.play(Channel::Music, vec![note.clone(); 500].concat());
    assert!(audio.left(Channel::Music) > 10.0);
    audio.fail("the server went away");
    assert_eq!(audio.left(Channel::Music), 0.0);
    audio.play(Channel::Bell, note);
    assert!(!audio.playing(Channel::Music));
    assert_eq!(audio.left(Channel::Music), 0.0);
}

/// Text held after a second `CSI M` waits its own half second, even when
/// it's as long as what the first one held.
#[test]
fn each_possible_tune_waits_its_own_time() {
    let (s, board, config) = board_with("ansi", b"Ready.");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    board.send(b"\x1b[=2M\x1b[M");
    wait_for(&mut h, 3.0, "the first", |h| {
        h.state().machine.held().is_some()
    });
    h.step();
    // As if the first had waited nearly its whole time.
    let long_ago = std::time::Instant::now() - std::time::Duration::from_millis(400);
    h.state_mut().held.1 = long_ago;
    board.send(b"FC\x0eNext\x1b[M");
    wait_for(&mut h, 3.0, "the second", |h| {
        screen_text(h.state()).contains("Next")
    });
    assert!(
        h.state().held.1 > long_ago,
        "the second took the first's time"
    );
}

/// Modem sounds (CONN-14): off to start with; turned on, a call dials
/// and then shakes hands, or is busy, or rings until it's given up.
#[test]
fn a_call_sounds_like_a_modem_when_asked() {
    use nightcarrier_sound::{Channel, modem};
    let (s, board, mut config) = board_with("ansi", b"Ready.");
    let mut refused = config.address_book[0].clone();
    refused.name = "Refused".into();
    refused.port = FakeBoard::closed_port();
    // An SSH board that answers but never says hello: it just rings.
    let silent = FakeBoard::start(Behaviour::Answer(Vec::new()));
    let mut ssh = silent.entry("Silent", "ansi");
    ssh.set_protocol(nightcarrier_book::Protocol::Ssh);
    let number = |e: &nightcarrier_book::Entry| modem::dial(&modem::number(&e.address, e.port));
    let dials = [
        number(&config.address_book[0]),
        number(&refused),
        number(&ssh),
    ];
    config.address_book.extend([refused, ssh]);
    s.save(&config);
    let mut h = app(&s.config_path());
    let heard = |h: &mut Harness<'static, App>| {
        let all = std::mem::take(&mut h.state_mut().audio.played);
        all.into_iter()
            .map(|(channel, steps)| {
                assert_eq!(channel, Channel::Modem);
                steps
            })
            .collect::<Vec<_>>()
    };
    call(&mut h, "Test board", "Ready.");
    assert!(heard(&mut h).is_empty(), "silent unless asked");

    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Sound like a modem").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Sound like a modem");
    h.state_mut().windows.show_settings = false;
    let boards = h.state().config.address_book.clone();
    let connect = |h: &mut Harness<'static, App>, i: usize| {
        let ctx = h.ctx.clone();
        h.state_mut().connect(&ctx, boards[i].clone());
    };

    // Through at once: the number, then the handshake after it.
    connect(&mut h, 0);
    wait_for(&mut h, 3.0, "the board", |h| h.state().is_connected());
    h.run_steps(2);
    assert_eq!(heard(&mut h), [dials[0].clone(), modem::handshake()]);
    let both = nightcarrier_sound::length(&dials[0]) + 1.0;
    assert!(h.state().audio.left(Channel::Modem) > both);
    h.state_mut().hang_up();
    assert!(!h.state().audio.playing(Channel::Modem));

    connect(&mut h, 1);
    wait_for(&mut h, 3.0, "no answer", |h| h.state().session.is_none());
    h.run_steps(2);
    assert_eq!(heard(&mut h), [dials[1].clone(), modem::busy()]);

    connect(&mut h, 2);
    idle(&mut h, 3.0);
    assert_eq!(heard(&mut h), [dials[2].clone(), modem::ring()]);
    h.state_mut().hang_up();
    h.run_steps(3);
    assert!(!h.state().audio.playing(Channel::Modem));
    assert!(heard(&mut h).is_empty(), "given up: no busy signal");
    drop(board);
}

/// `CSI M` with no tune after it still deletes its line, soon.
#[test]
fn a_delete_line_waits_only_a_moment() {
    let (s, board, config) = board_with("ansi", b"One\r\nTwo\r\nThree");
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Three");
    board.send(b"\x1b[2;1H\x1b[M");
    wait_for(&mut h, 3.0, "the line to go", |h| {
        !screen_text(h.state()).contains("Two")
    });
    // Text that could be music shows too.
    board.send(b"\x1b[MCABBAGE");
    wait_for(&mut h, 3.0, "the text", |h| {
        screen_text(h.state()).contains("CABBAGE")
    });
    assert!(h.state().audio.played.is_empty());
}

/// The volume slider is saved when the drag ends, and applies while it
/// moves (TERM-28).
#[test]
fn the_sound_volume_is_set_and_saved() {
    let s = Scratch::new("volume");
    s.save(&s.config());
    let mut h = app(&s.config_path());
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    let saved = || {
        let c = nightcarrier_book::Config::load(&s.config_path()).unwrap();
        c.sound_volume
    };
    let slider = |h: &Harness<'static, App>| h.get_by_label("Sound volume").rect();
    h.get_by_label("Sound volume").scroll_to_me();
    h.run_steps(2);
    let r = slider(&h);
    h.drag_at(r.center());
    h.run_steps(2);
    h.hover_at(r.left_center());
    h.run_steps(2);
    assert_eq!(h.state().config.sound_volume, 0);
    assert_eq!(saved(), 50, "saved in the middle of the drag");
    h.drop_at(r.left_center());
    h.run_steps(2);
    assert_eq!(saved(), 0);
}

/// Find: Alt+F, type a word from earlier in a long session; Enter walks
/// back through the matches and the view follows; Esc closes the bar and
/// typing goes to the board again.
#[test]
fn find_walks_back_through_the_session() {
    let mut text = Vec::new();
    for i in 0..300 {
        if i == 20 || i == 150 {
            text.extend_from_slice(format!("line {i} has the NEEDLE in it\r\n").as_bytes());
        } else {
            text.extend_from_slice(format!("line {i}\r\n").as_bytes());
        }
    }
    text.extend_from_slice(b"THE END");
    let (s, board, config) = board_with("ansi", &text);
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "THE END");
    press(&mut h, Modifiers::ALT, Key::F);
    h.run_steps(2);
    assert_eq!(
        h.state().windows.find.as_ref().map(|f| f.query.as_str()),
        Some(""),
        "Alt+F opens an empty find bar"
    );
    super::support::field(&h, "Text in the scrollback").type_text("NEEDLE");
    h.run_steps(2);
    let row = |h: &Harness<'static, App>| h.state().selection.map(|s| s.ordered().0.row);
    let line = |h: &Harness<'static, App>, row: usize| {
        let r = h.state().screen.row(row).unwrap().clone();
        let text = h
            .state()
            .machine
            .export(&[r], nightcarrier_core::ExportFormat::Text);
        String::from_utf8_lossy(&text).into_owned()
    };
    // Typing finds the newest match; Enter walks back to older ones and
    // then wraps round to the newest again.
    let newest = row(&h).expect("a match as you type");
    assert!(
        line(&h, newest).contains("line 150"),
        "{:?}",
        line(&h, newest)
    );
    key_with(&mut h, Modifiers::NONE, Key::Enter);
    let older = row(&h).expect("a match");
    assert!(line(&h, older).contains("line 20"), "{:?}", line(&h, older));
    key_with(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(row(&h), Some(newest), "wraps round");
    assert_eq!(h.state().windows.find.as_ref().unwrap().summary(), "2 of 2");
    key_with(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().windows.find.is_none(), "Esc closes the bar");
    idle(&mut h, 0.2);
    assert_eq!(
        board.received(),
        b"",
        "nothing typed in the bar reached the board"
    );
    super::support::type_key(&mut h, Key::X, "x");
    wait_for(&mut h, 2.0, "typing at the board", |_| {
        board.received() == b"x"
    });
}

/// Session logs: with logging on, a call is saved to a file; the status
/// bar names it; Buffer → Load… and Replay play it back.
#[test]
fn a_session_log_replays() {
    let (s, _board, mut config) = board_with("ansi", b"SESSION TEXT 12345\r\n");
    let logs = s.dir.join("logs");
    config.log_sessions = true;
    config.log_dir = Some(logs.clone());
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "SESSION TEXT 12345");
    press(&mut h, Modifiers::ALT, Key::H);
    wait_for(&mut h, 2.0, "the hang-up", |h| h.state().session.is_none());
    assert!(
        h.state().status.contains("Log saved"),
        "{}",
        h.state().status
    );
    let log = std::fs::read_dir(&logs)
        .unwrap()
        .next()
        .expect("a log file")
        .unwrap()
        .path();
    assert!(h.state().status.contains(&log.display().to_string()));
    assert_eq!(std::fs::read(&log).unwrap(), b"SESSION TEXT 12345\r\n");

    h.state_mut().reset_screen();
    h.run_steps(2);
    script::answer(vec![log]);
    click(&mut h, "Buffer");
    click(&mut h, "Load…");
    h.run_steps(2);
    click(&mut h, "Buffer");
    click(&mut h, "Replay (simulated)");
    wait_for(&mut h, 5.0, "the replay", |h| {
        screen_text(h.state()).contains("SESSION TEXT 12345")
    });
}

/// Alt+1 types macro 1 on the board.
#[test]
fn alt_1_types_macro_one() {
    let (s, board, mut config) = board_with("ansi", b"Login:");
    config.macros = vec!["nightowl\n".into()];
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Login:");
    press(&mut h, Modifiers::ALT, Key::Num1);
    wait_for(&mut h, 3.0, "the macro at the board", |_| {
        board.received().len() >= 9
    });
    assert_eq!(board.received(), b"nightowl\r");
}

/// In the background, a word from Settings → Notifications and a finished
/// download each show a desktop notification; in front, they don't.
#[test]
fn notifications_for_words_and_downloads() {
    let Some(sz) = lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let s = Scratch::new("notify");
    let files = s.dir.join("board");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("NEWS.TXT"), b"fresh news").unwrap();
    // The board pages the caller, then starts a ZMODEM download.
    let words = FakeBoard::start(Behaviour::Answer(b"Welcome\r\n".to_vec()));
    let download = FakeBoard::start(Behaviour::Program(sz, vec!["NEWS.TXT".into()], files));
    let mut config = s.config();
    config.notify_words = "page, chat".into();
    config.address_book = vec![
        words.entry("Words board", "ansi"),
        download.entry("Files board", "ansi"),
    ];
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Words board", "Welcome");
    // In front: counted, not shown.
    words.send(b"The sysop wants to chat\r\n");
    wait_for(&mut h, 3.0, "the word", |h| h.state().words_seen == 1);
    assert!(notifications().is_empty(), "{:?}", notifications());
    set_focused(&mut h, false);
    words.send(b"SYSOP PAGE: are you there?\r\n");
    wait_for(&mut h, 3.0, "the page notification", |_| {
        notifications()
            .iter()
            .any(|(t, _)| t.contains("\"page\" on Words board"))
    });
    set_focused(&mut h, true);
    press(&mut h, Modifiers::ALT, Key::H);
    open_and_connect(&mut h, "Files board");
    set_focused(&mut h, false);
    wait_for(&mut h, 15.0, "the download notification", |_| {
        notifications()
            .iter()
            .any(|(t, _)| t == "Download finished")
    });
}

/// The cursor blinks on every machine, stays on while the board is
/// drawing, and stays on when Blinking is off.
#[test]
fn the_cursor_blinks_on_every_machine() {
    let s = Scratch::new("cursor");
    let mut h = app(&s.config_path());
    let watch_for_off = |h: &mut Harness<'static, App>, secs: f32| {
        let (mut frames, mut off) = (0, 0);
        let end = Instant::now() + Duration::from_secs_f32(secs);
        // 25 frames at least: a slow CI machine draws fewer a second.
        while Instant::now() < end || frames < 25 {
            h.step();
            frames += 1;
            off += usize::from(!h.state().cursor_drawn);
            std::thread::sleep(Duration::from_millis(20));
        }
        off
    };
    for (id, _) in crate::machines::AVAILABLE {
        h.state_mut().switch_machine(id);
        h.state_mut().reset_screen();
        h.state_mut().cursor_activity = Instant::now();
        for (on, what) in [(true, "on"), (false, "off"), (true, "on again")] {
            wait_for(&mut h, 10.0, &format!("{id}: cursor {what}"), |h| {
                h.state().cursor_drawn == on
            });
        }
    }
    // While the board draws, it stays on: each output starts the blink
    // again. A frame counts only if it was drawn within a blink of the
    // output, since a busy CI machine can pause for longer than that.
    let (s2, board, config) = board_with("ansi", b"Hello");
    s2.save(&config);
    let mut h = app(&s2.config_path());
    call(&mut h, "Test board", "Hello");
    let (mut drawn, end) = (0, Instant::now() + Duration::from_secs(30));
    while drawn < 15 {
        assert!(Instant::now() < end, "only {drawn} frames in time");
        std::thread::sleep(Duration::from_millis(50));
        let before = h.state().cursor_activity;
        board.send(b".");
        wait_for(&mut h, 10.0, "output to restart the blink", |h| {
            h.state().cursor_activity > before
        });
        h.step();
        let on = h.state().cursor_drawn;
        if h.state().cursor_activity.elapsed() < crate::app::CURSOR_BLINK {
            assert!(on, "the cursor went off while drawing");
            drawn += 1;
        }
    }
    // Blinking off: always on.
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Blinking").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Blinking");
    assert!(!h.state().config.cursor_blink);
    h.state_mut().windows.show_settings = false;
    let off = watch_for_off(&mut h, 1.2);
    assert_eq!(off, 0, "the cursor blinked with Blinking off");
}

/// Export in the address book offers one entry, a machine's entries and
/// the whole book; the save dialog suggests `.ccgbbs` for a C64 entry and
/// `.ncbook` otherwise. The whole book, imported into a fresh setup,
/// keeps screenshots, colours and SSH users.
#[test]
fn address_book_files_round_trip() {
    let s = Scratch::new("export");
    let mut config = s.config();
    let mut c64 = nightcarrier_book::Entry::new("Commodore board", "c64.example.org", 6400);
    c64.background = 6;
    c64.foreground = 14;
    c64.screenshot = "data:,screen-bytes".into();
    let mut ssh = nightcarrier_book::Entry::new("SSH board", "ssh.example.org", 22);
    ssh.machine = "ansi".into();
    ssh.set_protocol(nightcarrier_book::Protocol::Ssh);
    ssh.ssh_user = "bbs".into();
    ssh.notes = "Handle NIGHTOWL".into();
    config.address_book = vec![c64.clone(), ssh.clone()];
    s.save(&config);
    let mut h = app(&s.config_path());
    press(&mut h, Modifiers::ALT, Key::D);
    for (name, ext) in [("Commodore board", "ccgbbs"), ("SSH board", "ncbook")] {
        click_button(&mut h, name);
        click(&mut h, "Export…");
        assert!(shows_containing(&h, "This entry…"));
        assert!(shows_containing(&h, "The whole address book…"));
        assert!(shows_containing(&h, "entries…"), "a machine's entries");
        click(&mut h, "This entry…");
        let seen = script::seen();
        let dialog = seen.last().unwrap();
        let name = dialog.name.clone().unwrap();
        assert!(name.ends_with(&format!(".{ext}")), "{name}");
        assert_eq!(
            dialog.extensions.first(),
            Some(&vec![ext.to_string()]),
            "{}",
            dialog.title
        );
    }
    let file = s.dir.join("whole.ncbook");
    script::answer(vec![file.clone()]);
    click(&mut h, "Export…");
    click(&mut h, "The whole address book…");
    assert!(file.is_file(), "{}", h.state().status);

    let fresh = Scratch::new("import");
    fresh.save(&fresh.config());
    let mut h = app(&fresh.config_path());
    press(&mut h, Modifiers::ALT, Key::D);
    script::answer(vec![file]);
    click(&mut h, "Import file…");
    h.run_steps(3);
    let book = &h.state().config.address_book;
    let got_c64 = book
        .iter()
        .find(|e| e.name == "Commodore board")
        .expect("C64 entry");
    let got_ssh = book
        .iter()
        .find(|e| e.name == "SSH board")
        .expect("SSH entry");
    assert_eq!(
        (
            got_c64.background,
            got_c64.foreground,
            got_c64.screenshot.as_str()
        ),
        (6, 14, "data:,screen-bytes")
    );
    assert!(got_ssh.ssh);
    assert_eq!(got_ssh.ssh_user, "bbs");
    assert_eq!(got_ssh.notes, "Handle NIGHTOWL");
}

/// Check all: boards that are up show as answering, others as not; and
/// a call updates the board's last-called time.
#[test]
fn check_boards_and_last_called() {
    let s = Scratch::new("check");
    let up = FakeBoard::start(Behaviour::Answer(b"UP".to_vec()));
    let mut config = s.config();
    config.address_book = vec![
        up.entry("Up board", "ansi"),
        nightcarrier_book::Entry::new("Down board", "127.0.0.1", FakeBoard::closed_port()),
    ];
    s.save(&config);
    let mut h = app(&s.config_path());
    press(&mut h, Modifiers::ALT, Key::D);
    click(&mut h, "Check all");
    wait_for(&mut h, 10.0, "the checks", |h| !h.state().probe.busy());
    let book = h.state().config.address_book.clone();
    let status = |i: usize| h.state().status_text(&book[i]).map(|(_, t)| t);
    assert!(
        status(0).is_some_and(|t| t.starts_with("Answers")),
        "{:?}",
        status(0)
    );
    assert!(
        status(1).is_some_and(|t| t.starts_with("No answer")),
        "{:?}",
        status(1)
    );
    assert!(
        h.state().config.last_called.is_empty(),
        "a check isn't a call"
    );

    click_button(&mut h, "Up board");
    h.get_all_by_label("Connect").next().unwrap().click();
    wait_for(&mut h, 5.0, "the call", |h| h.state().is_connected());
    let saved = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    assert!(saved.last_called(&book[0].address, book[0].port).is_some());
}

/// BOOK-18: the status bar's online timer runs during a call, and each
/// board counts its calls and their time: hung up by you, by the board, or
/// cut short by quitting. The address book's details show them.
#[test]
fn online_timer_and_call_statistics() {
    let s = Scratch::new("callstats");
    let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
    let busy = FakeBoard::start(Behaviour::BusyAfter(
        Duration::from_millis(100),
        b"BUSY".to_vec(),
    ));
    let mut config = s.config();
    config.address_book = vec![
        board.entry("Timed board", "ansi"),
        busy.entry("Busy board", "ansi"),
    ];
    s.save(&config);
    let entry = config.address_book[0].clone();
    let saved = || {
        nightcarrier_book::Config::load(&s.config_path())
            .unwrap()
            .call_stats(&entry.address, entry.port)
    };
    let mut h = app(&s.config_path());
    let backdate = |h: &mut Harness<'static, App>, secs: u64| {
        h.state_mut().session.as_mut().unwrap().ahead = Duration::from_secs(secs);
        h.run_steps(2);
    };
    assert!(!shows_containing(&h, "Online"), "no timer off line");

    // Hung up by you, two minutes in.
    let ctx = h.ctx.clone();
    h.state_mut().connect(&ctx, entry.clone());
    wait_for(&mut h, 5.0, "the call", |h| h.state().is_connected());
    h.run_steps(2);
    assert!(shows_containing(&h, "Online 0:0"));
    backdate(&mut h, 125);
    assert!(shows_containing(&h, "Online 2:05"));
    press(&mut h, Modifiers::ALT, Key::H);
    h.run_steps(2);
    assert!(!shows_containing(&h, "Online"));
    let stats = saved().expect("saved statistics");
    assert_eq!(stats.calls, 1);
    assert!((125..130).contains(&stats.seconds), "{stats:?}");

    // Hung up by the board: counted for that board, not this one.
    let busy_entry = config.address_book[1].clone();
    let ctx = h.ctx.clone();
    h.state_mut().connect(&ctx, busy_entry.clone());
    wait_for(&mut h, 5.0, "the board to hang up", |h| {
        h.state().session.is_none()
    });
    let all = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    let b = all
        .call_stats(&busy_entry.address, busy_entry.port)
        .unwrap();
    assert_eq!((b.calls, b.seconds), (1, 0));
    assert_eq!(saved(), Some(stats), "the other board is unchanged");

    // Quitting ten minutes into a call keeps its time.
    let ctx = h.ctx.clone();
    h.state_mut().connect(&ctx, entry.clone());
    wait_for(&mut h, 5.0, "the call", |h| h.state().is_connected());
    backdate(&mut h, 600);
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.run_steps(1);
    let after = saved().unwrap();
    assert_eq!(after.calls, 2);
    assert!(after.seconds >= stats.seconds + 600, "{after:?}");

    // The address book shows them.
    press(&mut h, Modifiers::ALT, Key::D);
    click_button(&mut h, "Timed board");
    h.run_steps(2);
    assert!(shows_containing(&h, "2 calls, 12 minutes in all"));
}

/// BOOK-19: hanging up after a real call on a board with no preview
/// offers the screen as its preview, once per board; a short call, a
/// board that hangs up and a board with a preview aren't asked.
#[test]
fn hanging_up_offers_the_screen_as_the_preview() {
    let s = Scratch::new("previewoffer");
    let one = FakeBoard::start(Behaviour::Answer(b"MAIN MENU".to_vec()));
    let two = FakeBoard::start(Behaviour::Answer(b"WELCOME".to_vec()));
    let busy = FakeBoard::start(Behaviour::BusyAfter(
        Duration::from_millis(100),
        b"BUSY".to_vec(),
    ));
    let mut config = s.config();
    config.address_book = vec![
        one.entry("Board one", "ansi"),
        two.entry("Board two", "ansi"),
        busy.entry("Busy board", "ansi"),
    ];
    s.save(&config);
    let book = config.address_book.clone();
    let mut h = app(&s.config_path());
    // Call, show the screen, and hang up `secs` into the call.
    let call_and_hang_up = |h: &mut Harness<'static, App>, i: usize, secs: u64| {
        let ctx = h.ctx.clone();
        h.state_mut().connect(&ctx, book[i].clone());
        wait_for(h, 5.0, "the greeting", |h| h.state().rx > 0);
        h.run_steps(2);
        h.state_mut().session.as_mut().unwrap().ahead = Duration::from_secs(secs);
        press(h, Modifiers::ALT, Key::H);
        h.run_steps(2);
    };
    let saved = || nightcarrier_book::Config::load(&s.config_path()).unwrap();

    call_and_hang_up(&mut h, 0, 3);
    assert!(
        !shows_containing(&h, "preview in the address book"),
        "a 3-second call isn't offered"
    );

    call_and_hang_up(&mut h, 0, 30);
    assert!(shows_containing(&h, "as Board one's preview"));
    click(&mut h, "Use it");
    let c = saved();
    let shot = c.address_book[0].screenshot_bytes().unwrap();
    assert!(
        shot.windows(9).any(|w| w == b"MAIN MENU"),
        "the screen became the preview"
    );
    assert!(!shows_containing(&h, "preview in the address book"));

    // Asked once: No thanks is remembered too.
    call_and_hang_up(&mut h, 1, 30);
    click(&mut h, "No thanks");
    assert!(saved().address_book[1].screenshot.is_empty());
    call_and_hang_up(&mut h, 1, 30);
    assert!(
        !shows_containing(&h, "preview in the address book"),
        "Board two was asked already"
    );
    call_and_hang_up(&mut h, 0, 30);
    assert!(
        !shows_containing(&h, "preview in the address book"),
        "Board one has a preview now"
    );

    // The board hanging up isn't you ending the call.
    let ctx = h.ctx.clone();
    h.state_mut().connect(&ctx, book[2].clone());
    wait_for(&mut h, 5.0, "the board to hang up", |h| {
        h.state().session.is_none()
    });
    h.run_steps(2);
    assert!(!shows_containing(&h, "preview in the address book"));
    assert_eq!(saved().preview_asked.len(), 2);
}

/// Modem speed 2400: text draws in at about 240 characters a second, and
/// a download still runs at full speed.
#[test]
fn modem_speed_paces_text_but_not_downloads() {
    let Some(sz) = lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let text: Vec<u8> = std::iter::repeat_n(b'*', 480).chain(*b"DONE").collect();
    let (s, _board, mut config) = board_with("ansi", &text);
    let files = s.dir.join("board");
    std::fs::create_dir_all(&files).unwrap();
    let data: Vec<u8> = (0..60_000u32).map(|i| (i * 13) as u8).collect();
    std::fs::write(files.join("BIG.BIN"), &data).unwrap();
    let download = FakeBoard::start(Behaviour::Program(sz, vec!["BIG.BIN".into()], files));
    config.baud = 2400;
    config
        .address_book
        .push(download.entry("Files board", "ansi"));
    s.save(&config);
    let mut h = app(&s.config_path());
    let start = Instant::now();
    call(&mut h, "Test board", "DONE");
    let took = start.elapsed();
    // 484 characters at 240 a second: two seconds (allow some slack).
    assert!(
        took >= Duration::from_millis(1700) && took < Duration::from_secs(4),
        "{took:?}"
    );
    press(&mut h, Modifiers::ALT, Key::H);
    let start = Instant::now();
    open_and_connect(&mut h, "Files board");
    let got = s.dir.join("downloads").join("BIG.BIN");
    wait_for(&mut h, 20.0, "the download", |h| {
        h.state().transfer.is_none() && std::fs::read(&got).is_ok_and(|g| g.len() == data.len())
    });
    // At 2400 baud 60 KB would take over four minutes.
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

/// SAUCE: the 128-byte record at the end of an art file, after a ^Z.
fn sauce(title: &str, author: &str, group: &str) -> Vec<u8> {
    let mut r = Vec::new();
    r.extend_from_slice(b"SAUCE00");
    let field = |s: &str, n: usize| {
        let mut f = s.as_bytes().to_vec();
        f.resize(n, b' ');
        f
    };
    r.extend(field(title, 35));
    r.extend(field(author, 20));
    r.extend(field(group, 20));
    r.extend_from_slice(b"20261213");
    r.extend_from_slice(&0u32.to_le_bytes()); // file size (unused here)
    r.push(1); // data type: character
    r.push(1); // file type: ANSi
    r.extend_from_slice(&80u16.to_le_bytes());
    r.extend_from_slice(&25u16.to_le_bytes());
    r.extend_from_slice(&[0, 0, 0, 0]); // tinfo3, tinfo4
    r.push(0); // comments
    r.push(0); // flags
    r.extend(field("IBM VGA", 22));
    assert_eq!(r.len(), 128);
    r
}

/// Terminal → Open art file…: an `.ans` with SAUCE, a C64 `.seq`, a
/// Viewdata `.vdt` and a Minitel one each show on the right machine; the Art window shows
/// the SAUCE details.
#[test]
fn art_files_open_on_the_right_machine() {
    let s = Scratch::new("art");
    let ans = s.dir.join("logo.ans");
    let mut bytes = b"\x1b[1;33mNIGHT ART\x1b[0m\r\n".to_vec();
    bytes.push(0x1A);
    bytes.extend(sauce("Night Logo", "Artist Name", "Test Group"));
    std::fs::write(&ans, bytes).unwrap();
    let seq = s.dir.join("pic.seq");
    std::fs::write(&seq, b"\x93\x05PETSCII ART\r").unwrap();
    let vdt = s.dir.join("page.vdt");
    std::fs::write(&vdt, b"\x0cVIEWDATA PAGE\r\n").unwrap();
    let minitel = s.dir.join("service.vdt");
    std::fs::write(&minitel, b"\x0c\x1fCAPAGE T\x19BeL\x19BeTEL").unwrap();
    s.save(&s.config());
    let mut h = app(&s.config_path());
    for (path, machine, text) in [
        (&ans, "ansi", "NIGHT ART"),
        (&seq, "c64", "petscii art"),
        (&vdt, "viewdata", "VIEWDATA PAGE"),
        (&minitel, "minitel", "PAGE TéLéTEL"),
    ] {
        script::answer(vec![path.clone()]);
        click(&mut h, "Terminal");
        click(&mut h, "Open art file…");
        h.run_steps(3);
        assert_eq!(h.state().machine_id, machine, "{}", path.display());
        let shown = screen_text(h.state());
        assert!(
            shown.to_lowercase().contains(&text.to_lowercase()),
            "{}: {shown}",
            path.display()
        );
    }
    // The .ans's SAUCE details.
    script::answer(vec![ans]);
    click(&mut h, "Terminal");
    click(&mut h, "Open art file…");
    h.run_steps(3);
    // In the Art window (the status bar names them too).
    let win = h.get_by_role_and_label(egui::accesskit::Role::Window, "Art: logo.ans");
    let shown: Vec<String> = win
        .query_all_by_role(egui::accesskit::Role::Label)
        .filter_map(|n| n.accesskit_node().value())
        .collect();
    for detail in ["Night Logo", "Artist Name", "Test Group"] {
        assert!(
            shown.iter().any(|v| v == detail),
            "SAUCE {detail}: {shown:?}"
        );
    }
}

/// With a real TOS ROM (`NIGHTCARRIER_TEST_TOS=path`), choosing it in
/// Settings switches the Atari ST's text to the ST's own font.
#[test]
fn atari_st_font_from_a_tos_rom() {
    let Some(tos) = std::env::var_os("NIGHTCARRIER_TEST_TOS") else {
        eprintln!("NIGHTCARRIER_TEST_TOS not set: skipped");
        return;
    };
    let s = Scratch::new("tos");
    s.save(&s.config());
    let mut h = app(&s.config_path());
    h.state_mut().switch_machine("atarist");
    h.run_steps(2);
    let builtin = h.state().machine.font().map(|f| f.data.clone());
    script::answer(vec![tos.clone().into()]);
    let ctx = h.ctx.clone();
    h.state_mut()
        .open_dialog(&ctx, crate::dialogs::Purpose::PickFont("atarist"));
    h.run_steps(3);
    let rom = h.state().machine.font().map(|f| f.data.clone());
    assert!(rom.is_some());
    assert_ne!(rom, builtin, "the ROM's font replaced the built-in one");
    let info = &h.state().font_info;
    assert!(info.builtin.is_none(), "{info:?}");
    assert_eq!(
        info.path.as_deref(),
        Some(std::path::Path::new(&tos)),
        "{info:?}"
    );
}

/// BOOK-16: with the guide's `full_*.txt` beside `syncterm.lst`, the
/// import window says so and a board whose software is C64-only comes in
/// as a C64 board, though the list gives no screen mode.
#[test]
fn bbs_list_import_reads_the_guide_beside_it() {
    let s = Scratch::new("guide");
    s.save(&s.config());
    let list = s.dir.join("syncterm.lst");
    std::fs::write(
        &list,
        "[Particles! BBS]\nAddress=particles.example.org\nPort=6400\nConnectionType=Telnet\n\
         [Plain]\nAddress=plain.example.org\nConnectionType=Telnet\n",
    )
    .unwrap();
    std::fs::write(
        s.dir.join("full_Dec_26.txt"),
        "--------------------------------------------------------------------------\n\
         \x20  PARTICLES! BBS\n\x20  Telnet: particles.example.org:6400\n\
         \x20Software: Centipede 128 BBS   Total Nodes: 1     Login: New\n\
         --------------------------------------------------------------------------\n\
         \x20  PLAIN\n\x20  Telnet: plain.example.org\n\
         \x20Software: Synchronet          Total Nodes: 4\n",
    )
    .unwrap();
    let mut h = app(&s.config_path());
    press(&mut h, Modifiers::ALT, Key::D);
    script::answer(vec![list]);
    click(&mut h, "Import BBS list…");
    h.run_steps(3);
    h.get_by_label_contains("guessed from full_Dec_26.txt");
    click(&mut h, "Tick all shown");
    click(&mut h, "Add 2 boards");
    let book = &h.state().config.address_book;
    let machine = |name: &str| {
        book.iter()
            .find(|e| e.name == name)
            .map(|e| e.machine.clone())
            .unwrap()
    };
    assert_eq!(machine("Particles! BBS"), "c64");
    assert_eq!(machine("Plain"), "ansi");
}

/// The Telnet BBS Guide's current `syncterm.lst`
/// (`NIGHTCARRIER_TEST_BBS_LIST=path`), imported through the app: prints
/// the machine guessed for each kind of board, adds them all and calls a
/// few, going no further than their greeting. On demand only (it calls
/// real boards): `cargo test -p nightcarrier public_bbs_list -- --ignored
/// --nocapture`.
#[test]
#[ignore]
fn public_bbs_list_imports_and_calls() {
    let Some(list) = std::env::var_os("NIGHTCARRIER_TEST_BBS_LIST") else {
        eprintln!("NIGHTCARRIER_TEST_BBS_LIST not set: skipped");
        return;
    };
    let s = Scratch::new("bbslist");
    s.save(&s.config());
    let mut h = app(&s.config_path());
    press(&mut h, Modifiers::ALT, Key::D);
    script::answer(vec![list.into()]);
    click(&mut h, "Import BBS list…");
    h.run_steps(3);
    let rows = &h
        .state()
        .windows
        .import
        .as_ref()
        .expect("the import window")
        .rows;
    let mut by_machine = std::collections::BTreeMap::<String, Vec<String>>::new();
    for r in rows {
        by_machine
            .entry(r.machine.clone())
            .or_default()
            .push(format!("{} ({})", r.board.name, r.board.comment));
    }
    for (m, boards) in &by_machine {
        eprintln!(
            "{m}: {} boards, e.g. {:?}",
            boards.len(),
            &boards[..boards.len().min(6)]
        );
    }
    let blocked = rows.iter().filter(|r| r.blocked.is_some()).count();
    eprintln!("{} boards, {blocked} can't be added", rows.len());
    let before = h.state().config.address_book.len();
    click(&mut h, "Tick all shown");
    let n = h.state().windows.import.as_ref().unwrap().chosen();
    click(&mut h, &format!("Add {n} boards"));
    assert_eq!(h.state().config.address_book.len(), before + n);

    // Call a few well-known, long-running boards from the list.
    let mut answered = 0;
    for name in [
        "Particles! BBS",
        "Level 29",
        "The Rusty MailBox",
        "Black Flag",
        "Xibalba",
    ] {
        let Some(i) = h
            .state()
            .config
            .address_book
            .iter()
            .position(|e| e.name.starts_with(name))
        else {
            eprintln!("{name}: not in this month's list");
            continue;
        };
        let entry = h.state().config.address_book[i].clone();
        let ctx = h.ctx.clone();
        h.state_mut().connect(&ctx, entry.clone());
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end && h.state().rx < 200 && h.state().windows.failure.is_none() {
            h.step();
            std::thread::sleep(Duration::from_millis(20));
        }
        let first = screen_text(h.state())
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim()
            .to_string();
        eprintln!(
            "{} ({}:{} as {}): {} bytes; {:?}",
            entry.name,
            entry.address,
            entry.port,
            entry.machine,
            h.state().rx,
            first
        );
        if h.state().rx > 0 {
            answered += 1;
        }
        h.state_mut().hang_up();
        h.run_steps(2);
    }
    assert!(answered >= 2, "only {answered} boards answered");
}

/// BOOK-17: every starter board in a new address book answers, through
/// the app, and shows readable text on its machine. On demand only (it
/// calls real boards, going no further than their greeting):
/// `cargo test -p nightcarrier starter_boards_answer -- --ignored --nocapture`.
#[test]
#[ignore]
fn starter_boards_answer() {
    let s = Scratch::new("starters");
    let mut config = s.config();
    config.address_book = nightcarrier_book::default_book();
    s.save(&config);
    let mut h = app(&s.config_path());
    let mut silent = Vec::new();
    for entry in nightcarrier_book::default_book() {
        let ctx = h.ctx.clone();
        h.state_mut().connect(&ctx, entry.clone());
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end && h.state().rx < 300 && h.state().windows.failure.is_none() {
            h.step();
            std::thread::sleep(Duration::from_millis(20));
        }
        // Give the greeting a moment to finish drawing.
        for _ in 0..50 {
            h.step();
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = screen_text(h.state());
        let words: Vec<&str> = text
            .split_whitespace()
            .filter(|w| w.len() > 2 && w.chars().all(|c| c.is_ascii_alphabetic()))
            .take(8)
            .collect();
        eprintln!(
            "{} ({} as {}): {} bytes; {:?}",
            entry.name,
            entry.address,
            entry.machine,
            h.state().rx,
            words
        );
        if h.state().rx == 0 {
            silent.push(entry.name.clone());
        }
        h.state_mut().hang_up();
        h.run_steps(2);
    }
    assert!(silent.is_empty(), "no answer from {silent:?}");
}
