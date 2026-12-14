//! Telnet over TLS through the whole app (CONN-12), against a TLS front
//! on a fake board: the certificate question, trust kept per board, and a
//! changed certificate.

use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;

use super::keys::open_and_connect;
use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, press, screen_text, shows, type_key, wait_for,
};
use crate::app::App;
use crate::app::ssh_prompt::{KeyKind, Prompt};
use crate::tls::fingerprint;
use crate::tls::test_board::{OTHER, SELF_MADE, front};
use nightcarrier_book::{Config, Entry, Protocol};

fn tls_entry(name: &str, port: u16) -> Entry {
    let mut e = Entry::new(name, "127.0.0.1", port);
    e.machine = "ansi".into();
    e.set_protocol(Protocol::TelnetTls);
    e
}

fn asking_certificate(h: &Harness<'static, App>) -> bool {
    matches!(
        h.state().windows.prompt,
        Some(Prompt::HostKey {
            kind: KeyKind::Tls,
            ..
        })
    )
}

fn wait_welcome(h: &mut Harness<'static, App>) {
    wait_for(h, 5.0, "the board's welcome", |h| {
        h.state().is_connected() && screen_text(h.state()).contains("WELCOME")
    });
}

/// First call: the New TLS certificate window; Trust and connect shows
/// the board, typing reaches it through TLS and Telnet, and the
/// certificate is kept. The second call connects without asking.
#[test]
fn a_self_made_certificate_is_trusted_once() {
    let s = Scratch::new("tlsonce");
    let board = FakeBoard::start(Behaviour::Answer(b"WELCOME over TLS\r\n".to_vec()));
    let port = front(&SELF_MADE, board.port);
    let mut config = s.config();
    config.address_book = vec![tls_entry("TLS board", port)];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "TLS board");
    wait_for(&mut h, 5.0, "the certificate question", asking_certificate);
    h.run_steps(2);
    assert!(shows(&h, "New TLS certificate"));
    assert!(
        shows(&h, &fingerprint(SELF_MADE.cert)),
        "shows the fingerprint"
    );
    assert!(!h.state().is_connected(), "nothing sent before the answer");
    click(&mut h, "Trust and connect");
    wait_welcome(&mut h);
    assert_eq!(
        h.state().session.as_ref().map(|s| s.line_mode()).as_deref(),
        Some("telnet+tls")
    );
    type_key(&mut h, Key::Q, "q");
    wait_for(&mut h, 3.0, "the key at the board", |_| {
        board.received().contains(&b'q')
    });
    // Telnet runs inside the TLS line: the board got our negotiation.
    assert!(
        board.received().starts_with(&[255]),
        "{:?}",
        board.received()
    );
    let saved = Config::load(&s.config_path()).unwrap();
    assert_eq!(
        saved.tls_certs.get(&format!("127.0.0.1:{port}")),
        Some(&fingerprint(SELF_MADE.cert))
    );
    assert!(saved.ssh_host_keys.is_empty(), "kept apart from SSH keys");
    press(&mut h, Modifiers::ALT, Key::H);
    wait_for(&mut h, 3.0, "the hang-up", |h| h.state().session.is_none());

    open_and_connect(&mut h, "TLS board");
    wait_for(&mut h, 5.0, "the board, without asking", |h| {
        assert!(!asking_certificate(h), "asked about the certificate again");
        h.state().is_connected() && screen_text(h.state()).contains("WELCOME")
    });
}

/// A board whose certificate has changed gets the warning, and Don't
/// connect hangs up without counting it as a failed call.
#[test]
fn a_changed_certificate_is_refused_when_asked() {
    let s = Scratch::new("tlschanged");
    let board = FakeBoard::start(Behaviour::Answer(b"WELCOME\r\n".to_vec()));
    let port = front(&SELF_MADE, board.port);
    let mut config = s.config();
    config.address_book = vec![tls_entry("TLS board", port)];
    config
        .tls_certs
        .insert(format!("127.0.0.1:{port}"), fingerprint(OTHER.cert));
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "TLS board");
    wait_for(&mut h, 5.0, "the warning", asking_certificate);
    h.run_steps(2);
    assert!(shows(&h, "TLS certificate changed"));
    click(&mut h, "Don't connect");
    wait_for(&mut h, 3.0, "the hang-up", |h| h.state().session.is_none());
    assert_eq!(h.state().status, "Not connected: certificate not trusted");
    assert!(h.state().windows.failure.is_none(), "not a failed call");
    let saved = Config::load(&s.config_path()).unwrap();
    assert_eq!(
        saved.tls_certs.values().next(),
        Some(&fingerprint(OTHER.cert)),
        "the trusted one is kept"
    );
    assert!(board.received().is_empty(), "nothing reached the board");
}

/// A plain board called as Telnet over TLS fails with a message, and the
/// failed-call notice offers another try.
#[test]
fn a_board_without_tls_fails_with_a_reason() {
    let s = Scratch::new("tlsplain");
    let board = FakeBoard::start(Behaviour::Answer(b"Plain board\r\n".to_vec()));
    let mut config = s.config();
    config.address_book = vec![tls_entry("Plain board", board.port)];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Plain board");
    wait_for(&mut h, 5.0, "the failure", |h| {
        h.state().windows.failure.is_some()
    });
    assert!(
        h.state().status.starts_with("Connection failed (TLS: "),
        "{}",
        h.state().status
    );
}
