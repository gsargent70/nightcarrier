//! YMODEM batch and YMODEM-G (XFER-11).
//!
//! YMODEM is XMODEM-1K with CRC plus a block 0 before each file carrying
//! its name and size, so several files go in one batch:
//!
//! ```text
//! receiver: C                         (G for YMODEM-G)
//! sender:   block 0: "NAME\0SIZE …\0" (128 bytes)      receiver: ACK C
//! sender:   blocks 1, 2, … (1024 or 128 bytes)         receiver: ACK each (not in G)
//! sender:   EOT                       receiver: NAK
//! sender:   EOT                       receiver: ACK C  (next file's block 0)
//! sender:   block 0 with an empty name: the batch ends  receiver: ACK
//! ```
//!
//! YMODEM-G streams the blocks without waiting for ACKs, so it's only for
//! error-free lines (like Telnet or SSH); any error cancels the transfer.
//! Checked against lrzsz's `sb` / `rb` (see `examples/ymodem_lrzsz.rs`).

use crate::xmodem::{
    ACK, CAN, CRC_REQUEST, EOT, MAX_ERRORS, NAK, ONE_K_THRESHOLD, SOH, STX, crc16,
};
use crate::{MAX_FILE, Status, TOO_LARGE};

/// The YMODEM-G request.
pub const G_REQUEST: u8 = b'G';
const CANCEL: [u8; 2] = [CAN, CAN];
/// Handshake tries before giving up.
const MAX_HANDSHAKES: u32 = 30;
/// How much of a YMODEM-G file is handed over at once.
const PIECE: usize = 16 * 1024;

/// How many timeouts to wait for the answer to a YMODEM-G file. All of it
/// has been handed over by then, but much may still be on its way: the
/// systems in between hold up to about 4 MB, and a modem at the other end
/// takes 960 characters a second or more. A minute at least.
fn g_patience(bytes: usize) -> u32 {
    let seconds = 60 + bytes.min(4 << 20) as u64 / 960;
    (seconds * 1000 / crate::TIMEOUT_MS) as u32
}
/// Unanswered requests after a finished file that end the batch.
const END_SILENCE: u32 = 3;

/// A finished file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceivedFile {
    /// A safe bare file name (see [`crate::zmodem::safe_name`]).
    pub name: String,
    pub data: Vec<u8>,
}

/// Block 0 for `name` (`size` bytes), or the batch end for `None`.
pub fn header_block(file: Option<(&str, usize)>) -> Vec<u8> {
    let mut payload = Vec::with_capacity(128);
    if let Some((name, size)) = file {
        payload.extend_from_slice(name.as_bytes());
        payload.push(0);
        payload.extend_from_slice(size.to_string().as_bytes());
        payload.push(0);
    }
    // A long name needs a 1K block 0.
    let len = if payload.len() > 128 { 1024 } else { 128 };
    payload.resize(len, 0);
    packet(0, &payload)
}

/// A CRC packet: SOH/STX, block number, its complement, payload, CRC.
fn packet(block: u8, payload: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(payload.len() + 5);
    pkt.push(if payload.len() == 1024 { STX } else { SOH });
    pkt.push(block);
    pkt.push(!block);
    pkt.extend_from_slice(payload);
    pkt.extend_from_slice(&crc16(payload).to_be_bytes());
    pkt
}

/// Name and size from a block 0 payload; `None` for the batch end.
pub fn parse_header(payload: &[u8]) -> Option<(String, Option<usize>)> {
    let end = payload.iter().position(|&b| b == 0)?;
    if end == 0 {
        return None;
    }
    let name = String::from_utf8_lossy(&payload[..end]).into_owned();
    let rest = &payload[end + 1..];
    let digits: String = rest
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .map(|&b| b as char)
        .collect();
    Some((name, digits.parse().ok()))
}

// ---------------------------------------------------------------- receiver

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RxState {
    /// Waiting for block 0.
    Header,
    /// Receiving a file's blocks.
    Data,
    /// Got one EOT and NAKed it; the second ends the file.
    SecondEot,
}

/// Receives a YMODEM (or YMODEM-G) batch.
#[derive(Debug)]
pub struct Receiver {
    g: bool,
    state: RxState,
    buf: Vec<u8>,
    name: String,
    size: Option<usize>,
    data: Vec<u8>,
    expected: u8,
    errors: u32,
    handshakes: u32,
    done: Vec<ReceivedFile>,
    files: usize,
    bytes: usize,
    status: Status,
    limit: usize,
}

impl Receiver {
    /// `g`: ask for YMODEM-G (streaming, no ACKs).
    pub fn new(g: bool) -> Self {
        Receiver {
            g,
            state: RxState::Header,
            buf: Vec::new(),
            name: String::new(),
            size: None,
            data: Vec::new(),
            expected: 0,
            errors: 0,
            handshakes: 0,
            done: Vec::new(),
            files: 0,
            bytes: 0,
            status: Status::Handshaking,
            limit: MAX_FILE,
        }
    }

    fn request(&self) -> u8 {
        if self.g { G_REQUEST } else { CRC_REQUEST }
    }

    /// The opening `C` (or `G`).
    pub fn start(&mut self) -> Vec<u8> {
        self.handshakes = 1;
        vec![self.request()]
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn take_completed(&mut self) -> Vec<ReceivedFile> {
        std::mem::take(&mut self.done)
    }

    /// Files and bytes finished so far.
    pub fn totals(&self) -> (usize, usize) {
        (self.files, self.bytes)
    }

    /// The file being received: name, bytes so far, size if announced.
    pub fn progress(&self) -> Option<(&str, usize, Option<usize>)> {
        (self.state != RxState::Header).then_some((self.name.as_str(), self.data.len(), self.size))
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        CANCEL.to_vec()
    }

    /// The connection closed: between files after at least one, that's
    /// the end of the batch.
    pub fn on_hangup(&mut self) {
        if !self.status.is_finished() && self.state == RxState::Header && self.files > 0 {
            self.status = Status::Complete;
        }
    }

    fn fail(&mut self, why: &'static str) -> Vec<u8> {
        self.status = Status::Failed(why);
        CANCEL.to_vec()
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.buf.clear();
        match self.state {
            RxState::Header => {
                self.handshakes += 1;
                // Some senders (lrzsz's sb, for one) hang up after the last
                // file without the empty block 0: after a file, silence ends
                // the batch.
                if self.files > 0 && self.handshakes > END_SILENCE {
                    self.status = Status::Complete;
                    return Vec::new();
                }
                if self.handshakes > MAX_HANDSHAKES {
                    return self.fail("the sender didn't start");
                }
                vec![self.request()]
            }
            _ if self.g => self.fail("timed out (YMODEM-G can't resend)"),
            RxState::Data => self.reject(),
            // No second EOT: take the file as finished.
            RxState::SecondEot => self.finish_file(),
        }
    }

    fn reject(&mut self) -> Vec<u8> {
        if self.g {
            return self.fail("a block was damaged (YMODEM-G can't resend)");
        }
        self.errors += 1;
        if self.errors > MAX_ERRORS {
            self.fail("too many errors")
        } else {
            vec![NAK]
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if self.status.is_finished() {
            return out;
        }
        self.buf.extend_from_slice(input);
        while let Some(&first) = self.buf.first() {
            let need = match first {
                EOT if self.state != RxState::Header => {
                    self.buf.remove(0);
                    out.extend(self.on_eot());
                    if self.status.is_finished() {
                        break;
                    }
                    continue;
                }
                CAN => {
                    if self.buf.len() < 2 {
                        break;
                    }
                    if self.buf[1] == CAN {
                        self.status = Status::CancelledByRemote;
                        self.buf.clear();
                        break;
                    }
                    self.buf.remove(0);
                    continue;
                }
                SOH => 3 + 128 + 2,
                STX => 3 + 1024 + 2,
                _ => {
                    self.buf.remove(0);
                    continue;
                }
            };
            if self.buf.len() < need {
                break;
            }
            let pkt: Vec<u8> = self.buf.drain(..need).collect();
            out.extend(self.on_packet(&pkt));
            if self.status.is_finished() {
                break;
            }
        }
        out
    }

    fn on_eot(&mut self) -> Vec<u8> {
        match self.state {
            RxState::Data => {
                self.state = RxState::SecondEot;
                vec![NAK]
            }
            RxState::SecondEot => self.finish_file(),
            RxState::Header => Vec::new(),
        }
    }

    /// The file is complete: keep it, ACK, and ask for the next header.
    fn finish_file(&mut self) -> Vec<u8> {
        let mut data = std::mem::take(&mut self.data);
        if let Some(size) = self.size {
            data.truncate(size);
        }
        self.files += 1;
        self.bytes += data.len();
        let name = crate::zmodem::safe_name(&std::mem::take(&mut self.name));
        self.done.push(ReceivedFile { name, data });
        self.state = RxState::Header;
        self.expected = 0;
        self.handshakes = 1;
        vec![ACK, self.request()]
    }

    fn on_packet(&mut self, pkt: &[u8]) -> Vec<u8> {
        let n = pkt.len();
        let (blk, cmp) = (pkt[1], pkt[2]);
        let payload = &pkt[3..n - 2];
        if crc16(payload) != u16::from_be_bytes([pkt[n - 2], pkt[n - 1]]) || blk != !cmp {
            return self.reject();
        }
        match self.state {
            RxState::Header if blk == 0 => {
                self.errors = 0;
                match parse_header(payload) {
                    None => {
                        self.status = Status::Complete;
                        vec![ACK]
                    }
                    Some((name, size)) => {
                        if size.is_some_and(|s| s > self.limit) {
                            return self.fail(TOO_LARGE);
                        }
                        self.name = name;
                        self.size = size;
                        self.data.clear();
                        self.expected = 1;
                        self.state = RxState::Data;
                        self.status = Status::Transferring;
                        vec![ACK, self.request()]
                    }
                }
            }
            RxState::Header => Vec::new(), // a stray data block
            RxState::Data | RxState::SecondEot if blk == self.expected => {
                self.state = RxState::Data;
                if self.data.len() + payload.len() > self.limit + 1024 {
                    return self.fail(TOO_LARGE);
                }
                self.data.extend_from_slice(payload);
                self.expected = self.expected.wrapping_add(1);
                self.errors = 0;
                if self.g { Vec::new() } else { vec![ACK] }
            }
            // Block 0 again: our ACK was lost, so answer it in full.
            RxState::Data if blk == 0 && self.expected == 1 => vec![ACK, self.request()],
            // A resent block whose ACK was lost.
            _ if blk == self.expected.wrapping_sub(1) && !self.g => vec![ACK],
            _ => self.fail("block sequence error"),
        }
    }
}

// ------------------------------------------------------------------ sender

/// A file to send.
#[derive(Clone, Debug)]
pub struct OutgoingFile {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TxState {
    /// Waiting for C / G to send the next block 0.
    WantHeader,
    /// Sent block 0; waiting for its ACK.
    HeaderAck,
    /// Waiting for C / G to start the data.
    WantData,
    /// Sent a data block; waiting for its ACK (not in G).
    DataAck,
    /// Sent EOT; waiting for ACK (NAK: send it again).
    EotAck,
    /// YMODEM-G: sending the file, a piece at a time ([`Sender::more`]).
    Streaming,
    /// Sent the empty block 0; waiting for its ACK.
    EndAck,
}

/// Sends a YMODEM batch; follows the receiver's choice of YMODEM or
/// YMODEM-G.
#[derive(Debug)]
pub struct Sender {
    files: Vec<OutgoingFile>,
    index: usize,
    offset: usize,
    block: u8,
    current: Vec<u8>,
    current_len: usize,
    g: bool,
    state: TxState,
    errors: u32,
    last_was_can: bool,
    sent_bytes: usize,
    status: Status,
}

impl Sender {
    pub fn new(files: Vec<OutgoingFile>) -> Self {
        Sender {
            files,
            index: 0,
            offset: 0,
            block: 0,
            current: Vec::new(),
            current_len: 0,
            g: false,
            state: TxState::WantHeader,
            errors: 0,
            last_was_can: false,
            sent_bytes: 0,
            status: Status::Handshaking,
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// `(files done, files in all, current name, bytes left in it)`.
    pub fn progress(&self) -> (usize, usize, Option<&str>, usize) {
        let file = self.files.get(self.index);
        (
            self.index,
            self.files.len(),
            file.map(|f| f.name.as_str()),
            file.map_or(0, |f| f.data.len() - self.offset),
        )
    }

    /// Bytes of finished files.
    pub fn sent(&self) -> usize {
        self.sent_bytes
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        CANCEL.to_vec()
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        match self.state {
            TxState::Streaming => self.more(),
            // Nothing is lost on a line good enough for YMODEM-G, so the
            // EOT isn't repeated: the extra ones would come in the middle
            // of what follows.
            TxState::EotAck if self.g => {
                self.errors += 1;
                let bytes = self.files.get(self.index).map_or(0, |f| f.data.len());
                if self.errors > g_patience(bytes) {
                    self.status = Status::Failed("the receiver didn't answer");
                    return CANCEL.to_vec();
                }
                Vec::new()
            }
            TxState::WantHeader | TxState::WantData => {
                self.errors += 1;
                if self.errors > MAX_HANDSHAKES {
                    self.status = Status::Failed("the receiver didn't answer");
                    return CANCEL.to_vec();
                }
                Vec::new()
            }
            _ => self.resend(),
        }
    }

    /// A YMODEM-G file is on its way: call [`Sender::more`] whenever the
    /// line has room.
    pub fn streaming(&self) -> bool {
        self.state == TxState::Streaming && !self.status.is_finished()
    }

    /// The next piece of a YMODEM-G file, the last with its EOT.
    pub fn more(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        if !self.streaming() {
            return out;
        }
        while self.offset < self.files[self.index].data.len() && out.len() < PIECE {
            out.extend(self.next_block());
            self.offset += self.current_len;
            self.block = self.block.wrapping_add(1);
        }
        if self.offset >= self.files[self.index].data.len() {
            out.push(EOT);
            self.errors = 0;
            self.state = TxState::EotAck;
        }
        out
    }

    fn resend(&mut self) -> Vec<u8> {
        self.errors += 1;
        if self.errors > MAX_ERRORS {
            self.status = Status::Failed("too many errors");
            return CANCEL.to_vec();
        }
        if self.state == TxState::EotAck {
            vec![EOT]
        } else {
            self.current.clone()
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for &b in input {
            if self.status.is_finished() {
                break;
            }
            if b == CAN {
                if self.last_was_can {
                    self.status = Status::CancelledByRemote;
                    break;
                }
                self.last_was_can = true;
                continue;
            }
            self.last_was_can = false;
            match (self.state, b) {
                (TxState::WantHeader, CRC_REQUEST | G_REQUEST) => {
                    self.g = b == G_REQUEST;
                    out.extend(self.send_header());
                }
                (TxState::HeaderAck, ACK) => {
                    self.errors = 0;
                    self.state = TxState::WantData;
                }
                (TxState::HeaderAck, NAK) => out.extend(self.resend()),
                (TxState::WantData, CRC_REQUEST | G_REQUEST) => {
                    self.status = Status::Transferring;
                    self.block = 1;
                    if self.files[self.index].data.is_empty() {
                        out.push(EOT);
                        self.state = TxState::EotAck;
                    } else if self.g {
                        self.state = TxState::Streaming;
                        out.extend(self.more());
                    } else {
                        out.extend(self.next_block());
                        self.state = TxState::DataAck;
                    }
                }
                (TxState::DataAck, ACK) => {
                    self.errors = 0;
                    self.offset += self.current_len;
                    self.block = self.block.wrapping_add(1);
                    if self.offset < self.files[self.index].data.len() {
                        out.extend(self.next_block());
                    } else {
                        out.push(EOT);
                        self.state = TxState::EotAck;
                    }
                }
                (TxState::DataAck, NAK) => out.extend(self.resend()),
                (TxState::EotAck, NAK) => out.push(EOT),
                (TxState::EotAck, ACK) => {
                    self.errors = 0;
                    self.sent_bytes += self.files[self.index].data.len();
                    self.index += 1;
                    self.offset = 0;
                    self.state = TxState::WantHeader;
                }
                (TxState::EndAck, ACK) => self.status = Status::Complete,
                (TxState::EndAck, CRC_REQUEST | G_REQUEST) => out.extend(self.current.clone()),
                _ => {}
            }
        }
        out
    }

    fn send_header(&mut self) -> Vec<u8> {
        self.errors = 0;
        self.current = match self.files.get(self.index) {
            Some(f) => {
                self.state = TxState::HeaderAck;
                header_block(Some((&f.name, f.data.len())))
            }
            None => {
                self.state = TxState::EndAck;
                header_block(None)
            }
        };
        self.current.clone()
    }

    fn next_block(&mut self) -> Vec<u8> {
        let data = &self.files[self.index].data;
        let remaining = data.len() - self.offset;
        let size = if remaining > ONE_K_THRESHOLD {
            1024
        } else {
            128
        };
        let take = remaining.min(size);
        let mut payload = data[self.offset..self.offset + take].to_vec();
        payload.resize(size, crate::xmodem::SUB);
        self.current_len = take;
        self.current = packet(self.block, &payload);
        self.current.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(n: usize, seed: u8) -> Vec<u8> {
        (0..n).map(|i| (i as u8).wrapping_mul(31) ^ seed).collect()
    }

    fn run(files: Vec<OutgoingFile>, g: bool) -> (Sender, Receiver, Vec<ReceivedFile>) {
        let mut tx = Sender::new(files);
        let mut rx = Receiver::new(g);
        let mut to_tx = rx.start();
        let mut got = Vec::new();
        for _ in 0..20_000 {
            let mut to_rx = tx.on_bytes(&to_tx);
            to_rx.extend(tx.more());
            to_tx = rx.on_bytes(&to_rx);
            got.extend(rx.take_completed());
            if tx.status().is_finished() && rx.status().is_finished() {
                break;
            }
            if to_rx.is_empty() && to_tx.is_empty() {
                to_tx = rx.on_timeout();
                let more = tx.on_timeout();
                to_tx.extend(rx.on_bytes(&more));
            }
        }
        (tx, rx, got)
    }

    #[test]
    fn headers() {
        let h = header_block(Some(("A.TXT", 1234)));
        assert_eq!(h.len(), 3 + 128 + 2);
        assert_eq!((h[0], h[1], h[2]), (SOH, 0, 0xFF));
        assert_eq!(&h[3..14], b"A.TXT\x001234\x00");
        assert_eq!(parse_header(&h[3..131]), Some(("A.TXT".into(), Some(1234))));
        assert_eq!(parse_header(&header_block(None)[3..131]), None);
        // lrzsz adds the time and mode after the size.
        assert_eq!(
            parse_header(b"b.bin\x0042 14772631033 100644 0 0 0\x00\x00"),
            Some(("b.bin".into(), Some(42)))
        );
        assert_eq!(parse_header(b"x\x00\x00"), Some(("x".into(), None)));
        let long = "N".repeat(200);
        assert_eq!(header_block(Some((&long, 1)))[0], STX);
    }

    fn batch() -> Vec<OutgoingFile> {
        vec![
            OutgoingFile {
                name: "big.bin".into(),
                data: data(50_000, 1),
            },
            OutgoingFile {
                name: "../etc/small".into(),
                data: data(100, 2),
            },
            OutgoingFile {
                name: "empty".into(),
                data: Vec::new(),
            },
        ]
    }

    #[test]
    fn a_batch_goes_through_both_ways() {
        for g in [false, true] {
            let (tx, rx, got) = run(batch(), g);
            assert_eq!(tx.status(), &Status::Complete, "g={g}");
            assert_eq!(rx.status(), &Status::Complete, "g={g}");
            assert_eq!(got.len(), 3);
            assert_eq!(
                (got[0].name.as_str(), &got[0].data),
                ("big.bin", &data(50_000, 1))
            );
            assert_eq!(
                (got[1].name.as_str(), &got[1].data),
                ("small", &data(100, 2))
            );
            assert!(got[2].data.is_empty());
            assert_eq!(rx.totals(), (3, 50_100));
            assert_eq!(tx.sent(), 50_100);
        }
    }

    #[test]
    fn a_damaged_block_is_resent_but_cancels_g() {
        let file = data(300, 9);
        for g in [false, true] {
            let mut rx = Receiver::new(g);
            rx.start();
            let mut tx = Sender::new(vec![OutgoingFile {
                name: "f".into(),
                data: file.clone(),
            }]);
            let h = tx.on_bytes(&[rx.request()]);
            let r = rx.on_bytes(&h);
            let mut blocks = tx.on_bytes(&r);
            blocks[10] ^= 0xFF;
            let answer = rx.on_bytes(&blocks);
            if g {
                assert_eq!(answer, CANCEL);
                assert!(matches!(rx.status(), Status::Failed(_)));
            } else {
                assert_eq!(answer, [NAK]);
            }
        }
    }

    #[test]
    fn the_announced_size_trims_padding_and_limits() {
        let mut rx = Receiver::new(false);
        rx.limit = 1000;
        rx.start();
        let h = header_block(Some(("huge", 5000)));
        assert_eq!(rx.on_bytes(&h), CANCEL);
        assert_eq!(rx.status(), &Status::Failed(TOO_LARGE));
    }

    #[test]
    fn silence_after_a_file_ends_the_batch() {
        let mut rx = Receiver::new(false);
        rx.start();
        assert!(rx.on_timeout() == [CRC_REQUEST]);
        rx.files = 1; // as if one file had finished
        rx.handshakes = 1;
        for _ in 0..END_SILENCE - 1 {
            assert_eq!(rx.on_timeout(), [CRC_REQUEST]);
        }
        assert!(rx.on_timeout().is_empty());
        assert_eq!(rx.status(), &Status::Complete);
    }

    #[test]
    fn the_sender_gives_up_without_a_receiver() {
        let mut tx = Sender::new(batch());
        for _ in 0..MAX_HANDSHAKES {
            assert!(tx.on_timeout().is_empty());
        }
        assert_eq!(tx.on_timeout(), CANCEL);
    }
}
