//! Connections on a background thread: raw TCP (bytes pass through
//! untouched; Telnet is layered on top by the caller), TCP inside TLS
//! (`tls.rs`, CONN-12) or SSH (`ssh.rs`).

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use crate::line::{PIECE, Piece, Socket, Waiting};

/// How many events wait for the window; then the connection's thread waits
/// too, and the board with it (CONN-16). With [`PIECE`] this is half a
/// megabyte, taken in one frame.
const EVENTS: usize = 128;

/// The most that waits to be sent. A board that leaves this much isn't
/// reading, and what it's still answered is dropped.
const MOST_WAITING: usize = 1 << 20;

/// How long a call that's been hung up may take to say goodbye.
const GOODBYE: Duration = Duration::from_secs(2);

pub enum NetEvent {
    Connected,
    Data(Vec<u8>),
    Closed(String),
    Failed(String),
    /// The connection is waiting for the user's answer.
    Ask(Question),
}

/// Something only the user can decide; dropping `reply` answers "no".
pub enum Question {
    /// Trust this SSH host key (`type SHA256:fingerprint`)?
    HostKey {
        key: String,
        reply: tokio::sync::oneshot::Sender<bool>,
    },
    /// The SSH user name and password (`None` cancels). `failed` when the
    /// last ones were refused.
    Login {
        user: String,
        failed: bool,
        reply: tokio::sync::oneshot::Sender<Option<(String, String)>>,
    },
    /// Trust this TLS certificate (`SHA256:fingerprint`), which no
    /// authority vouches for (CONN-12)?
    Certificate {
        fingerprint: String,
        reply: tokio::sync::oneshot::Sender<bool>,
    },
}

/// Where typed bytes go.
enum Writer {
    Ssh(tokio::sync::mpsc::UnboundedSender<Piece>),
    /// A thread that writes what arrives here.
    Thread(mpsc::Sender<Piece>),
}

/// Pass data on in pieces, so one enormous WebSocket message is no more
/// for the screen than the same bytes from a plain line. `false` once
/// nobody's listening.
fn send_data(bytes: &[u8], send: impl Fn(NetEvent) -> bool) -> bool {
    bytes
        .chunks(PIECE)
        .all(|piece| send(NetEvent::Data(piece.to_vec())))
}

/// What goes around the TCP connection.
#[derive(Clone, Default)]
pub struct Wrap {
    /// TLS, with the authorities trusted without asking (CONN-12).
    pub tls: Option<rustls::RootCertStore>,
    /// A WebSocket, at this URL (CONN-13).
    pub websocket: Option<String>,
}

/// Dial, then shake hands with TLS when `tls` is given, asking about a
/// certificate no authority vouches for. `None` once the failure (or the
/// user's no) has been dealt with.
fn open_line(
    host: &str,
    port: u16,
    tls: Option<rustls::RootCertStore>,
    timeout: Duration,
    socket: &Socket,
    send: &impl Fn(NetEvent) -> bool,
) -> Option<crate::tls::Line> {
    use crate::tls::Line;
    let s = match dial(host, port, timeout) {
        Ok(s) => s,
        Err(why) => {
            send(NetEvent::Failed(why));
            return None;
        }
    };
    socket.set(&s);
    let Some(roots) = tls else {
        return Some(Line::Plain(s));
    };
    let (stream, seen) = match crate::tls::handshake(s, host, roots, timeout) {
        Ok(t) => t,
        Err(why) => {
            send(NetEvent::Failed(format!("Connection failed (TLS: {why})")));
            return None;
        }
    };
    let mut line = Line::Tls(Box::new(stream));
    if !seen.authority {
        let (reply, answer) = tokio::sync::oneshot::channel();
        let asked = send(NetEvent::Ask(Question::Certificate {
            fingerprint: seen.fingerprint,
            reply,
        }));
        // No answer (the call was cancelled) counts as no.
        if !asked || answer.blocking_recv() != Ok(true) {
            line.close();
            return None;
        }
    }
    Some(line)
}

/// Connect to the first of `host`'s addresses that answers, giving up on
/// each after `timeout`. The error is the status-bar text.
fn dial(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    let addrs: Vec<_> = match (host, port).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return Err("Connection failed (host name)".into()),
    };
    let mut last = None;
    for a in &addrs {
        match TcpStream::connect_timeout(a, timeout) {
            Ok(s) => {
                s.set_nodelay(true).ok();
                return Ok(s);
            }
            Err(e) => last = Some(e),
        }
    }
    let why = match last.map(|e| e.kind()) {
        Some(io::ErrorKind::TimedOut) => "timeout",
        Some(io::ErrorKind::ConnectionRefused) => "refused",
        // No route, network down and the like (a name that doesn't
        // resolve fails earlier, as "host name").
        _ => "unreachable",
    };
    Err(format!("Connection failed ({why})"))
}

pub struct Connection {
    writer: Option<Writer>,
    writer_rx: Receiver<Writer>,
    events: Option<Receiver<NetEvent>>,
    waiting: Waiting,
    socket: Socket,
    /// Gone when the call's threads have ended.
    running: Weak<()>,
}

impl Connection {
    /// Start connecting, giving up after `timeout` for each address (the
    /// Settings value, CONN-11). `wake` is called whenever an event is
    /// queued (used to request a UI repaint).
    pub fn open(
        host: String,
        port: u16,
        timeout: Duration,
        wake: impl Fn() + Send + 'static,
    ) -> Connection {
        let (tx, events) = mpsc::sync_channel(EVENTS);
        let (wtx, writer_rx) = mpsc::channel();
        let (socket, alive) = (Socket::default(), Arc::new(()));
        let (call_socket, running) = (socket.clone(), Arc::downgrade(&alive));
        thread::spawn(move || {
            let send = |ev| {
                let ok = tx.send(ev).is_ok();
                wake();
                ok
            };
            let mut s = match dial(&host, port, timeout) {
                Ok(s) => s,
                Err(why) => {
                    send(NetEvent::Failed(why));
                    return;
                }
            };
            let Ok(mut w) = s.try_clone() else { return };
            call_socket.set(&s);
            let (out, to_write) = mpsc::channel::<Piece>();
            if wtx.send(Writer::Thread(out)).is_err() {
                return; // UI side went away (cancelled)
            }
            let writing = alive.clone();
            thread::spawn(move || {
                let _writing = writing;
                // Until it's hung up, or can't be written to: the other
                // thread then says why.
                for piece in to_write {
                    if w.write_all(&piece).is_err() {
                        break;
                    }
                }
                w.shutdown(Shutdown::Both).ok();
            });
            if !send(NetEvent::Connected) {
                return;
            }
            let mut buf = [0u8; 4096];
            loop {
                match s.read(&mut buf) {
                    Ok(0) => {
                        send(NetEvent::Closed("Disconnected (connection dropped)".into()));
                        break;
                    }
                    Ok(n) => {
                        if !send(NetEvent::Data(buf[..n].to_vec())) {
                            break;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => {
                        send(NetEvent::Closed(format!("Disconnected ({e})")));
                        break;
                    }
                }
            }
            drop(alive);
        });
        Connection {
            writer: None,
            writer_rx,
            events: Some(events),
            waiting: Waiting::default(),
            socket,
            running,
        }
    }

    /// Start a connection through TLS (CONN-12), a WebSocket (CONN-13)
    /// or both: connect, shake hands, ask about a certificate no authority
    /// in the roots vouches for (the app answers at once for one already
    /// trusted), then pass bytes both ways.
    pub fn open_wrapped(
        host: String,
        port: u16,
        wrap: Wrap,
        timeout: Duration,
        wake: impl Fn() + Send + 'static,
    ) -> Connection {
        let (tx, events) = mpsc::sync_channel(EVENTS);
        let (wtx, writer_rx) = mpsc::channel();
        let (socket, alive) = (Socket::default(), Arc::new(()));
        let (call_socket, running) = (socket.clone(), Arc::downgrade(&alive));
        thread::spawn(move || {
            let _alive = alive;
            let send = |ev| {
                let ok = tx.send(ev).is_ok();
                wake();
                ok
            };
            let subprotocols = [Some(crate::websocket::SUBPROTOCOL), None];
            for (attempt, subprotocol) in subprotocols.into_iter().enumerate() {
                let tls = wrap.tls.clone();
                let Some(mut line) = open_line(&host, port, tls, timeout, &call_socket, &send)
                else {
                    return;
                };
                let (out_tx, out_rx) = mpsc::channel();
                let end = match &wrap.websocket {
                    None => {
                        line.socket().set_read_timeout(Some(crate::tls::POLL)).ok();
                        if wtx.send(Writer::Thread(out_tx)).is_err() || !send(NetEvent::Connected) {
                            return;
                        }
                        let end = crate::tls::pump(&mut line, &out_rx, |b| send_data(&b, send));
                        if end.is_ok() {
                            line.close();
                        }
                        end
                    }
                    Some(url) => {
                        use crate::websocket::Refused;
                        let mut ws =
                            match crate::websocket::handshake(url, line, subprotocol, timeout) {
                                Ok(ws) => ws,
                                Err(Refused::NoSubprotocol) if attempt == 0 => continue,
                                Err(Refused::NoSubprotocol) => {
                                    send(NetEvent::Failed(
                                        "Connection failed (WebSocket: subprotocol)".into(),
                                    ));
                                    return;
                                }
                                Err(Refused::Other(why)) => {
                                    send(NetEvent::Failed(format!(
                                        "Connection failed (WebSocket: {why})"
                                    )));
                                    return;
                                }
                            };
                        if wtx.send(Writer::Thread(out_tx)).is_err() || !send(NetEvent::Connected) {
                            return;
                        }
                        crate::websocket::pump(&mut ws, &out_rx, |b| send_data(&b, send))
                    }
                };
                if let Err(why) = end {
                    send(NetEvent::Closed(format!("Disconnected ({why})")));
                }
                return;
            }
        });
        Connection {
            writer: None,
            writer_rx,
            events: Some(events),
            waiting: Waiting::default(),
            socket,
            running,
        }
    }

    /// Start an SSH session; see [`crate::ssh`].
    pub fn open_ssh(
        host: String,
        port: u16,
        params: crate::ssh::SshParams,
        timeout: Duration,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Connection {
        let (tx, events) = mpsc::sync_channel(EVENTS);
        let (wtx, writer_rx) = mpsc::channel();
        let (socket, alive) = (Socket::default(), Arc::new(()));
        let (call_socket, running) = (socket.clone(), Arc::downgrade(&alive));
        let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
        wtx.send(Writer::Ssh(out_tx)).ok();
        let tx = std::sync::Mutex::new(tx);
        let send: crate::ssh::Send = std::sync::Arc::new(move |ev| {
            let send = |ev| {
                let ok = tx.lock().is_ok_and(|tx| tx.send(ev).is_ok());
                wake();
                ok
            };
            match ev {
                NetEvent::Data(b) => send_data(&b, send),
                ev => send(ev),
            }
        });
        thread::spawn(move || {
            let _alive = alive;
            crate::ssh::run(host, port, params, timeout, send, out_rx, call_socket);
        });
        Connection {
            writer: None,
            writer_rx,
            events: Some(events),
            waiting: Waiting::default(),
            socket,
            running,
        }
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        if self.writer.is_none()
            && let Ok(w) = self.writer_rx.try_recv()
        {
            self.writer = Some(w);
        }
        // As much as was waiting: a fast board sends more meanwhile, and
        // the window has other things to do.
        let events = self.events.iter().flat_map(|e| e.try_iter());
        events.take(EVENTS).collect()
    }

    /// Bytes handed over that the board hasn't been sent yet.
    pub fn waiting(&self) -> usize {
        self.waiting.bytes()
    }

    pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        let Some(writer) = &self.writer else {
            return Ok(());
        };
        if self.waiting.bytes() > MOST_WAITING {
            return Err(io::Error::other("the board isn't reading"));
        }
        for piece in self.waiting.pieces(bytes) {
            let sent = match writer {
                Writer::Ssh(out) => out.send(piece).is_ok(),
                Writer::Thread(out) => out.send(piece).is_ok(),
            };
            if !sent {
                return Err(io::Error::new(io::ErrorKind::NotConnected, "session ended"));
            }
        }
        Ok(())
    }

    /// Hang up. What was already handed over still goes, if the board takes
    /// it soon.
    pub fn close(&mut self) {
        // Without these the call's threads end by themselves...
        self.writer = None;
        let (_, nobody) = mpsc::channel();
        self.writer_rx = nobody;
        if self.events.take().is_none() {
            return; // closed before
        }
        // ...unless the board has one stuck.
        let (socket, running) = (self.socket.clone(), self.running.clone());
        thread::spawn(move || {
            let end = Instant::now() + GOODBYE;
            while running.strong_count() > 0 {
                if Instant::now() > end {
                    return socket.shut();
                }
                thread::sleep(Duration::from_millis(20));
            }
        });
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn listener() -> (TcpListener, u16) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        (l, port)
    }

    fn connected(port: u16) -> Connection {
        let secs = Duration::from_secs(5);
        let mut c = Connection::open("127.0.0.1".into(), port, secs, || {});
        until(5, || {
            c.poll().iter().any(|e| matches!(e, NetEvent::Connected))
        });
        c
    }

    fn until(secs: u64, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(secs);
        while !done() {
            assert!(Instant::now() < end, "it took more than {secs} s");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The review's report: a board that stops reading froze the window.
    #[test]
    fn a_board_that_never_reads_holds_nothing_up() {
        let (l, port) = listener();
        let mut c = connected(port);
        let board = l.accept().unwrap();
        let start = Instant::now();
        let mut refused = false;
        // More than any system's own buffers hold.
        for _ in 0..1000 {
            refused |= c.send(&[b'x'; 64 * 1024]).is_err();
        }
        assert!(refused, "what waits has a limit");
        assert!(c.waiting() <= MOST_WAITING + 64 * 1024);
        assert!(start.elapsed() < Duration::from_secs(2));
        // And hanging up ends the call, though its thread is stuck. (On
        // Windows that thread waits for the board: see `Socket::shut`.)
        let running = c.running.clone();
        c.close();
        assert!(start.elapsed() < Duration::from_secs(2));
        if cfg!(windows) {
            drop(board);
        }
        until(10, || running.strong_count() == 0);
        assert_eq!(c.waiting(), 0);
    }

    /// The same inside TLS, where one thread reads and writes.
    #[test]
    fn a_tls_board_that_never_reads_can_be_hung_up() {
        let (l, port) = listener();
        let front = crate::tls::test_board::front(&crate::tls::test_board::SELF_MADE, port);
        let wrap = Wrap {
            tls: Some(rustls::RootCertStore::empty()),
            websocket: None,
        };
        let secs = Duration::from_secs(5);
        let mut c = Connection::open_wrapped("127.0.0.1".into(), front, wrap, secs, || {});
        let mut up = false;
        until(5, || {
            for e in c.poll() {
                match e {
                    NetEvent::Ask(Question::Certificate { reply, .. }) => {
                        reply.send(true).unwrap();
                    }
                    NetEvent::Connected => up = true,
                    _ => {}
                }
            }
            up
        });
        let board = l.accept().unwrap();
        for _ in 0..1000 {
            let _ = c.send(&[b'x'; 64 * 1024]);
        }
        let running = c.running.clone();
        c.close();
        if cfg!(windows) {
            drop(board);
        }
        until(10, || running.strong_count() == 0);
    }

    /// What was typed just before hanging up still goes.
    #[test]
    fn the_last_words_arrive() {
        let (l, port) = listener();
        let mut c = connected(port);
        let (mut board, _) = l.accept().unwrap();
        let words = vec![b'g'; 200_000];
        c.send(&words).unwrap();
        c.close();
        drop(c);
        let mut heard = Vec::new();
        board.read_to_end(&mut heard).unwrap();
        assert_eq!(heard, words);
    }

    /// A board faster than the window waits; nothing it sent is lost.
    #[test]
    fn a_flood_waits_at_the_board() {
        const FLOOD: usize = 100 << 20;
        let (l, port) = listener();
        let mut c = connected(port);
        let (mut board, _) = l.accept().unwrap();
        let sent = Arc::new(AtomicUsize::new(0));
        let count = sent.clone();
        thread::spawn(move || {
            while count.load(Ordering::SeqCst) < FLOOD {
                if board.write_all(&[b'x'; 64 * 1024]).is_err() {
                    return;
                }
                count.fetch_add(64 * 1024, Ordering::SeqCst);
            }
        });
        // The window is busy with something else.
        let mut last = usize::MAX;
        until(20, || {
            thread::sleep(Duration::from_millis(300));
            let now = sent.load(Ordering::SeqCst);
            std::mem::replace(&mut last, now) == now
        });
        assert!(last < FLOOD / 2, "{last} bytes were taken in");
        let mut got = 0;
        until(30, || {
            let events = c.poll();
            assert!(events.len() <= EVENTS);
            for e in events {
                match e {
                    NetEvent::Data(b) => {
                        assert!(b.len() <= PIECE);
                        got += b.len();
                    }
                    NetEvent::Closed(_) => {}
                    _ => panic!("something else"),
                }
            }
            got == FLOOD
        });
    }
}
