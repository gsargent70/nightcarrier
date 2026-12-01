//! A tiny "BBS" for testing NightCarrier's file transfers locally.
//!
//! ```sh
//! cargo run -p nightcarrier-transfer --example transfer_peer -- send FILE [--1k|--punter] [--telnet] [PORT]
//! cargo run -p nightcarrier-transfer --example transfer_peer -- recv OUTFILE [--punter] [--telnet] [PORT]
//! cargo run -p nightcarrier-transfer --example transfer_peer -- send 'FILE|FILE…' --multi [PORT]
//! cargo run -p nightcarrier-transfer --example transfer_peer -- recv OUTDIR --multi [PORT]
//! ```
//!
//! `--multi` runs a Multi-Punter batch: in `send` mode of the files listed
//! (separated by `|`), named after them in capitals (`.seq` files typed
//! SEQ); in `recv` mode each file is written into OUTDIR under its name.
//!
//! `--telnet` makes the peer behave like a Telnet BBS: it negotiates
//! BINARY/ECHO/SGA/TTYPE/NAWS, logs the client's terminal type and window
//! size, and escapes/unescapes `$FF` (IAC) in the data stream. The transfer
//! only starts once binary mode is agreed in both directions.
//!
//! Listens on 127.0.0.1:PORT (default 6465), accepts one connection, prints
//! a short prompt, then runs one XMODEM (default) or Punter transfer. In
//! `send` mode the peer is the sender (use NightCarrier's *Receive*); in
//! `recv` mode it is the receiver (use *Send*). Punter sends are typed SEQ
//! for `.seq` files, PRG otherwise.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use nightcarrier_transfer::{Status, Transfer, multi, punter};

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const BINARY: u8 = 0;
const ECHO: u8 = 1;
const SGA: u8 = 3;
const TTYPE: u8 = 24;
const NAWS: u8 = 31;

/// Minimal server-side Telnet: negotiates like a BBS and logs what the
/// client says. Deliberately independent of NightCarrier's client codec.
struct ServerTelnet {
    state: u8, // 0 data, 1 IAC, 2 verb, 3 SB, 4 SB-IAC
    verb: u8,
    sb: Vec<u8>,
    sent_do: [bool; 256],
    sent_will: [bool; 256],
    client_will: [bool; 256],
    client_do: [bool; 256],
}

impl ServerTelnet {
    fn new() -> Self {
        ServerTelnet {
            state: 0,
            verb: 0,
            sb: Vec::new(),
            sent_do: [false; 256],
            sent_will: [false; 256],
            client_will: [false; 256],
            client_do: [false; 256],
        }
    }

    fn hello(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for (v, o) in [
            (WILL, BINARY),
            (DO, BINARY),
            (WILL, ECHO),
            (WILL, SGA),
            (DO, TTYPE),
            (DO, NAWS),
        ] {
            if v == DO {
                self.sent_do[o as usize] = true
            } else {
                self.sent_will[o as usize] = true
            }
            out.extend_from_slice(&[IAC, v, o]);
        }
        out
    }

    fn binary(&self) -> bool {
        self.client_will[BINARY as usize] && self.client_do[BINARY as usize]
    }

    /// Returns (data, reply).
    fn decode(&mut self, input: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let (mut data, mut reply) = (Vec::new(), Vec::new());
        for &b in input {
            match self.state {
                0 => {
                    if b == IAC {
                        self.state = 1
                    } else {
                        data.push(b)
                    }
                }
                1 => match b {
                    IAC => {
                        data.push(IAC);
                        self.state = 0
                    }
                    WILL | WONT | DO | DONT => {
                        self.verb = b;
                        self.state = 2
                    }
                    SB => {
                        self.sb.clear();
                        self.state = 3
                    }
                    _ => self.state = 0,
                },
                2 => {
                    let o = b as usize;
                    match self.verb {
                        WILL => {
                            self.client_will[o] = true;
                            if !self.sent_do[o] {
                                let ok = matches!(b, BINARY | TTYPE | NAWS | SGA);
                                reply.extend_from_slice(&[IAC, if ok { DO } else { DONT }, b]);
                                self.sent_do[o] = true;
                            }
                            if b == TTYPE {
                                reply.extend_from_slice(&[IAC, SB, TTYPE, 1, IAC, SE]);
                            }
                        }
                        DO => {
                            self.client_do[o] = true;
                            if !self.sent_will[o] {
                                let ok = matches!(b, BINARY | ECHO | SGA);
                                reply.extend_from_slice(&[IAC, if ok { WILL } else { WONT }, b]);
                                self.sent_will[o] = true;
                            }
                        }
                        WONT => self.client_will[o] = false,
                        _ => self.client_do[o] = false,
                    }
                    self.state = 0;
                }
                3 => {
                    if b == IAC {
                        self.state = 4
                    } else {
                        self.sb.push(b)
                    }
                }
                _ => {
                    if b == SE {
                        match self.sb.first() {
                            Some(&TTYPE) if self.sb.get(1) == Some(&0) => eprintln!(
                                "transfer_peer: client terminal type {:?}",
                                String::from_utf8_lossy(&self.sb[2..])
                            ),
                            Some(&NAWS) if self.sb.len() >= 5 => eprintln!(
                                "transfer_peer: client window {}x{}",
                                u16::from_be_bytes([self.sb[1], self.sb[2]]),
                                u16::from_be_bytes([self.sb[3], self.sb[4]])
                            ),
                            _ => {}
                        }
                        self.state = 0;
                    } else {
                        self.sb.push(b);
                        self.state = 3;
                    }
                }
            }
        }
        (data, reply)
    }

    fn encode(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        for &b in data {
            out.push(b);
            if b == IAC {
                out.push(IAC);
            }
        }
        out
    }
}

/// The connection, raw or Telnet.
struct Line {
    sock: TcpStream,
    telnet: Option<ServerTelnet>,
}

impl Line {
    fn send(&mut self, data: &[u8]) {
        let wire = match &self.telnet {
            Some(_) => ServerTelnet::encode(data),
            None => data.to_vec(),
        };
        self.sock.write_all(&wire).ok();
    }

    /// Read some application data (empty on timeout); `None` when closed.
    fn recv(&mut self, buf: &mut [u8]) -> Option<Vec<u8>> {
        match self.sock.read(buf) {
            Ok(0) => None,
            Ok(n) => match &mut self.telnet {
                Some(t) => {
                    let (data, reply) = t.decode(&buf[..n]);
                    self.sock.write_all(&reply).ok();
                    Some(data)
                }
                None => Some(buf[..n].to_vec()),
            },
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                Some(Vec::new())
            }
            Err(e) => {
                eprintln!("transfer_peer: {e}");
                None
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = || -> ! {
        eprintln!(
            "usage: transfer_peer send FILE [--1k|--punter] [PORT] | recv OUTFILE [--punter] [PORT]"
        );
        std::process::exit(2)
    };
    let (mode, path) = match (args.first(), args.get(1)) {
        (Some(m), Some(p)) if m == "send" || m == "recv" => (m.clone(), p.clone()),
        _ => usage(),
    };
    let one_k = args.iter().any(|a| a == "--1k");
    let use_punter = args.iter().any(|a| a == "--punter");
    let use_telnet = args.iter().any(|a| a == "--telnet");
    let use_multi = args.iter().any(|a| a == "--multi");
    let proto = if use_multi {
        "Multi-Punter"
    } else if use_punter {
        "Punter"
    } else {
        "Xmodem"
    };
    let port: u16 = args
        .iter()
        .skip(2)
        .find_map(|a| a.parse().ok())
        .unwrap_or(6465);

    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    let line_kind = if use_telnet { "telnet" } else { "raw" };
    eprintln!("transfer_peer: listening on 127.0.0.1:{port} ({proto} {mode}, {line_kind})");
    let (sock, peer) = listener.accept().expect("accept");
    eprintln!("transfer_peer: connection from {peer}");
    sock.set_read_timeout(Some(Duration::from_millis(100))).ok();
    let mut line = Line {
        sock,
        telnet: use_telnet.then(ServerTelnet::new),
    };
    let mut buf = [0u8; 2048];
    if let Some(t) = &mut line.telnet {
        let hello = t.hello();
        line.sock.write_all(&hello).ok();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !line.telnet.as_ref().is_some_and(ServerTelnet::binary) && Instant::now() < deadline {
            if line.recv(&mut buf).is_none() {
                eprintln!("transfer_peer: client disconnected during negotiation");
                return;
            }
        }
        let ok = line.telnet.as_ref().is_some_and(ServerTelnet::binary);
        eprintln!(
            "transfer_peer: binary mode {}",
            if ok { "agreed both ways" } else { "NOT agreed" }
        );
    }

    let action = if mode == "send" {
        format!("READY TO SEND. START {} RECEIVE.\r", proto.to_uppercase())
    } else {
        format!("READY TO RECEIVE. START {} SEND.\r", proto.to_uppercase())
    };
    let mut prompt = vec![0x93, 0x05]; // CLR, white
    prompt.extend_from_slice(action.as_bytes());
    line.send(&prompt);

    // Wait for the client's first byte before starting, like a BBS that
    // asks "start your transfer now".
    let now = Instant::now();
    let (mut transfer, first) = match (mode.as_str(), use_punter) {
        ("send", _) if use_multi => {
            let files = path
                .split('|')
                .map(|p| {
                    let data = std::fs::read(p).expect("read file");
                    let base = std::path::Path::new(p)
                        .file_name()
                        .map_or(String::new(), |n| n.to_string_lossy().to_uppercase());
                    let (name, kind) = match base.strip_suffix(".SEQ") {
                        Some(stem) => (stem.to_string(), b'S'),
                        None => (base.trim_end_matches(".PRG").to_string(), b'P'),
                    };
                    eprintln!("transfer_peer: batch file {name} ({} bytes)", data.len());
                    multi::OutgoingFile {
                        name: name.into_bytes(),
                        kind,
                        data,
                    }
                })
                .collect();
            Transfer::multi_punter_send(files, now)
        }
        (_, _) if use_multi => (Transfer::multi_punter_receive(now), Vec::new()),
        ("send", false) => {
            let data = std::fs::read(&path).expect("read file");
            eprintln!("transfer_peer: sending {} bytes (1k: {one_k})", data.len());
            (Transfer::xmodem_send(data, one_k, now), Vec::new())
        }
        ("send", true) => {
            let data = std::fs::read(&path).expect("read file");
            let ty = if path.to_lowercase().ends_with(".seq") {
                punter::FILE_TYPE_SEQ
            } else {
                punter::FILE_TYPE_PRG
            };
            eprintln!("transfer_peer: sending {} bytes (type {ty})", data.len());
            (Transfer::punter_send(&data, ty, now), Vec::new())
        }
        (_, false) => Transfer::xmodem_receive(now),
        (_, true) => Transfer::punter_receive(now),
    };
    // In recv mode, give the user time to pick a file before handshaking.
    let mut pending_first = Some(first).filter(|f| !f.is_empty());
    let started = Instant::now();

    while !transfer.is_finished() {
        if let Some(f) = pending_first.take_if(|_| started.elapsed() > Duration::from_secs(1)) {
            line.send(&f);
        }
        match line.recv(&mut buf) {
            None => {
                eprintln!("transfer_peer: client disconnected");
                break;
            }
            Some(data) if !data.is_empty() => {
                let out = transfer.on_bytes(&data, Instant::now());
                line.send(&out);
                for f in transfer.take_punter_files() {
                    let name = String::from_utf8_lossy(&f.name).replace(['/', '\\'], "_");
                    let out = std::path::Path::new(&path).join(&name);
                    std::fs::write(&out, &f.data).expect("write output");
                    eprintln!(
                        "transfer_peer: wrote {} bytes to {}",
                        f.data.len(),
                        out.display()
                    );
                }
            }
            Some(_) => {}
        }
        if pending_first.is_none() {
            let out = transfer.poll(Instant::now());
            line.send(&out);
        }
    }
    eprintln!("transfer_peer: {}", transfer.progress_text());
    if mode == "recv" && !use_multi && transfer.status() == &Status::Complete {
        if let Some(ty) = transfer.file_type() {
            eprintln!("transfer_peer: file type {ty}");
        }
        let data = transfer.into_received(true).unwrap_or_default();
        std::fs::write(&path, &data).expect("write output");
        eprintln!("transfer_peer: wrote {} bytes to {path}", data.len());
    }
    line.send(b"\r\x05TRANSFER FINISHED.\r");
    std::thread::sleep(Duration::from_millis(500));
}
