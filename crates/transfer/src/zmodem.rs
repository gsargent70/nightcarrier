//! ZMODEM receive and send (Chuck Forsberg's 1988 protocol, as spoken by
//! `lrzsz`, Synchronet, Mystic and the other PC BBS packages).
//!
//! Written from the public protocol description; see `docs/zmodem.md`.
//!
//! Both engines are sans-IO like the rest of this crate. The receiver
//! supports batches: each finished file is handed out by
//! [`Receiver::take_completed`] and the next one starts. Remote commands
//! (`ZCOMMAND`) are always refused, and received names are reduced to a bare
//! file name so a sender can't choose where a file lands.

use crate::{MAX_FILE, Status, TOO_LARGE};

// ------------------------------------------------------------- constants

pub const ZPAD: u8 = b'*';
pub const ZDLE: u8 = 0x18;
pub const ZBIN: u8 = b'A';
pub const ZHEX: u8 = b'B';
pub const ZBIN32: u8 = b'C';

// Frame types.
pub const ZRQINIT: u8 = 0;
pub const ZRINIT: u8 = 1;
pub const ZSINIT: u8 = 2;
pub const ZACK: u8 = 3;
pub const ZFILE: u8 = 4;
pub const ZSKIP: u8 = 5;
pub const ZNAK: u8 = 6;
pub const ZABORT: u8 = 7;
pub const ZFIN: u8 = 8;
pub const ZRPOS: u8 = 9;
pub const ZDATA: u8 = 10;
pub const ZEOF: u8 = 11;
pub const ZFERR: u8 = 12;
pub const ZCRC: u8 = 13;
pub const ZCHALLENGE: u8 = 14;
pub const ZCOMPL: u8 = 15;
pub const ZCAN: u8 = 16;
pub const ZFREECNT: u8 = 17;
pub const ZCOMMAND: u8 = 18;

// Subpacket ends (after ZDLE).
pub const ZCRCE: u8 = b'h';
pub const ZCRCG: u8 = b'i';
pub const ZCRCQ: u8 = b'j';
pub const ZCRCW: u8 = b'k';
const ZRUB0: u8 = b'l';
const ZRUB1: u8 = b'm';

// ZRINIT capability flags (ZF0).
pub const CANFDX: u8 = 0x01;
pub const CANOVIO: u8 = 0x02;
pub const CANFC32: u8 = 0x20;
pub const ESCCTL: u8 = 0x40;

const XON: u8 = 0x11;
const XOFF: u8 = 0x13;

/// The hex `ZRQINIT` header a sender opens with. Seeing it in the terminal
/// stream means the BBS has started a ZMODEM download.
pub const ZRQINIT_SIGNATURE: &[u8] = b"**\x18B00";
/// The hex `ZRINIT` header a receiver opens with: the BBS is waiting for an
/// upload.
pub const ZRINIT_SIGNATURE: &[u8] = b"**\x18B01";

/// Data per subpacket when sending.
pub const SUBPACKET: usize = 1024;
/// Unacknowledged bytes allowed in flight when sending.
pub const WINDOW: usize = 32 * 1024;
/// A subpacket asks for an acknowledgement every this many bytes.
const ACK_EVERY: usize = 8 * 1024;
/// Largest subpacket accepted (the spec allows 1024; be generous).
const MAX_SUBPACKET: usize = 8 * 1024;
/// Timeouts / errors in a row before giving up.
pub const MAX_ERRORS: u32 = 10;

/// What we send to abort: CANs to stop the other end, then backspaces to
/// clean up its command line (as `lrzsz` does).
pub const ABORT: [u8; 20] = [
    0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08,
    0x08, 0x08, 0x08, 0x08,
];

// ------------------------------------------------------------------ CRCs

/// CRC-16/XMODEM, as used by ZMODEM hex and `ZBIN` frames.
pub use crate::xmodem::crc16;

/// CRC-32 (IEEE 802.3), as used by `ZBIN32` frames.
pub fn crc32(data: &[u8]) -> u32 {
    !crc32_update(!0, data)
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc
}

// --------------------------------------------------------------- headers

/// A frame header: type plus four bytes, read as a little-endian position
/// or as flags (`ZF0` is the last byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub kind: u8,
    pub data: [u8; 4],
}

impl Header {
    pub fn pos(kind: u8, pos: u32) -> Header {
        Header {
            kind,
            data: pos.to_le_bytes(),
        }
    }

    pub fn flags(kind: u8, zf0: u8) -> Header {
        Header {
            kind,
            data: [0, 0, 0, zf0],
        }
    }

    pub fn position(&self) -> u32 {
        u32::from_le_bytes(self.data)
    }

    pub fn zf0(&self) -> u8 {
        self.data[3]
    }

    fn bytes(&self) -> [u8; 5] {
        let d = self.data;
        [self.kind, d[0], d[1], d[2], d[3]]
    }
}

fn hex_digit(n: u8) -> u8 {
    b"0123456789abcdef"[(n & 15) as usize]
}

fn push_hex(out: &mut Vec<u8>, b: u8) {
    out.push(hex_digit(b >> 4));
    out.push(hex_digit(b));
}

/// Encode a hex header (what receivers send, and senders' `ZRQINIT`).
pub fn hex_header(h: Header) -> Vec<u8> {
    let mut out = vec![ZPAD, ZPAD, ZDLE, ZHEX];
    let bytes = h.bytes();
    for b in bytes {
        push_hex(&mut out, b);
    }
    for b in crc16(&bytes).to_be_bytes() {
        push_hex(&mut out, b);
    }
    out.extend_from_slice(b"\r\n");
    if h.kind != ZFIN && h.kind != ZACK {
        out.push(XON);
    }
    out
}

/// Which characters the sender escapes.
#[derive(Clone, Copy, Debug, Default)]
struct Escaper {
    /// Escape every control character (the receiver's `ESCCTL`).
    all_controls: bool,
    last: u8,
}

impl Escaper {
    fn push(&mut self, out: &mut Vec<u8>, b: u8) {
        let esc = match b {
            ZDLE | 0x10 | 0x90 | XON | 0x91 | XOFF | 0x93 => true,
            // CR after '@' could read as a Telenet modem escape.
            0x0D | 0x8D => self.all_controls || self.last & 0x7F == b'@',
            _ => self.all_controls && b & 0x60 == 0,
        };
        if esc {
            out.push(ZDLE);
            out.push(b ^ 0x40);
        } else {
            out.push(b);
        }
        self.last = b;
    }

    fn extend(&mut self, out: &mut Vec<u8>, bytes: &[u8]) {
        for &b in bytes {
            self.push(out, b);
        }
    }
}

fn binary_header(h: Header, crc32_mode: bool, esc: &mut Escaper) -> Vec<u8> {
    let mut out = vec![ZPAD, ZDLE, if crc32_mode { ZBIN32 } else { ZBIN }];
    let bytes = h.bytes();
    esc.extend(&mut out, &bytes);
    if crc32_mode {
        esc.extend(&mut out, &crc32(&bytes).to_le_bytes());
    } else {
        esc.extend(&mut out, &crc16(&bytes).to_be_bytes());
    }
    out
}

fn subpacket(data: &[u8], end: u8, crc32_mode: bool, esc: &mut Escaper) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 8 + 8);
    esc.extend(&mut out, data);
    out.push(ZDLE);
    out.push(end);
    if crc32_mode {
        let crc = !crc32_update(crc32_update(!0, data), &[end]);
        esc.extend(&mut out, &crc.to_le_bytes());
    } else {
        let mut all = data.to_vec();
        all.push(end);
        esc.extend(&mut out, &crc16(&all).to_be_bytes());
    }
    if end == ZCRCW {
        out.push(XON);
    }
    out
}

// ---------------------------------------------------------------- parser

/// Something the parser recognised in the incoming stream.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Header(Header),
    /// A good data subpacket and how it ended (`ZCRCE`..`ZCRCW`).
    Data(Vec<u8>, u8),
    /// A damaged header or subpacket.
    Error,
    /// Five CANs in a row: the other end aborted.
    Cancel,
}

#[derive(Debug)]
enum PState {
    /// Between frames: looking for `ZPAD` [`ZPAD`] `ZDLE` format.
    Seek {
        pad: bool,
        zdle: bool,
    },
    Hex(Vec<u8>),
    Bin {
        crc32: bool,
        buf: Vec<u8>,
    },
    Sub {
        crc32: bool,
        data: Vec<u8>,
        end: Option<u8>,
        crc: Vec<u8>,
    },
}

/// Turns the raw byte stream into [`Event`]s. Headers announcing a data
/// subpacket (`ZFILE`, `ZDATA`, `ZSINIT`, `ZCOMMAND`) switch it to
/// subpacket mode, using the CRC width of that header.
#[derive(Debug)]
struct Parser {
    state: PState,
    /// The previous byte was ZDLE (inside binary data).
    esc: bool,
    cans: u32,
}

impl Parser {
    fn new() -> Parser {
        Parser {
            state: PState::Seek {
                pad: false,
                zdle: false,
            },
            esc: false,
            cans: 0,
        }
    }

    fn seek(&mut self) {
        self.state = PState::Seek {
            pad: false,
            zdle: false,
        };
        self.esc = false;
    }

    fn feed(&mut self, input: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        for &b in input {
            if b == ZDLE {
                self.cans += 1;
                if self.cans >= 5 {
                    self.cans = 0;
                    self.seek();
                    events.push(Event::Cancel);
                    continue;
                }
            } else {
                self.cans = 0;
            }
            if let Some(ev) = self.byte(b) {
                events.push(ev);
            }
        }
        events
    }

    /// Undo ZDLE escaping. `Ok(Some(b))` is a data byte, `Err(end)` a
    /// subpacket end, `Ok(None)` nothing yet (or an ignored flow-control
    /// byte). A bad escape comes back as `Err(0)`.
    fn unescape(&mut self, b: u8) -> Result<Option<u8>, u8> {
        if self.esc {
            self.esc = false;
            return match b {
                ZCRCE..=ZCRCW => Err(b),
                ZRUB0 => Ok(Some(0x7F)),
                ZRUB1 => Ok(Some(0xFF)),
                _ if b & 0x60 == 0x40 => Ok(Some(b ^ 0x40)),
                _ => Err(0),
            };
        }
        match b {
            ZDLE => {
                self.esc = true;
                Ok(None)
            }
            XON | XOFF | 0x91 | 0x93 => Ok(None),
            _ => Ok(Some(b)),
        }
    }

    fn byte(&mut self, b: u8) -> Option<Event> {
        match &mut self.state {
            PState::Seek { pad, zdle } => {
                match b {
                    ZPAD if !*zdle => *pad = true,
                    ZDLE if *pad => *zdle = true,
                    ZHEX if *zdle => self.state = PState::Hex(Vec::with_capacity(14)),
                    ZBIN | ZBIN32 if *zdle => {
                        self.state = PState::Bin {
                            crc32: b == ZBIN32,
                            buf: Vec::with_capacity(9),
                        };
                        self.esc = false;
                    }
                    _ => {
                        *pad = false;
                        *zdle = false;
                    }
                }
                None
            }
            PState::Hex(buf) => {
                let v = match b {
                    b'0'..=b'9' => b - b'0',
                    b'a'..=b'f' => b - b'a' + 10,
                    b'A'..=b'F' => b - b'A' + 10,
                    _ => {
                        self.seek();
                        return Some(Event::Error);
                    }
                };
                buf.push(v);
                if buf.len() < 14 {
                    return None;
                }
                let bytes: Vec<u8> = buf.chunks(2).map(|p| p[0] << 4 | p[1]).collect();
                let crc = u16::from_be_bytes([bytes[5], bytes[6]]);
                let ok = crc16(&bytes[..5]) == crc;
                let h = Header {
                    kind: bytes[0],
                    data: [bytes[1], bytes[2], bytes[3], bytes[4]],
                };
                Some(self.header_done(ok, h, false))
            }
            PState::Bin { .. } => {
                let v = match self.unescape(b) {
                    Ok(Some(v)) => v,
                    Ok(None) => return None,
                    Err(_) => {
                        self.seek();
                        return Some(Event::Error);
                    }
                };
                let PState::Bin { crc32: c32, buf } = &mut self.state else {
                    unreachable!()
                };
                let c32 = *c32;
                buf.push(v);
                if buf.len() < if c32 { 9 } else { 7 } {
                    return None;
                }
                let ok = if c32 {
                    crc32(&buf[..5]) == u32::from_le_bytes([buf[5], buf[6], buf[7], buf[8]])
                } else {
                    crc16(&buf[..5]) == u16::from_be_bytes([buf[5], buf[6]])
                };
                let h = Header {
                    kind: buf[0],
                    data: [buf[1], buf[2], buf[3], buf[4]],
                };
                Some(self.header_done(ok, h, c32))
            }
            PState::Sub { .. } => {
                let r = self.unescape(b);
                let PState::Sub {
                    crc32: c32,
                    data,
                    end,
                    crc,
                } = &mut self.state
                else {
                    unreachable!()
                };
                match (r, *end) {
                    (Ok(None), _) => None,
                    (Ok(Some(v)), None) => {
                        data.push(v);
                        if data.len() > MAX_SUBPACKET {
                            self.seek();
                            return Some(Event::Error);
                        }
                        None
                    }
                    (Err(e), None) if e != 0 => {
                        *end = Some(e);
                        None
                    }
                    (Ok(Some(v)), Some(e)) => {
                        crc.push(v);
                        let c32 = *c32;
                        if crc.len() < if c32 { 4 } else { 2 } {
                            return None;
                        }
                        let ok = if c32 {
                            let want = !crc32_update(crc32_update(!0, data), &[e]);
                            want == u32::from_le_bytes([crc[0], crc[1], crc[2], crc[3]])
                        } else {
                            let mut all = std::mem::take(data);
                            all.push(e);
                            let ok = crc16(&all) == u16::from_be_bytes([crc[0], crc[1]]);
                            all.pop();
                            *data = all;
                            ok
                        };
                        if !ok {
                            self.seek();
                            return Some(Event::Error);
                        }
                        let payload = std::mem::take(data);
                        if e == ZCRCG || e == ZCRCQ {
                            // another subpacket follows
                            *end = None;
                            crc.clear();
                        } else {
                            self.seek();
                        }
                        Some(Event::Data(payload, e))
                    }
                    _ => {
                        self.seek();
                        Some(Event::Error)
                    }
                }
            }
        }
    }

    fn header_done(&mut self, ok: bool, h: Header, crc32: bool) -> Event {
        if !ok {
            self.seek();
            return Event::Error;
        }
        if matches!(h.kind, ZFILE | ZDATA | ZSINIT | ZCOMMAND) {
            self.state = PState::Sub {
                crc32,
                data: Vec::new(),
                end: None,
                crc: Vec::new(),
            };
            self.esc = false;
        } else {
            self.seek();
        }
        Event::Header(h)
    }
}

// -------------------------------------------------------------- receiver

/// A file that arrived completely.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceivedFile {
    /// Safe bare file name (see [`safe_name`]).
    pub name: String,
    pub data: Vec<u8>,
}

/// Reduce a sender-supplied path to a bare, harmless file name: no
/// directories, no control characters, never `.`/`..`/hidden, and not
/// empty.
pub fn safe_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\', ':']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .trim_start_matches('.')
        .chars()
        .take(200)
        .collect();
    if cleaned.is_empty() {
        "download".into()
    } else {
        cleaned
    }
}

#[derive(Debug)]
struct Incoming {
    name: String,
    size: Option<u64>,
    data: Vec<u8>,
}

/// ZMODEM receiver.
#[derive(Debug)]
pub struct Receiver {
    parser: Parser,
    status: Status,
    /// What the last ZFILE/ZDATA set up.
    current: Option<Incoming>,
    /// Ignore data until a ZDATA header at our position (after ZRPOS).
    resyncing: bool,
    /// Expecting the subpacket after this header type.
    after: Option<u8>,
    completed: Vec<ReceivedFile>,
    files_done: usize,
    bytes_done: u64,
    errors: u32,
    last_sent: Vec<u8>,
    /// Largest file kept ([`MAX_FILE`]; lower in tests).
    limit: usize,
}

impl Default for Receiver {
    fn default() -> Self {
        Receiver::new()
    }
}

impl Receiver {
    pub fn new() -> Receiver {
        Receiver {
            parser: Parser::new(),
            status: Status::Handshaking,
            current: None,
            resyncing: false,
            after: None,
            completed: Vec::new(),
            files_done: 0,
            bytes_done: 0,
            errors: 0,
            last_sent: Vec::new(),
            limit: MAX_FILE,
        }
    }

    /// Our opening `ZRINIT`.
    pub fn start(&mut self) -> Vec<u8> {
        self.zrinit()
    }

    fn zrinit(&mut self) -> Vec<u8> {
        self.send(Header::flags(ZRINIT, CANFDX | CANOVIO | CANFC32))
    }

    fn send(&mut self, h: Header) -> Vec<u8> {
        let out = hex_header(h);
        self.last_sent = out.clone();
        out
    }

    fn offset(&self) -> u32 {
        self.current.as_ref().map_or(0, |f| f.data.len() as u32)
    }

    fn zrpos(&mut self) -> Vec<u8> {
        self.resyncing = true;
        let pos = self.offset();
        self.send(Header::pos(ZRPOS, pos))
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Files finished since the last call.
    pub fn take_completed(&mut self) -> Vec<ReceivedFile> {
        std::mem::take(&mut self.completed)
    }

    /// Name, bytes so far and announced size of the file in progress.
    pub fn progress(&self) -> Option<(&str, u64, Option<u64>)> {
        self.current
            .as_ref()
            .map(|f| (f.name.as_str(), f.data.len() as u64, f.size))
    }

    /// Files and bytes completed so far.
    pub fn totals(&self) -> (usize, u64) {
        (self.files_done, self.bytes_done)
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        ABORT.to_vec()
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.errors += 1;
        if self.errors > MAX_ERRORS {
            self.status = Status::Failed("no response");
            return ABORT.to_vec();
        }
        if self.current.is_some() {
            self.zrpos()
        } else {
            self.last_sent.clone()
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for ev in self.parser.feed(input) {
            if self.status.is_finished() {
                break;
            }
            out.extend(self.event(ev));
        }
        out
    }

    fn event(&mut self, ev: Event) -> Vec<u8> {
        match ev {
            Event::Cancel => {
                self.status = Status::CancelledByRemote;
                Vec::new()
            }
            Event::Error => {
                self.errors += 1;
                if self.errors > MAX_ERRORS {
                    self.status = Status::Failed("too many errors");
                    return ABORT.to_vec();
                }
                self.after = None;
                if self.current.is_some() {
                    self.zrpos()
                } else {
                    self.send(Header::pos(ZNAK, 0))
                }
            }
            Event::Header(h) => self.header(h),
            Event::Data(data, end) => self.data(data, end),
        }
    }

    fn header(&mut self, h: Header) -> Vec<u8> {
        self.after = None;
        match h.kind {
            ZRQINIT => self.zrinit(),
            ZSINIT | ZFILE | ZCOMMAND => {
                self.after = Some(h.kind);
                Vec::new()
            }
            ZDATA => {
                if self.current.is_none() {
                    return self.zrinit();
                }
                self.status = Status::Transferring;
                if h.position() == self.offset() {
                    self.resyncing = false;
                    self.after = Some(ZDATA);
                    Vec::new()
                } else if self.resyncing {
                    Vec::new() // already asked; wait for the right ZDATA
                } else {
                    self.zrpos()
                }
            }
            ZEOF => {
                if self.current.is_none() || h.position() != self.offset() {
                    return Vec::new(); // stale; the sender will resend
                }
                let f = self.current.take().expect("current file");
                self.files_done += 1;
                self.bytes_done += f.data.len() as u64;
                self.completed.push(ReceivedFile {
                    name: f.name,
                    data: f.data,
                });
                self.errors = 0;
                self.zrinit()
            }
            ZFIN => {
                self.status = Status::Complete;
                self.send(Header::pos(ZFIN, 0))
            }
            ZFREECNT => self.send(Header::pos(ZACK, 0)),
            ZCHALLENGE => self.send(Header {
                kind: ZACK,
                data: h.data,
            }),
            ZCAN | ZABORT => {
                self.status = Status::CancelledByRemote;
                Vec::new()
            }
            ZNAK => self.last_sent.clone(),
            _ => Vec::new(),
        }
    }

    fn data(&mut self, data: Vec<u8>, end: u8) -> Vec<u8> {
        match self.after {
            Some(ZFILE) => {
                self.after = None;
                let (name, size) = parse_file_info(&data);
                self.current = Some(Incoming {
                    name,
                    size,
                    data: Vec::new(),
                });
                self.status = Status::Transferring;
                self.resyncing = false;
                self.send(Header::pos(ZRPOS, 0))
            }
            Some(ZSINIT) => {
                self.after = None;
                self.send(Header::pos(ZACK, 1))
            }
            Some(ZCOMMAND) => {
                // Never run commands sent by the other end.
                self.after = None;
                self.send(Header::pos(ZCOMPL, 1))
            }
            Some(ZDATA) if !self.resyncing => {
                let limit = self.limit;
                let Some(f) = &mut self.current else {
                    return Vec::new();
                };
                if f.data.len() + data.len() > limit {
                    self.status = Status::Failed(TOO_LARGE);
                    return ABORT.to_vec();
                }
                f.data.extend_from_slice(&data);
                self.errors = 0;
                let pos = f.data.len() as u32;
                if end == ZCRCE || end == ZCRCW {
                    self.after = None;
                }
                if end == ZCRCQ || end == ZCRCW {
                    self.send(Header::pos(ZACK, pos))
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }
}

/// `name NUL size mtime mode serial files-left bytes-left NUL`.
fn parse_file_info(data: &[u8]) -> (String, Option<u64>) {
    let mut parts = data.splitn(2, |&b| b == 0);
    let name = String::from_utf8_lossy(parts.next().unwrap_or(&[])).into_owned();
    let rest = parts.next().unwrap_or(&[]);
    let rest = rest.split(|&b| b == 0).next().unwrap_or(&[]);
    let size = std::str::from_utf8(rest)
        .ok()
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok());
    (safe_name(&name), size)
}

// ---------------------------------------------------------------- sender

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TxState {
    /// Sent ZRQINIT; waiting for ZRINIT.
    Init,
    /// Sent ZFILE; waiting for ZRPOS (or ZSKIP).
    FileOffered,
    /// Streaming data.
    Sending,
    /// Sent ZEOF; waiting for ZRINIT.
    Eof,
    /// Sent ZFIN; waiting for ZFIN.
    Fin,
}

/// ZMODEM sender for one file.
#[derive(Debug)]
pub struct Sender {
    parser: Parser,
    status: Status,
    state: TxState,
    name: String,
    data: Vec<u8>,
    /// Next byte to send.
    pos: usize,
    /// Highest position the receiver has acknowledged.
    acked: usize,
    crc32: bool,
    esc: Escaper,
    errors: u32,
    last_sent: Vec<u8>,
    /// The receiver turned the file down (ZSKIP).
    skipped: bool,
}

impl Sender {
    pub fn new(name: &str, data: Vec<u8>) -> Sender {
        Sender {
            parser: Parser::new(),
            status: Status::Handshaking,
            state: TxState::Init,
            name: safe_name(name),
            data,
            pos: 0,
            acked: 0,
            crc32: false,
            esc: Escaper::default(),
            errors: 0,
            skipped: false,
            last_sent: Vec::new(),
        }
    }

    /// `rz` + CR to start a waiting shell's receiver, then ZRQINIT.
    pub fn start(&mut self) -> Vec<u8> {
        let mut out = b"rz\r".to_vec();
        out.extend(self.hex(Header::pos(ZRQINIT, 0)));
        out
    }

    fn hex(&mut self, h: Header) -> Vec<u8> {
        let out = hex_header(h);
        self.last_sent = out.clone();
        out
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// The receiver turned the file down: the transfer ended in order,
    /// and the file didn't go.
    pub fn skipped(&self) -> bool {
        self.skipped
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn sent(&self) -> usize {
        self.acked.min(self.data.len())
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.sent()
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        ABORT.to_vec()
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.errors += 1;
        if self.errors > MAX_ERRORS {
            self.status = Status::Failed("no response");
            return ABORT.to_vec();
        }
        match self.state {
            // Some receivers never ACK ZCRCQ; keep going.
            TxState::Sending => {
                self.acked = self.pos;
                self.stream()
            }
            _ => self.last_sent.clone(),
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for ev in self.parser.feed(input) {
            if self.status.is_finished() {
                break;
            }
            out.extend(self.event(ev));
        }
        out
    }

    fn event(&mut self, ev: Event) -> Vec<u8> {
        let h = match ev {
            Event::Cancel => {
                self.status = Status::CancelledByRemote;
                return Vec::new();
            }
            Event::Header(h) => h,
            Event::Error | Event::Data(..) => return Vec::new(),
        };
        match (h.kind, self.state) {
            (ZRINIT, TxState::Init) => {
                let flags = h.zf0();
                self.crc32 = flags & CANFC32 != 0;
                self.esc.all_controls = flags & ESCCTL != 0;
                self.offer_file()
            }
            (ZRINIT, TxState::Eof) | (ZSKIP, TxState::FileOffered | TxState::Sending) => {
                self.skipped |= h.kind == ZSKIP;
                self.acked = self.data.len();
                self.state = TxState::Fin;
                self.hex(Header::pos(ZFIN, 0))
            }
            // Receivers repeat ZRINIT while starting up (once on their own,
            // once for our ZRQINIT). Answering both would offer the file
            // twice and restart the stream; a lost ZFILE is resent on timeout.
            (ZRINIT, TxState::FileOffered) => Vec::new(),
            (ZRPOS, TxState::FileOffered | TxState::Sending | TxState::Eof) => {
                let pos = (h.position() as usize).min(self.data.len());
                self.pos = pos;
                self.acked = pos;
                self.state = TxState::Sending;
                self.status = Status::Transferring;
                self.errors = 0;
                let mut out =
                    binary_header(Header::pos(ZDATA, pos as u32), self.crc32, &mut self.esc);
                out.extend(self.stream());
                out
            }
            (ZACK, TxState::Sending) => {
                let pos = h.position() as usize;
                if pos > self.acked && pos <= self.pos {
                    self.acked = pos;
                    self.errors = 0;
                }
                self.stream()
            }
            (ZFIN, TxState::Fin) => {
                self.status = Status::Complete;
                b"OO".to_vec()
            }
            (ZNAK, _) => self.last_sent.clone(),
            (ZCAN | ZABORT | ZFERR, _) => {
                self.status = Status::CancelledByRemote;
                Vec::new()
            }
            (ZCRC, _) => {
                let crc = crc32(&self.data);
                self.hex(Header::pos(ZCRC, crc))
            }
            _ => Vec::new(),
        }
    }

    fn offer_file(&mut self) -> Vec<u8> {
        self.state = TxState::FileOffered;
        // ZF0 = ZCBIN (binary file).
        let mut out = binary_header(Header::flags(ZFILE, 1), self.crc32, &mut self.esc);
        let mut info = self.name.as_bytes().to_vec();
        info.push(0);
        info.extend(format!("{} 0 100644 0 1 {}", self.data.len(), self.data.len()).bytes());
        info.push(0);
        out.extend(subpacket(&info, ZCRCW, self.crc32, &mut self.esc));
        self.last_sent = out.clone();
        out
    }

    /// Send data subpackets until the window is full or the file ends.
    fn stream(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.state != TxState::Sending {
            return out;
        }
        while self.pos < self.data.len() && self.pos - self.acked < WINDOW {
            let end_at = (self.pos + SUBPACKET).min(self.data.len());
            let chunk = &self.data[self.pos..end_at];
            let last = end_at == self.data.len();
            let crossed = (self.pos / ACK_EVERY) != (end_at / ACK_EVERY);
            let end = if last {
                ZCRCE
            } else if crossed {
                ZCRCQ
            } else {
                ZCRCG
            };
            out.extend(subpacket(chunk, end, self.crc32, &mut self.esc));
            self.pos = end_at;
        }
        if self.pos == self.data.len() {
            if self.data.is_empty() {
                out.extend(subpacket(&[], ZCRCE, self.crc32, &mut self.esc));
            }
            self.state = TxState::Eof;
            let eof = binary_header(
                Header::pos(ZEOF, self.data.len() as u32),
                self.crc32,
                &mut self.esc,
            );
            self.last_sent = eof.clone();
            out.extend(eof);
        }
        out
    }
}

// ----------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn data(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 7 + i / 251) as u8).collect()
    }

    /// Run a sender and receiver against each other, optionally mangling
    /// what the sender transmits.
    fn run(file: &[u8], mangle: impl FnMut(usize, Vec<u8>) -> Vec<u8>) -> (Receiver, Sender) {
        run_with(Receiver::new(), file, mangle)
    }

    fn run_with(
        mut rx: Receiver,
        file: &[u8],
        mut mangle: impl FnMut(usize, Vec<u8>) -> Vec<u8>,
    ) -> (Receiver, Sender) {
        let mut tx = Sender::new("TEST.ZIP", file.to_vec());
        let mut to_rx = tx.start();
        let mut to_tx = rx.start();
        for round in 0..2000 {
            let r = rx.on_bytes(&mangle(round, to_rx));
            let mut t = tx.on_bytes(&to_tx);
            to_tx = r;
            if t.is_empty() && to_tx.is_empty() && !tx.status().is_finished() {
                t = tx.on_timeout();
                if t.is_empty() {
                    to_tx = rx.on_timeout();
                }
            }
            to_rx = t;
            if rx.status().is_finished() && tx.status().is_finished() {
                break;
            }
        }
        (rx, tx)
    }

    #[test]
    fn oversized_file_is_refused() {
        let mut rx = Receiver::new();
        rx.limit = 5000;
        let (rx, tx) = run_with(rx, &data(20_000), |_, b| b);
        assert_eq!(rx.status(), &Status::Failed(TOO_LARGE));
        assert!(rx.progress().map_or(0, |p| p.1) <= 5000);
        assert!(tx.status().is_finished(), "the sender was cancelled");
    }

    #[test]
    fn crc32_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn hex_header_matches_lrzsz() {
        // lrzsz's opening ZRQINIT.
        assert_eq!(
            hex_header(Header::pos(ZRQINIT, 0)),
            b"**\x18B00000000000000\r\n\x11"
        );
        assert!(hex_header(Header::pos(ZRQINIT, 0)).starts_with(ZRQINIT_SIGNATURE));
        assert!(hex_header(Header::flags(ZRINIT, 0x23)).starts_with(ZRINIT_SIGNATURE));
        // ZFIN carries no XON.
        assert_eq!(
            hex_header(Header::pos(ZFIN, 0)),
            b"**\x18B0800000000022d\r\n"
        );
    }

    #[test]
    fn parser_reads_hex_and_binary_headers() {
        let mut p = Parser::new();
        let h = Header::pos(ZRPOS, 0x1234);
        assert_eq!(p.feed(&hex_header(h)), [Event::Header(h)]);
        for c32 in [false, true] {
            let mut esc = Escaper::default();
            // A position full of bytes that need escaping.
            let h = Header::pos(ZEOF, 0x1118_1311);
            assert_eq!(p.feed(&binary_header(h, c32, &mut esc)), [Event::Header(h)]);
        }
    }

    #[test]
    fn parser_reads_subpackets_with_escapes() {
        let all: Vec<u8> = (0..=255).collect();
        for c32 in [false, true] {
            let mut esc = Escaper {
                all_controls: true,
                last: 0,
            };
            let mut stream = binary_header(Header::pos(ZDATA, 0), c32, &mut esc);
            stream.extend(subpacket(&all, ZCRCG, c32, &mut esc));
            stream.extend(subpacket(b"end", ZCRCE, c32, &mut esc));
            let mut p = Parser::new();
            let evs = p.feed(&stream);
            assert_eq!(
                evs,
                [
                    Event::Header(Header::pos(ZDATA, 0)),
                    Event::Data(all.clone(), ZCRCG),
                    Event::Data(b"end".to_vec(), ZCRCE),
                ]
            );
        }
    }

    #[test]
    fn five_cans_cancel() {
        let mut rx = Receiver::new();
        rx.start();
        rx.on_bytes(&[ZDLE; 5]);
        assert_eq!(rx.status(), &Status::CancelledByRemote);
    }

    #[test]
    fn transfers_files_of_many_sizes() {
        for n in [0, 1, 1023, 1024, 1025, 8192, 40_000, 100_003] {
            let file = data(n);
            let (mut rx, tx) = run(&file, |_, b| b);
            assert_eq!(tx.status(), &Status::Complete, "size {n}");
            assert_eq!(rx.status(), &Status::Complete, "size {n}");
            let got = rx.take_completed();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].name, "TEST.ZIP");
            assert_eq!(got[0].data, file, "size {n}");
        }
    }

    #[test]
    fn recovers_from_corruption() {
        let file = data(60_000);
        // Flip a byte in a few of the data bursts.
        let (mut rx, tx) = run(&file, |round, mut b| {
            if round % 3 == 2 && b.len() > 500 {
                b[400] ^= 0x01;
            }
            b
        });
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.status(), &Status::Complete);
        assert_eq!(rx.take_completed()[0].data, file);
    }

    #[test]
    fn recovers_from_a_lost_burst() {
        let file = data(70_000);
        // Half a burst goes missing.
        let (mut rx, tx) = run(&file, |round, mut b| {
            if round == 4 {
                b.truncate(b.len() / 2);
            }
            b
        });
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.take_completed()[0].data, file);
    }

    #[test]
    fn names_are_made_safe() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\DOS\\GAME.ZIP"), "GAME.ZIP");
        assert_eq!(safe_name(".bashrc"), "bashrc");
        assert_eq!(safe_name(".."), "download");
        assert_eq!(safe_name("a\x07b\nc"), "abc");
        assert_eq!(safe_name(""), "download");
    }

    #[test]
    fn file_info_is_parsed() {
        assert_eq!(
            parse_file_info(b"dir/FILE.TXT\x00123 14530167520 100644 0 1 123\x00"),
            ("FILE.TXT".to_string(), Some(123))
        );
        assert_eq!(parse_file_info(b"X\x00"), ("X".to_string(), None));
    }

    #[test]
    fn commands_are_refused() {
        let mut rx = Receiver::new();
        rx.start();
        let mut esc = Escaper::default();
        let mut s = binary_header(Header::pos(ZCOMMAND, 0), false, &mut esc);
        s.extend(subpacket(b"rm -rf ~\0", ZCRCW, false, &mut esc));
        let out = rx.on_bytes(&s);
        assert_eq!(out, hex_header(Header::pos(ZCOMPL, 1)));
        assert!(rx.take_completed().is_empty());
    }

    #[test]
    fn batch_of_two_files() {
        // Hand-drive a sender per file through one receiver.
        let mut rx = Receiver::new();
        let mut to_tx = rx.start();
        let files = [data(3000), data(5)];
        for (i, f) in files.iter().enumerate() {
            let mut tx = Sender::new(&format!("F{i}"), f.clone());
            let mut to_rx = tx.start();
            for _ in 0..200 {
                let r = rx.on_bytes(&to_rx);
                to_rx = tx.on_bytes(&to_tx);
                to_tx = r;
                // Stop this sender once it would send ZFIN (file done).
                if tx.state == TxState::Fin {
                    break;
                }
            }
        }
        let got = rx.take_completed();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].data, files[0]);
        assert_eq!(
            (got[1].name.as_str(), got[1].data.as_slice()),
            ("F1", &files[1][..])
        );
    }
}
