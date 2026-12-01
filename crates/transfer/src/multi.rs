//! Multi-Punter: several files in one go over Punter (XFER-10).
//!
//! Before each file the sender sends a header: TABs (`$09`; CCGMS sends
//! 16, Image BBS 5), the file name, a comma and the type (`P`, `S` or `U`)
//! and CR. The receiver answers by starting an ordinary Punter receive
//! (its `GOO`), and the file follows as a normal Punter transfer. After
//! the last file the sender sends a header whose name is 16 Ctrl-D
//! (`$04`) bytes, which ends the batch:
//!
//! ```text
//! sender:   $09 ×16  "NAME,P"  $0D        receiver: GOO …(Punter)…
//! sender:   (about 2 s later) the next header, and so on
//! sender:   $09 ×16  $04 ×16  $0D        (end of batch)
//! ```
//!
//! The header parser follows CCGMS's multi-receive: after the first TAB,
//! TABs and NULs are skipped, up to 18 characters are read until CR, and
//! the line must end in `,X`; one starting with Ctrl-D ends the batch.
//! There's no error recovery at the file level: a failed file fails the
//! batch.

use crate::{Status, punter};

const TAB: u8 = 0x09;
const CR: u8 = 0x0D;
const EOT: u8 = 0x04;
/// Header TABs sent before each name.
pub const HEADER_TABS: usize = 16;
/// Longest name plus `,X` read from a header.
const MAX_HEADER: usize = 18;
/// Longest file name sent (a Commodore disk's limit).
pub const MAX_NAME: usize = 16;
/// Sender timeouts (of [`crate::TIMEOUT_MS`]) between repeats of an
/// unanswered header.
const HEADER_REPEAT: u32 = 3;

/// A parsed header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Header {
    /// The next file: its name (PETSCII) and type letter (`P`, `S`, `U`).
    File { name: Vec<u8>, kind: u8 },
    /// The end of the batch.
    End,
}

impl Header {
    /// The Punter file type a header's letter stands for.
    pub fn file_type(kind: u8) -> u8 {
        if kind & 0x7F == b'S' {
            punter::FILE_TYPE_SEQ
        } else {
            punter::FILE_TYPE_PRG
        }
    }
}

/// Reads headers out of a byte stream, one byte at a time.
#[derive(Clone, Debug, Default)]
pub struct HeaderParser {
    /// TABs seen in a row before the name started.
    tabs: usize,
    /// In the name (after the TABs).
    name: Option<Vec<u8>>,
}

impl HeaderParser {
    /// Feed one byte; returns a header when one is complete. `min_tabs`
    /// is how many TABs must start it (1 like CCGMS when a batch receive
    /// is running; more when spotting one in ordinary screen output).
    pub fn byte(&mut self, b: u8, min_tabs: usize) -> Option<Header> {
        match &mut self.name {
            None => match b {
                TAB => self.tabs += 1,
                0 if self.tabs > 0 => {}
                _ if self.tabs >= min_tabs => {
                    self.name = Some(Vec::new());
                    return self.byte(b, min_tabs);
                }
                _ => self.tabs = 0,
            },
            Some(name) => match b {
                0 => {}
                CR => return self.finish(),
                _ => {
                    name.push(b);
                    if name.len() >= MAX_HEADER {
                        return self.finish();
                    }
                }
            },
        }
        None
    }

    fn finish(&mut self) -> Option<Header> {
        let line = self.name.take().unwrap_or_default();
        self.tabs = 0;
        if line.first() == Some(&EOT) {
            return Some(Header::End);
        }
        match line.as_slice() {
            [name @ .., b',', kind]
                if !name.is_empty() && matches!(kind & 0x7F, b'P' | b'S' | b'U') =>
            {
                Some(Header::File {
                    name: name.to_vec(),
                    kind: kind & 0x7F,
                })
            }
            _ => None,
        }
    }
}

/// Look for a file header in screen output (at least two TABs, so a
/// stray TAB in text doesn't start a download). Returns the header and
/// where the bytes after it start.
pub fn spot(parser: &mut HeaderParser, bytes: &[u8]) -> Option<(Header, usize)> {
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(h @ Header::File { .. }) = parser.byte(b, 2) {
            return Some((h, i + 1));
        }
    }
    None
}

/// A header announcing `name` (PETSCII) with type letter `kind`.
pub fn header(name: &[u8], kind: u8) -> Vec<u8> {
    let mut out = vec![TAB; HEADER_TABS];
    out.extend_from_slice(&name[..name.len().min(MAX_NAME)]);
    out.push(b',');
    out.push(kind);
    out.push(CR);
    out
}

/// The header that ends a batch.
pub fn end_header() -> Vec<u8> {
    let mut out = vec![TAB; HEADER_TABS];
    out.extend_from_slice(&[EOT; 16]);
    out.push(CR);
    out
}

/// A file received in a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceivedFile {
    /// The name from the header, in PETSCII.
    pub name: Vec<u8>,
    /// Its type letter: `P`, `S` or `U`.
    pub kind: u8,
    pub data: Vec<u8>,
}

#[derive(Debug)]
enum RxState {
    WaitHeader(HeaderParser),
    Receiving {
        name: Vec<u8>,
        kind: u8,
        rx: punter::Receiver,
    },
}

/// Receives a batch: waits for each header, then the file.
#[derive(Debug)]
pub struct Receiver {
    state: RxState,
    done: Vec<ReceivedFile>,
    files: usize,
    bytes: usize,
    status: Status,
}

impl Default for Receiver {
    fn default() -> Self {
        Self::new()
    }
}

impl Receiver {
    pub fn new() -> Self {
        Receiver {
            state: RxState::WaitHeader(HeaderParser::default()),
            done: Vec::new(),
            files: 0,
            bytes: 0,
            status: Status::Handshaking,
        }
    }

    /// Start with a header already read (spotted in screen output).
    /// Returns the Punter receive's opening `GOO`.
    pub fn with_header(header: Header) -> (Self, Vec<u8>) {
        let mut rx = Receiver::new();
        let out = rx.on_header(header);
        (rx, out)
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Files finished since the last call.
    pub fn take_completed(&mut self) -> Vec<ReceivedFile> {
        std::mem::take(&mut self.done)
    }

    /// Files and bytes received so far.
    pub fn totals(&self) -> (usize, usize) {
        (self.files, self.bytes)
    }

    /// The file being received: its name and bytes so far.
    pub fn progress(&self) -> Option<(&[u8], usize)> {
        match &self.state {
            RxState::Receiving { name, rx, .. } => Some((name, rx.data().len())),
            RxState::WaitHeader(_) => None,
        }
    }

    fn on_header(&mut self, header: Header) -> Vec<u8> {
        match header {
            Header::End => {
                self.status = Status::Complete;
                Vec::new()
            }
            Header::File { name, kind } => {
                let mut rx = punter::Receiver::new();
                let out = rx.start();
                self.status = Status::Transferring;
                self.state = RxState::Receiving { name, kind, rx };
                out
            }
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut rest = input;
        while !rest.is_empty() && !self.status.is_finished() {
            match &mut self.state {
                RxState::WaitHeader(parser) => {
                    let (&b, tail) = rest.split_first().expect("not empty");
                    rest = tail;
                    if let Some(h) = parser.byte(b, 1) {
                        out.extend(self.on_header(h));
                    }
                }
                RxState::Receiving { rx, .. } => {
                    // A Punter receive keeps no bytes beyond its blocks, so
                    // the whole chunk goes to it; trailing S/B repeats after
                    // it finishes are skipped by the header parser.
                    out.extend(rx.on_bytes(rest));
                    rest = &[];
                    self.after_file();
                }
            }
        }
        out
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        let out = match &mut self.state {
            RxState::Receiving { rx, .. } => rx.on_timeout(),
            RxState::WaitHeader(_) => Vec::new(),
        };
        self.after_file();
        out
    }

    /// Move on when the current file has finished.
    fn after_file(&mut self) {
        let RxState::Receiving { rx, .. } = &self.state else {
            return;
        };
        match rx.status().clone() {
            Status::Complete => {
                let state = std::mem::replace(
                    &mut self.state,
                    RxState::WaitHeader(HeaderParser::default()),
                );
                if let RxState::Receiving { name, kind, rx } = state {
                    let data = rx.into_data();
                    self.files += 1;
                    self.bytes += data.len();
                    self.done.push(ReceivedFile { name, kind, data });
                }
            }
            Status::Failed(why) => self.status = Status::Failed(why),
            Status::CancelledByRemote => self.status = Status::CancelledByRemote,
            _ => {}
        }
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if !self.status.is_finished() {
            self.status = Status::CancelledByUser;
        }
        Vec::new()
    }
}

/// A file to send: its name (PETSCII), type letter and contents.
#[derive(Clone, Debug)]
pub struct OutgoingFile {
    pub name: Vec<u8>,
    pub kind: u8,
    pub data: Vec<u8>,
}

#[derive(Debug)]
enum TxState {
    /// Header sent, file going (or waiting for the receiver's GOO).
    Sending {
        tx: punter::Sender,
        answered: bool,
        quiet: u32,
    },
    /// Between files: the next header goes on the next timeout.
    Pause,
}

/// Sends a batch.
#[derive(Debug)]
pub struct Sender {
    files: std::collections::VecDeque<OutgoingFile>,
    current: Option<OutgoingFile>,
    state: TxState,
    sent_files: usize,
    sent_bytes: usize,
    total_files: usize,
    status: Status,
}

impl Sender {
    pub fn new(files: Vec<OutgoingFile>) -> Self {
        let total_files = files.len();
        Sender {
            files: files.into(),
            current: None,
            state: TxState::Pause,
            sent_files: 0,
            sent_bytes: 0,
            total_files,
            status: Status::Handshaking,
        }
    }

    /// The first header.
    pub fn start(&mut self) -> Vec<u8> {
        self.next()
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// `(files sent, files in all, the current file's name, bytes left in it)`.
    pub fn progress(&self) -> (usize, usize, Option<&[u8]>, usize) {
        let left = match &self.state {
            TxState::Sending { tx, .. } => tx.remaining(),
            TxState::Pause => 0,
        };
        (
            self.sent_files,
            self.total_files,
            self.current.as_ref().map(|f| f.name.as_slice()),
            left,
        )
    }

    /// Bytes of finished files.
    pub fn sent(&self) -> usize {
        self.sent_bytes
    }

    /// The next file's header, or the end of the batch.
    fn next(&mut self) -> Vec<u8> {
        match self.files.pop_front() {
            Some(f) => {
                let out = header(&f.name, f.kind);
                let tx = punter::Sender::new(&f.data, Header::file_type(f.kind));
                self.current = Some(f);
                self.state = TxState::Sending {
                    tx,
                    answered: false,
                    quiet: 0,
                };
                out
            }
            None => {
                self.current = None;
                self.status = Status::Complete;
                end_header()
            }
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let TxState::Sending { tx, answered, .. } = &mut self.state else {
            return Vec::new(); // leftovers from the last file
        };
        *answered = true;
        let out = tx.on_bytes(input);
        self.after_file();
        out
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        let out = match &mut self.state {
            TxState::Pause => return self.next(),
            TxState::Sending {
                tx,
                answered: false,
                quiet,
            } => {
                // Say it again until the receiver starts.
                *quiet += 1;
                let mut out = tx.on_timeout();
                if quiet.is_multiple_of(HEADER_REPEAT)
                    && let Some(f) = &self.current
                {
                    out.extend(header(&f.name, f.kind));
                }
                out
            }
            TxState::Sending { tx, .. } => tx.on_timeout(),
        };
        self.after_file();
        out
    }

    fn after_file(&mut self) {
        let TxState::Sending { tx, .. } = &self.state else {
            return;
        };
        match tx.status().clone() {
            Status::Complete => {
                self.sent_files += 1;
                self.sent_bytes += self.current.as_ref().map_or(0, |f| f.data.len());
                self.status = Status::Transferring;
                self.state = TxState::Pause;
            }
            Status::Failed(why) => self.status = Status::Failed(why),
            Status::CancelledByRemote => self.status = Status::CancelledByRemote,
            Status::Transferring => self.status = Status::Transferring,
            _ => {}
        }
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if !self.status.is_finished() {
            self.status = Status::CancelledByUser;
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(bytes: &[u8], min_tabs: usize) -> Vec<Header> {
        let mut p = HeaderParser::default();
        bytes.iter().filter_map(|&b| p.byte(b, min_tabs)).collect()
    }

    fn file(name: &[u8], kind: u8) -> Header {
        Header::File {
            name: name.to_vec(),
            kind,
        }
    }

    #[test]
    fn headers_parse_as_ccgms_reads_them() {
        assert_eq!(parse(&header(b"GAME", b'P'), 1), [file(b"GAME", b'P')]);
        // Image BBS's five TABs, NULs in between, shifted type letters.
        assert_eq!(
            parse(b"\t\t\0\t\t\tNOTES,\xD3\r", 1),
            [file(b"NOTES", b'S')]
        );
        assert_eq!(parse(&end_header(), 1), [Header::End]);
        // Not headers: no comma and type, unknown type, empty name.
        assert!(parse(b"\t\tHELLO\r", 1).is_empty());
        assert!(parse(b"\t\tHELLO,X\r", 1).is_empty());
        assert!(parse(b"\t\t,P\r", 1).is_empty());
        // Text without enough TABs in front isn't a header.
        assert!(parse(b"\tGAME,P\r", 2).is_empty());
        assert!(parse(b"GAME,P\r", 1).is_empty());
        // Too long: cut at 18 characters and checked there.
        assert!(parse(b"\t\tTHIS NAME IS FAR TOO LONG,P\r", 1).is_empty());
    }

    #[test]
    fn spotting_needs_two_tabs_and_crosses_chunks() {
        let mut p = HeaderParser::default();
        assert_eq!(spot(&mut p, b"hello\t\tGA"), None);
        assert_eq!(spot(&mut p, b"ME,P\rGOO"), Some((file(b"GAME", b'P'), 5)));
        assert_eq!(spot(&mut p, b"\tONE,P\r"), None);
        assert_eq!(spot(&mut p, &end_header()), None, "an end isn't a start");
    }

    #[test]
    fn header_bytes() {
        let h = header(b"A NAME THAT IS TOO LONG", b'S');
        assert_eq!(&h[..16], &[TAB; 16]);
        assert_eq!(&h[16..], b"A NAME THAT IS T,S\r");
        let e = end_header();
        assert_eq!(e.len(), 33);
        assert_eq!(&e[16..32], &[EOT; 16]);
    }

    /// Run a batch between our sender and receiver, with timeouts when
    /// both go quiet.
    fn run(files: Vec<OutgoingFile>) -> (Sender, Receiver, Vec<ReceivedFile>) {
        let mut tx = Sender::new(files);
        let mut rx = Receiver::new();
        let mut to_rx = tx.start();
        let mut got = Vec::new();
        for _ in 0..10_000 {
            let mut to_tx = rx.on_bytes(&to_rx);
            to_rx = tx.on_bytes(&to_tx);
            got.extend(rx.take_completed());
            if rx.status().is_finished() && tx.status().is_finished() {
                break;
            }
            if to_rx.is_empty() && to_tx.is_empty() {
                to_tx = rx.on_timeout();
                to_rx = tx.on_timeout();
                to_rx.extend(tx.on_bytes(&to_tx));
            }
        }
        (tx, rx, got)
    }

    #[test]
    fn a_batch_goes_through() {
        let a: Vec<u8> = (0..700).map(|i| i as u8).collect();
        let b = b"HELLO\r".to_vec();
        let (tx, rx, got) = run(vec![
            OutgoingFile {
                name: b"FIRST".to_vec(),
                kind: b'P',
                data: a.clone(),
            },
            OutgoingFile {
                name: b"SECOND".to_vec(),
                kind: b'S',
                data: b.clone(),
            },
            OutgoingFile {
                name: b"EMPTY".to_vec(),
                kind: b'P',
                data: Vec::new(),
            },
        ]);
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.status(), &Status::Complete);
        let names: Vec<_> = got.iter().map(|f| (f.name.as_slice(), f.kind)).collect();
        assert_eq!(
            names,
            [
                (&b"FIRST"[..], b'P'),
                (&b"SECOND"[..], b'S'),
                (&b"EMPTY"[..], b'P')
            ]
        );
        assert_eq!(got[0].data, a);
        assert_eq!(got[1].data, b);
        assert!(got[2].data.is_empty());
        assert_eq!(rx.totals(), (3, 706));
        assert_eq!(tx.sent(), 706);
    }

    #[test]
    fn an_empty_batch_just_ends() {
        let (tx, rx, got) = run(Vec::new());
        assert_eq!(
            (tx.status(), rx.status()),
            (&Status::Complete, &Status::Complete)
        );
        assert!(got.is_empty());
    }

    #[test]
    fn an_unanswered_header_is_repeated() {
        let mut tx = Sender::new(vec![OutgoingFile {
            name: b"X".to_vec(),
            kind: b'P',
            data: vec![1],
        }]);
        let first = tx.start();
        assert!(tx.on_timeout().is_empty());
        assert!(tx.on_timeout().is_empty());
        assert_eq!(tx.on_timeout(), first);
    }

    #[test]
    fn a_receive_can_start_from_a_spotted_header() {
        let (rx, out) = Receiver::with_header(file(b"GAME", b'P'));
        assert_eq!(out, punter::GOO);
        assert_eq!(rx.progress(), Some((&b"GAME"[..], 0)));
    }
}
