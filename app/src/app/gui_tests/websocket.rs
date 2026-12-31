//! WebSocket addresses through the whole app (CONN-13), against a
//! WebSocket front (and a TLS front for `wss://`) on a fake board.

use eframe::egui::Key;
use egui_kittest::Harness;

use super::keys::open_and_connect;
use super::support::{Behaviour, FakeBoard, Scratch, app, click, screen_text, type_key, wait_for};
use crate::app::App;
use crate::app::ssh_prompt::{KeyKind, Prompt};
use crate::tls::test_board::{SELF_MADE, front as tls_front};
use crate::websocket::test_board::{Answer, front};
use nightcarrier_book::{Entry, Protocol};

fn ws_entry(name: &str, address: &str, port: u16) -> Entry {
    let mut e = Entry::new(name, address, port);
    e.machine = "ansi".into();
    e.set_protocol(Protocol::WebSocket);
    e
}

fn line_mode(h: &Harness<'static, App>) -> Option<String> {
    h.state().session.as_ref().map(|s| s.line_mode())
}

fn wait_welcome(h: &mut Harness<'static, App>) {
    wait_for(h, 5.0, "the board's welcome", |h| {
        h.state().is_connected() && screen_text(h.state()).contains("WELCOME")
    });
}

/// A `ws://` entry: the board's screen shows, typing reaches it with
/// Telnet inside the frames, the path in the address is asked for, and
/// the status check calls the WebSocket's host and port.
#[test]
fn a_ws_address_connects_through_the_websocket() {
    let s = Scratch::new("ws");
    let board = FakeBoard::start(Behaviour::Answer(b"WELCOME over WebSocket\r\n".to_vec()));
    let ws = front(Answer::Binary, board.port);
    let mut config = s.config();
    config.address_book = vec![ws_entry("WS board", "ws://127.0.0.1/telnet", ws.port)];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "WS board");
    wait_welcome(&mut h);
    assert_eq!(line_mode(&h).as_deref(), Some("telnet+ws"));
    assert_eq!(ws.offered.lock().unwrap().as_slice(), ["binary"]);
    assert_eq!(ws.paths.lock().unwrap().as_slice(), ["/telnet"]);
    type_key(&mut h, Key::Q, "q");
    wait_for(&mut h, 3.0, "the key at the board", |_| {
        board.received().contains(&b'q')
    });
    assert!(board.received().starts_with(&[255]), "Telnet negotiation");

    h.state_mut().check_boards(None);
    wait_for(&mut h, 5.0, "the status check", |h| {
        let e = h.state().config.address_book[0].clone();
        h.state()
            .status_text(&e)
            .is_some_and(|(_, t)| t.starts_with("Answers"))
    });
}

/// A `wss://` entry to a service that names no subprotocol back: the
/// self-made certificate is asked about once, the call is made again
/// without offering `binary`, and the board answers.
#[test]
fn a_wss_address_goes_through_tls_and_retries_without_a_subprotocol() {
    let s = Scratch::new("wss");
    let board = FakeBoard::start(Behaviour::Answer(b"WELCOME over wss\r\n".to_vec()));
    let ws = front(Answer::Ignore, board.port);
    let port = tls_front(&SELF_MADE, ws.port);
    let mut config = s.config();
    config.address_book = vec![ws_entry("WSS board", "wss://127.0.0.1/", port)];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "WSS board");
    wait_for(&mut h, 5.0, "the certificate question", |h| {
        matches!(
            h.state().windows.prompt,
            Some(Prompt::HostKey {
                kind: KeyKind::Tls,
                ..
            })
        )
    });
    h.run_steps(2);
    click(&mut h, "Trust and connect");
    wait_welcome(&mut h);
    assert!(h.state().windows.prompt.is_none(), "asked only once");
    assert_eq!(line_mode(&h).as_deref(), Some("telnet+wss"));
    assert_eq!(ws.offered.lock().unwrap().as_slice(), ["binary", ""]);
}

/// A web server with no WebSocket there fails with its answer, and the
/// failed-call notice shows the address as a URL.
#[test]
fn a_web_page_without_a_websocket_fails_with_a_reason() {
    let s = Scratch::new("wsnone");
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for mut c in l.incoming().flatten() {
            let mut buf = [0u8; 1024];
            let _ = c.read(&mut buf);
            let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        }
    });
    let mut config = s.config();
    config.address_book = vec![ws_entry("Web page", "ws://127.0.0.1/nothing", port)];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Web page");
    wait_for(&mut h, 5.0, "the failure", |h| {
        h.state().windows.failure.is_some()
    });
    assert_eq!(
        h.state().status,
        "Connection failed (WebSocket: the board answered HTTP 404)"
    );
    h.run_steps(2);
    assert!(super::support::shows_containing(
        &h,
        &format!("ws://127.0.0.1:{port}/nothing")
    ));
}

/// A Minitel service: its WebSocket carries the page itself, so no Telnet
/// questions go out. It asks who's calling and is answered; typing sends
/// capitals and Enter sends Envoi.
#[test]
fn a_minitel_service_gets_no_telnet() {
    let s = Scratch::new("ws-minitel");
    let page = b"\x1b9{\x0c\x1fBAWELCOME T\x19BeL\x19BeTEL\x11";
    let board = FakeBoard::start(Behaviour::Answer(page.to_vec()));
    let ws = front(Answer::Binary, board.port);
    let mut config = s.config();
    let mut entry = ws_entry("Service", "ws://127.0.0.1/", ws.port);
    entry.machine = "minitel".into();
    config.address_book = vec![entry];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Service");
    wait_welcome(&mut h);
    assert!(screen_text(h.state()).contains("TéLéTEL"));
    assert_eq!(line_mode(&h).as_deref(), Some("ws"));
    type_key(&mut h, Key::Q, "q");
    h.key_press(Key::Enter);
    wait_for(&mut h, 3.0, "Envoi at the service", |_| {
        board.received().ends_with(&[0x13, 0x41])
    });
    assert_eq!(board.received(), b"\x01Cu<\x04Q\x13A");
}

/// One WebSocket message of clear-screen codes is shown in pieces: as one
/// batch, 256 KB of them took 3 GB (CONN-16).
#[test]
fn a_huge_message_comes_in_pieces() {
    use crate::net::{Connection, NetEvent, Wrap};
    use std::time::{Duration, Instant};
    use tungstenite::Message;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // The second is more than is taken.
    std::thread::spawn(move || {
        for size in [1 << 20, 5 << 20] {
            let (sock, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept_hdr(
                sock,
                |_: &tungstenite::handshake::server::Request,
                 mut r: tungstenite::handshake::server::Response| {
                    let binary = "binary".parse().unwrap();
                    r.headers_mut().insert("Sec-WebSocket-Protocol", binary);
                    Ok(r)
                },
            )
            .unwrap();
            let _ = ws.send(Message::binary(vec![0x0C; size]));
            let _ = ws.read();
        }
    });
    for (size, taken) in [(1usize << 20, true), (5 << 20, false)] {
        let wrap = Wrap {
            tls: None,
            websocket: Some(format!("ws://127.0.0.1:{port}/")),
        };
        let wait = Duration::from_secs(5);
        let mut c = Connection::open_wrapped("127.0.0.1".into(), port, wrap, wait, || {});
        let end = Instant::now() + Duration::from_secs(20);
        let (mut got, mut closed) = (0, false);
        while got < size && !closed {
            assert!(Instant::now() < end, "{got} bytes after 20 s");
            for e in c.poll() {
                match e {
                    NetEvent::Data(b) => {
                        assert!(b.len() <= crate::line::PIECE);
                        got += b.len();
                    }
                    NetEvent::Closed(_) | NetEvent::Failed(_) => closed = true,
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!((got == size, closed), (taken, !taken));
    }
}
