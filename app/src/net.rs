//! Raw TCP connection on a background thread.
//!
//! Raw by default: bytes pass through untouched (Telnet is opt-in).
//! TODO: opt-in Telnet negotiation for BBSes that require it.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

/// Connect timeout.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(120);

pub enum NetEvent {
    Connected,
    Data(Vec<u8>),
    Closed(String),
    Failed(String),
}

pub struct Connection {
    writer: Option<TcpStream>,
    writer_rx: Receiver<TcpStream>,
    events: Receiver<NetEvent>,
}

impl Connection {
    /// Start connecting. `wake` is called whenever an event is queued
    /// (used to request a UI repaint).
    pub fn open(host: String, port: u16, wake: impl Fn() + Send + 'static) -> Connection {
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
                match TcpStream::connect_timeout(a, CONNECT_TIMEOUT) {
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
                    _ => "host name",
                };
                send(NetEvent::Failed(format!("Connection failed ({why})")));
                return;
            };
            s.set_nodelay(true).ok();
            let Ok(w) = s.try_clone() else { return };
            if wtx.send(w).is_err() {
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
            Some(w) => w.write_all(bytes),
            None => Ok(()),
        }
    }

    pub fn close(&mut self) {
        if let Some(w) = self.writer.take() {
            w.shutdown(Shutdown::Both).ok();
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}
