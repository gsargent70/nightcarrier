//! WebSocket connections (CONN-13), for boards that open a web port
//! (Synchronet's and ENiGMA's WebSocket services, fTelnet): Telnet inside
//! WebSocket frames, over plain TCP (`ws://`) or TLS (`wss://`, with the
//! certificate rules of [`crate::tls`]).
//!
//! tungstenite does the handshake and framing over our own [`Line`]. The
//! call offers the `binary` subprotocol, which fTelnet-style services look
//! for; a server that names no subprotocol back makes tungstenite refuse
//! the handshake, so the connection then calls again without offering
//! one.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use tungstenite::client::IntoClientRequest;
use tungstenite::error::{ProtocolError, SubProtocolError};
use tungstenite::handshake::HandshakeError;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

use crate::tls::{Line, would_block};

/// The subprotocol offered first.
pub const SUBPROTOCOL: &str = "binary";

/// The largest message taken. Boards send a screen or so at a time; one
/// that sends more than this at once means no good.
const MAX_MESSAGE: usize = 4 << 20;

/// Why the WebSocket handshake failed.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The server named no subprotocol back: call again offering none.
    NoSubprotocol,
    /// Anything else, as the status bar should say it.
    Other(String),
}

/// Ask for `url` on `line`, offering `subprotocol`, giving up after
/// `timeout`.
pub fn handshake(
    url: &str,
    line: Line,
    subprotocol: Option<&str>,
    timeout: Duration,
) -> Result<WebSocket<Line>, Refused> {
    let mut request = url
        .into_client_request()
        .map_err(|e| Refused::Other(e.to_string()))?;
    if let Some(p) = subprotocol {
        let value = p
            .parse()
            .map_err(|_| Refused::Other("subprotocol".into()))?;
        request
            .headers_mut()
            .insert("Sec-WebSocket-Protocol", value);
    }
    line.socket().set_read_timeout(Some(timeout)).ok();
    let limits = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    match tungstenite::client::client_with_config(request, line, Some(limits)) {
        Ok((ws, _)) => Ok(ws),
        Err(HandshakeError::Interrupted(_)) => Err(Refused::Other("timeout".into())),
        Err(HandshakeError::Failure(Error::Protocol(
            ProtocolError::SecWebSocketSubProtocolError(SubProtocolError::NoSubProtocol),
        ))) => Err(Refused::NoSubprotocol),
        Err(HandshakeError::Failure(Error::Http(response))) => Err(Refused::Other(format!(
            "the board answered HTTP {}",
            response.status().as_u16()
        ))),
        Err(HandshakeError::Failure(Error::Io(e))) if would_block(&e) => {
            Err(Refused::Other("timeout".into()))
        }
        Err(HandshakeError::Failure(e)) => Err(Refused::Other(e.to_string())),
    }
}

/// Pass bytes both ways, as [`crate::tls::pump`] does, in binary frames.
/// Text frames from the board count as their UTF-8 bytes.
pub fn pump(
    ws: &mut WebSocket<Line>,
    outgoing: &Receiver<crate::line::Piece>,
    mut incoming: impl FnMut(Vec<u8>) -> bool,
) -> Result<(), String> {
    ws.get_ref()
        .socket()
        .set_read_timeout(Some(crate::tls::POLL))
        .ok();
    loop {
        loop {
            match outgoing.try_recv() {
                Ok(piece) => ws.send(Message::binary(piece.to_vec())).map_err(short)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    ws.get_mut().close();
                    return Ok(());
                }
            }
        }
        match ws.read() {
            Ok(Message::Binary(b)) => {
                if !incoming(b.to_vec()) {
                    return Ok(());
                }
            }
            Ok(Message::Text(t)) => {
                if !incoming(t.as_bytes().to_vec()) {
                    return Ok(());
                }
            }
            // tungstenite answers pings itself.
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {}
            Ok(Message::Close(_)) | Err(Error::ConnectionClosed | Error::AlreadyClosed) => {
                return Err("the board closed the connection".into());
            }
            Err(Error::Io(e)) if would_block(&e) => {}
            Err(e) => return Err(short(e)),
        }
    }
}

fn short(e: Error) -> String {
    match e {
        Error::Io(e) => crate::tls::short_error(&e),
        e => e.to_string(),
    }
}

#[cfg(test)]
pub mod test_board {
    //! A WebSocket front for a plain test board, like
    //! [`crate::tls::test_board::front`]; put a TLS front before it for
    //! `wss://`.

    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use tungstenite::Message;
    use tungstenite::handshake::server::{Request, Response};

    use crate::tls::{POLL, would_block};

    /// What the front does with the subprotocol the caller offers.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Answer {
        /// Name `binary` back when offered, as fTelnet-style services do.
        Binary,
        /// Name none back, whatever is offered.
        Ignore,
    }

    /// A front's port, and the subprotocols each call offered (`""` for
    /// none) and the paths asked for.
    pub struct Front {
        pub port: u16,
        pub offered: Arc<Mutex<Vec<String>>>,
        pub paths: Arc<Mutex<Vec<String>>>,
    }

    pub fn front(answer: Answer, inner_port: u16) -> Front {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let offered = Arc::new(Mutex::new(Vec::new()));
        let paths = Arc::new(Mutex::new(Vec::new()));
        let (o, p) = (offered.clone(), paths.clone());
        thread::spawn(move || {
            for sock in listener.incoming().flatten() {
                let (o, p) = (o.clone(), p.clone());
                thread::spawn(move || serve(sock, answer, inner_port, o, p));
            }
        });
        Front {
            port,
            offered,
            paths,
        }
    }

    fn serve(
        sock: TcpStream,
        answer: Answer,
        inner_port: u16,
        offered: Arc<Mutex<Vec<String>>>,
        paths: Arc<Mutex<Vec<String>>>,
    ) {
        let callback = |req: &Request, mut res: Response| {
            let asked = req
                .headers()
                .get("Sec-WebSocket-Protocol")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            paths.lock().unwrap().push(req.uri().path().to_string());
            if answer == Answer::Binary && asked.split(',').any(|p| p.trim() == "binary") {
                res.headers_mut()
                    .insert("Sec-WebSocket-Protocol", "binary".parse().unwrap());
            }
            offered.lock().unwrap().push(asked);
            Ok(res)
        };
        let Ok(mut ws) = tungstenite::accept_hdr(sock, callback) else {
            return;
        };
        let Ok(mut inner) = TcpStream::connect(("127.0.0.1", inner_port)) else {
            return;
        };
        inner.set_read_timeout(Some(POLL)).ok();
        ws.get_ref().set_read_timeout(Some(POLL)).ok();
        let mut buf = [0u8; 4096];
        loop {
            match ws.read() {
                Ok(Message::Binary(b)) => {
                    if inner.write_all(&b).is_err() {
                        break;
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if would_block(&e) => {}
                Err(_) => break,
            }
            match inner.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if ws.send(Message::binary(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) if would_block(&e) => {}
                Err(_) => break,
            }
        }
        let _ = ws.close(None);
        let _ = ws.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::test_board::{Answer, front};
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    /// A plain board that sends `text` and echoes what it gets.
    fn echo_board(text: &'static [u8]) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                std::thread::spawn(move || {
                    s.write_all(text).unwrap();
                    let mut buf = [0u8; 256];
                    while let Ok(n) = s.read(&mut buf) {
                        if n == 0 || s.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                });
            }
        });
        port
    }

    fn call(port: u16, subprotocol: Option<&str>) -> Result<WebSocket<Line>, Refused> {
        let sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let url = format!("ws://127.0.0.1:{port}/telnet");
        handshake(&url, Line::Plain(sock), subprotocol, Duration::from_secs(5))
    }

    #[test]
    fn bytes_pass_both_ways_in_frames() {
        let f = front(Answer::Binary, echo_board(b"HELLO"));
        let mut ws = call(f.port, Some(SUBPROTOCOL)).unwrap();
        assert_eq!(f.offered.lock().unwrap().as_slice(), ["binary"]);
        assert_eq!(f.paths.lock().unwrap().as_slice(), ["/telnet"]);
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(b"\xffabc".to_vec().into()).unwrap();
        let mut got = Vec::new();
        let end = pump(&mut ws, &rx, |b| {
            got.extend(b);
            got.len() < 9
        });
        assert_eq!(end, Ok(()));
        assert_eq!(got, b"HELLO\xffabc", "8-bit bytes intact");
        drop(tx);
        assert_eq!(pump(&mut ws, &rx, |_| true), Ok(()), "hung up");
    }

    #[test]
    fn a_server_naming_no_subprotocol_is_called_again_without() {
        let f = front(Answer::Ignore, echo_board(b"HI"));
        assert_eq!(
            call(f.port, Some(SUBPROTOCOL)).err(),
            Some(Refused::NoSubprotocol)
        );
        assert!(call(f.port, None).is_ok());
    }

    #[test]
    fn text_frames_count_as_their_bytes() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut ws = tungstenite::accept(s).unwrap();
            ws.send(Message::text("Grüße")).unwrap();
            let _ = ws.read();
        });
        let mut ws = call(port, None).unwrap();
        let (_tx, rx) = std::sync::mpsc::channel();
        let mut got = Vec::new();
        let _ = pump(&mut ws, &rx, |b| {
            got.extend(b);
            false
        });
        assert_eq!(got, "Grüße".as_bytes());
    }

    #[test]
    fn a_plain_board_is_refused_with_a_reason() {
        // Something that isn't a web server answers with text.
        let port = echo_board(b"Welcome to a plain board\r\n");
        match call(port, Some(SUBPROTOCOL)) {
            Err(Refused::Other(why)) => assert!(!why.is_empty()),
            other => panic!("{:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn a_web_server_without_websockets_says_so() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            }
        });
        assert_eq!(
            call(port, Some(SUBPROTOCOL)).err(),
            Some(Refused::Other("the board answered HTTP 404".into()))
        );
    }
}

#[cfg(test)]
mod real_board {
    use crate::net::{Connection, NetEvent, Question, Wrap};
    use std::time::{Duration, Instant};

    /// Calls Vertrauen (a public Synchronet board) through its `ws://` and
    /// `wss://` ports, as far as its greeting, and hangs up. On demand
    /// only: `cargo test -p nightcarrier -- --ignored real_websocket`.
    #[test]
    #[ignore = "calls a public board"]
    fn real_websocket_boards_answer() {
        for (url, port, secure) in [
            ("ws://vert.synchro.net:1123/", 1123, false),
            ("wss://vert.synchro.net:11235/", 11235, true),
        ] {
            let wrap = Wrap {
                tls: secure.then(crate::tls::system_roots),
                websocket: Some(url.into()),
            };
            let mut c = Connection::open_wrapped(
                "vert.synchro.net".into(),
                port,
                wrap,
                Duration::from_secs(15),
                || {},
            );
            let mut got: Vec<u8> = Vec::new();
            let mut asked = false;
            let end = Instant::now() + Duration::from_secs(20);
            while Instant::now() < end
                && got.iter().filter(|b| b.is_ascii_alphabetic()).count() < 20
            {
                for ev in c.poll() {
                    match ev {
                        NetEvent::Data(d) => got.extend(d),
                        NetEvent::Ask(Question::Certificate { reply, .. }) => {
                            asked = true;
                            let _ = reply.send(true);
                        }
                        NetEvent::Failed(w) | NetEvent::Closed(w) => panic!("{url}: {w}"),
                        _ => {}
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            c.close();
            let text: String = got
                .iter()
                .map(|&b| {
                    if b.is_ascii_graphic() || b == b' ' {
                        b as char
                    } else {
                        '.'
                    }
                })
                .collect();
            println!("{url} (certificate asked: {asked}): {text}");
            assert!(
                got.iter().filter(|b| b.is_ascii_alphabetic()).count() >= 20,
                "{url}: {text}"
            );
        }
    }
}
