//! Connections on a background thread: raw TCP (bytes pass through
//! untouched; Telnet is layered on top by the caller) or SSH (`ssh.rs`).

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
}

/// Where typed bytes go.
enum Writer {
    Tcp(TcpStream),
    Ssh(tokio::sync::mpsc::UnboundedSender<Vec<u8>>),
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
            let addrs: Vec<_> = match (host.as_str(), port).to_socket_addrs() {
                Ok(a) => a.collect(),
                Err(_) => {
                    send(NetEvent::Failed("Connection failed (host name)".into()));
                    return;
                }
            };
            let mut last = None;
            let mut stream = None;
            for a in &addrs {
                match TcpStream::connect_timeout(a, timeout) {
                    Ok(s) => {
                        stream = Some(s);
                        break;
                    }
                    Err(e) => last = Some(e),
                }
            }
            let Some(mut s) = stream else {
                let why = match last.map(|e| e.kind()) {
                    Some(io::ErrorKind::TimedOut) => "timeout",
                    Some(io::ErrorKind::ConnectionRefused) => "refused",
                    // No route, network down and the like (a name that
                    // doesn't resolve fails earlier, as "host name").
                    _ => "unreachable",
                };
                send(NetEvent::Failed(format!("Connection failed ({why})")));
                return;
            };
            s.set_nodelay(true).ok();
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
            None => Ok(()),
        }
    }

    pub fn close(&mut self) {
        match self.writer.take() {
            Some(Writer::Tcp(w)) => {
                w.shutdown(Shutdown::Both).ok();
            }
            // Dropping the sender ends the session.
            Some(Writer::Ssh(_)) | None => {}
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}
