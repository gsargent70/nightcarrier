//! Connections on a background thread: raw TCP (bytes pass through
//! untouched; Telnet is layered on top by the caller), TCP inside TLS
//! (`tls.rs`, CONN-12) or SSH (`ssh.rs`).

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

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
    Tcp(TcpStream),
    Ssh(tokio::sync::mpsc::UnboundedSender<Vec<u8>>),
    /// A connection thread that owns its stream (TLS) and writes what
    /// arrives here.
    Thread(mpsc::Sender<Vec<u8>>),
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
    events: Receiver<NetEvent>,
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
        let (tx, events) = mpsc::channel();
        let (wtx, writer_rx) = mpsc::channel();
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
            let Ok(w) = s.try_clone() else { return };
            if wtx.send(Writer::Tcp(w)).is_err() {
                return; // UI side went away (cancelled)
            }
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
        });
        Connection {
            writer: None,
            writer_rx,
            events,
        }
    }

    /// Start Telnet over TLS (CONN-12): connect, shake hands, ask about a
    /// certificate no authority in `roots` vouches for (the app answers
    /// at once for one already trusted), then pass bytes both ways.
    pub fn open_tls(
        host: String,
        port: u16,
        roots: rustls::RootCertStore,
        timeout: Duration,
        wake: impl Fn() + Send + 'static,
    ) -> Connection {
        let (tx, events) = mpsc::channel();
        let (wtx, writer_rx) = mpsc::channel();
        thread::spawn(move || {
            let send = |ev| {
                let ok = tx.send(ev).is_ok();
                wake();
                ok
            };
            let s = match dial(&host, port, timeout) {
                Ok(s) => s,
                Err(why) => {
                    send(NetEvent::Failed(why));
                    return;
                }
            };
            let (mut stream, seen) = match crate::tls::handshake(s, &host, roots, timeout) {
                Ok(t) => t,
                Err(why) => {
                    send(NetEvent::Failed(format!("Connection failed (TLS: {why})")));
                    return;
                }
            };
            if !seen.authority {
                let (reply, answer) = tokio::sync::oneshot::channel();
                let asked = send(NetEvent::Ask(Question::Certificate {
                    fingerprint: seen.fingerprint,
                    reply,
                }));
                // No answer (the call was cancelled) counts as no.
                if !asked || answer.blocking_recv() != Ok(true) {
                    stream.conn.send_close_notify();
                    let _ = stream.flush();
                    return;
                }
            }
            stream.sock.set_read_timeout(Some(crate::tls::POLL)).ok();
            let (out_tx, out_rx) = mpsc::channel();
            if wtx.send(Writer::Thread(out_tx)).is_err() || !send(NetEvent::Connected) {
                return;
            }
            match crate::tls::pump(&mut stream, &out_rx, |b| send(NetEvent::Data(b))) {
                Ok(()) => {
                    stream.conn.send_close_notify();
                    let _ = stream.flush();
                }
                Err(why) => {
                    send(NetEvent::Closed(format!("Disconnected ({why})")));
                }
            }
        });
        Connection {
            writer: None,
            writer_rx,
            events,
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
        let (tx, events) = mpsc::channel();
        let (wtx, writer_rx) = mpsc::channel();
        let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
        wtx.send(Writer::Ssh(out_tx)).ok();
        let tx = std::sync::Mutex::new(tx);
        let send: crate::ssh::Send = std::sync::Arc::new(move |ev| {
            let ok = tx.lock().is_ok_and(|tx| tx.send(ev).is_ok());
            wake();
            ok
        });
        thread::spawn(move || {
            crate::ssh::run(host, port, params, timeout, send, out_rx);
        });
        Connection {
            writer: None,
            writer_rx,
            events,
        }
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        if self.writer.is_none()
            && let Ok(w) = self.writer_rx.try_recv()
        {
            self.writer = Some(w);
        }
        self.events.try_iter().collect()
    }

    pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        match &mut self.writer {
            Some(Writer::Tcp(w)) => w.write_all(bytes),
            Some(Writer::Ssh(out)) => out
                .send(bytes.to_vec())
                .map_err(|_| io::Error::new(io::ErrorKind::NotConnected, "session ended")),
            Some(Writer::Thread(out)) => out
                .send(bytes.to_vec())
                .map_err(|_| io::Error::new(io::ErrorKind::NotConnected, "session ended")),
            None => Ok(()),
        }
    }

    pub fn close(&mut self) {
        match self.writer.take() {
            Some(Writer::Tcp(w)) => {
                w.shutdown(Shutdown::Both).ok();
            }
            // Dropping the sender ends the session.
            Some(Writer::Ssh(_) | Writer::Thread(_)) | None => {}
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}
