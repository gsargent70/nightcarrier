//! SSH through the whole app, against the in-process test board: the
//! host-key question, logins, reconnects and ZMODEM over SSH.

use std::time::Duration;

use eframe::egui::{self, Key, Modifiers};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::keys::open_and_connect;
use super::support::{Scratch, app, click, fill, idle, press, screen_text, shows, wait_for};
use crate::app::App;
use crate::app::ssh_prompt::Prompt;
use crate::ssh::test_board::{Board, start_board};
use nightcarrier_book::{Entry, Protocol};

fn ssh_entry(name: &str, port: u16, user: &str) -> Entry {
    let mut e = Entry::new(name, "127.0.0.1", port);
    e.machine = "ansi".into();
    e.set_protocol(Protocol::Ssh);
    e.ssh_user = user.into();
    e
}

fn asking_host_key(h: &Harness<'static, App>) -> bool {
    matches!(h.state().windows.prompt, Some(Prompt::HostKey { .. }))
}

fn asking_login(h: &Harness<'static, App>) -> bool {
    matches!(h.state().windows.prompt, Some(Prompt::Login { .. }))
}

/// The SSH login window's password field (the second text field).
fn password_field<'h>(h: &'h Harness<'static, App>) -> egui_kittest::Node<'h> {
    let win = h.get_by_role_and_label(Role::Window, "SSH login");
    let mut fields = Vec::new();
    collect_inputs(win, &mut fields);
    fields.into_iter().nth(1).expect("the password field")
}

fn collect_inputs<'h>(node: egui_kittest::Node<'h>, out: &mut Vec<egui_kittest::Node<'h>>) {
    for child in node.children() {
        if child.accesskit_node().role() == Role::TextInput
            || child.accesskit_node().role() == Role::PasswordInput
        {
            out.push(child);
        } else {
            collect_inputs(child, out);
        }
    }
}

/// Type `password` into the login window and press Log in.
fn log_in(h: &mut Harness<'static, App>, password: &str) {
    wait_for(h, 5.0, "the login window", asking_login);
    h.run_steps(2);
    fill(h, password_field, password);
    click(h, "Log in");
}

fn wait_welcome(h: &mut Harness<'static, App>) {
    wait_for(h, 5.0, "the board's welcome", |h| {
        h.state().is_connected() && screen_text(h.state()).contains("WELCOME")
    });
}

fn hang_up(h: &mut Harness<'static, App>) {
    press(h, Modifiers::ALT, Key::H);
    wait_for(h, 3.0, "the hang-up", |h| h.state().session.is_none());
}

/// First call: the New SSH host key window; Trust and connect logs in and
/// the board's screen shows. The second call asks no host-key question.
#[test]
fn a_trusted_host_key_is_asked_once() {
    let s = Scratch::new("sshkey");
    let port = start_board(Board::new(Some("secret")));
    let mut config = s.config();
    config.address_book = vec![ssh_entry("SSH board", port, "sysop")];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "SSH board");
    wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
    h.run_steps(2);
    assert!(shows(&h, "Trust and connect"));
    click(&mut h, "Trust and connect");
    log_in(&mut h, "secret");
    wait_welcome(&mut h);
    let saved = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    assert_eq!(saved.ssh_host_keys.len(), 1, "the key is kept");
    hang_up(&mut h);

    open_and_connect(&mut h, "SSH board");
    wait_for(&mut h, 5.0, "the login (no key question)", |h| {
        assert!(!asking_host_key(h), "asked about the host key again");
        asking_login(h)
    });
    log_in(&mut h, "secret");
    wait_welcome(&mut h);
}

/// A wrong password says so and lets you try again; Cancel hangs up
/// cleanly.
#[test]
fn a_wrong_password_can_be_retried_or_cancelled() {
    let s = Scratch::new("sshpw");
    let port = start_board(Board::new(Some("secret")));
    let mut config = s.config();
    config.address_book = vec![ssh_entry("SSH board", port, "sysop")];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "SSH board");
    wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
    h.run_steps(2);
    click(&mut h, "Trust and connect");
    log_in(&mut h, "wrong");
    wait_for(&mut h, 5.0, "the refusal", |h| {
        matches!(
            h.state().windows.prompt,
            Some(Prompt::Login { failed: true, .. })
        )
    });
    h.run_steps(2);
    assert!(shows(&h, "That user name or password was refused."));
    log_in(&mut h, "secret");
    wait_welcome(&mut h);
    hang_up(&mut h);

    open_and_connect(&mut h, "SSH board");
    wait_for(&mut h, 5.0, "the login", asking_login);
    h.run_steps(2);
    click(&mut h, "Cancel");
    wait_for(&mut h, 3.0, "the call to end", |h| {
        h.state().session.is_none()
    });
    idle(&mut h, 0.3);
    assert!(h.state().windows.prompt.is_none());
    assert!(
        h.state().windows.failure.is_none(),
        "Cancel isn't a failed call: {:?}",
        h.state().windows.failure.as_ref().map(|f| &f.why)
    );
}

/// Cancel on the New SSH host key window hangs up without a failure
/// notice.
#[test]
fn not_trusting_the_host_key_just_hangs_up() {
    let s = Scratch::new("sshnokey");
    let port = start_board(Board::new(None));
    let mut config = s.config();
    config.address_book = vec![ssh_entry("Open SSH board", port, "bbs")];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Open SSH board");
    wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
    h.run_steps(2);
    click(&mut h, "Cancel");
    wait_for(&mut h, 3.0, "the call to end", |h| {
        h.state().session.is_none()
    });
    idle(&mut h, 0.3);
    assert!(h.state().windows.failure.is_none(), "no failure notice");
    assert!(
        h.state().config.ssh_host_keys.is_empty(),
        "the key isn't kept"
    );
}

/// A board that takes any SSH user (such as `bbs`) and asks for the login
/// itself: no password window, straight to the board.
#[test]
fn a_board_that_logs_in_itself_needs_no_password() {
    let s = Scratch::new("sshbbs");
    let port = start_board(Board::new(None));
    let mut config = s.config();
    config.address_book = vec![ssh_entry("Open SSH board", port, "bbs")];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Open SSH board");
    wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
    h.run_steps(2);
    click(&mut h, "Trust and connect");
    wait_welcome(&mut h);
    assert!(h.state().windows.prompt.is_none());
}

/// Hang up and call again several times: each call gets through.
#[test]
fn ssh_reconnects_again_and_again() {
    let s = Scratch::new("sshagain");
    let port = start_board(Board::new(None));
    let mut config = s.config();
    config.address_book = vec![ssh_entry("Open SSH board", port, "bbs")];
    s.save(&config);
    let mut h = app(&s.config_path());
    for round in 0..5 {
        open_and_connect(&mut h, "Open SSH board");
        if round == 0 {
            wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
            h.run_steps(2);
            click(&mut h, "Trust and connect");
        }
        wait_welcome(&mut h);
        // Typing still works on each call (the board echoes in brackets).
        h.event(egui::Event::Text("z".into()));
        h.run_steps(2);
        wait_for(&mut h, 3.0, "the echo", |h| {
            screen_text(h.state()).contains("[z]")
        });
        hang_up(&mut h);
    }
}

/// An idle SSH session stays up for ten minutes. Slow, so only on demand:
/// `cargo test -p nightcarrier ssh_idle -- --ignored`.
#[test]
#[ignore]
fn ssh_idle_ten_minutes() {
    let s = Scratch::new("sshidle");
    let port = start_board(Board::new(None));
    let mut config = s.config();
    config.address_book = vec![ssh_entry("Open SSH board", port, "bbs")];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Open SSH board");
    wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
    h.run_steps(2);
    click(&mut h, "Trust and connect");
    wait_welcome(&mut h);
    let end = std::time::Instant::now() + Duration::from_secs(600);
    while std::time::Instant::now() < end {
        h.step();
        std::thread::sleep(Duration::from_millis(200));
        assert!(h.state().is_connected(), "dropped while idle");
    }
    h.event(egui::Event::Text("z".into()));
    h.run_steps(2);
    wait_for(&mut h, 3.0, "the echo", |h| {
        screen_text(h.state()).contains("[z]")
    });
}

/// A ZMODEM download over SSH, sent by lrzsz's `sz` on the board: it
/// starts by itself and the file lands in the download folder, byte for
/// byte.
#[test]
fn zmodem_download_over_ssh() {
    let Some(sz) = super::transfers::lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let s = Scratch::new("sshzm");
    let files = s.dir.join("board-files");
    std::fs::create_dir_all(&files).unwrap();
    let data: Vec<u8> = (0..70_000u32).map(|i| (i * 7 + i / 13) as u8).collect();
    std::fs::write(files.join("STARS.ZIP"), &data).unwrap();
    let mut board = Board::new(None);
    board.program = Some((sz, vec!["STARS.ZIP".into()], files));
    let port = start_board(board);
    let mut config = s.config();
    config.address_book = vec![ssh_entry("Files board", port, "bbs")];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Files board");
    wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
    h.run_steps(2);
    click(&mut h, "Trust and connect");
    let got = s.dir.join("downloads").join("STARS.ZIP");
    wait_for(&mut h, 20.0, "the download", |h| {
        h.state().transfer.is_none() && std::fs::read(&got).is_ok_and(|g| g.len() == data.len())
    });
    assert_eq!(std::fs::read(&got).unwrap(), data);
}

/// The connect timeout in Settings (CONN-11): a board that takes the call
/// but never speaks SSH gives up after it, with the failure notice; but
/// the clock stops once the board shows its host key, so the question can
/// be read at leisure.
#[test]
fn the_connect_timeout_gives_up_but_never_mid_question() {
    let silent = super::support::FakeBoard::start(super::support::Behaviour::Answer(Vec::new()));
    let port = start_board(Board::new(Some("secret")));
    let s = Scratch::new("timeout");
    let mut config = s.config();
    config.connect_timeout = 5;
    config.address_book = vec![
        ssh_entry("Silent board", silent.port, "sysop"),
        ssh_entry("SSH board", port, "sysop"),
    ];
    s.save(&config);
    let mut h = app(&s.config_path());

    let start = std::time::Instant::now();
    open_and_connect(&mut h, "Silent board");
    wait_for(&mut h, 15.0, "the failure notice", |h| {
        h.state().windows.failure.is_some()
    });
    let took = start.elapsed().as_secs_f32();
    assert!((4.5..10.0).contains(&took), "gave up after {took:.1} s");

    h.state_mut().windows.failure = None;
    open_and_connect(&mut h, "SSH board");
    wait_for(&mut h, 5.0, "the host-key question", asking_host_key);
    super::support::idle(&mut h, 7.0);
    assert!(asking_host_key(&h), "the question timed out");
    assert!(h.state().windows.failure.is_none());
    click(&mut h, "Trust and connect");
    log_in(&mut h, "secret");
    wait_welcome(&mut h);
}
