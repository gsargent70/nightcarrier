//! XMODEM / XMODEM-CRC / XMODEM-1K.
//!
//! A rejected block is NAKed and *not* stored.

use crate::{MAX_FILE, Status, TOO_LARGE};

pub const SOH: u8 = 0x01;
pub const STX: u8 = 0x02;
pub const EOT: u8 = 0x04;
pub const ACK: u8 = 0x06;
pub const NAK: u8 = 0x15;
pub const CAN: u8 = 0x18;
pub const SUB: u8 = 0x1A;
pub const CRC_REQUEST: u8 = b'C';

/// Consecutive errors tolerated before aborting.
pub const MAX_ERRORS: u32 = 5;
/// Handshake ticks that request CRC before falling back to checksum.
pub const CRC_ATTEMPTS: u32 = 3;
/// XMODEM-1K uses 1024-byte blocks only while more than this remains.
pub const ONE_K_THRESHOLD: usize = 896;

/// CRC-16/XMODEM (poly 0x1021, init 0).
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// 8-bit additive checksum.
pub fn checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |a, &b| a.wrapping_add(b))
}

const CANCEL: [u8; 2] = [CAN, CAN];

// ---------------------------------------------------------------- receiver

/// XMODEM receiver: negotiates CRC (falling back to checksum) and accepts
/// 128- and 1024-byte blocks.
#[derive(Debug)]
pub struct Receiver {
    buf: Vec<u8>,
    data: Vec<u8>,
    expected: u8,
    errors: u32,
    crc: bool,
    handshakes: u32,
    status: Status,
    /// Largest file kept ([`MAX_FILE`]; lower in tests).
    limit: usize,
}

impl Default for Receiver {
    fn default() -> Self {
        Receiver::new()
    }
}

impl Receiver {
    pub fn new() -> Self {
        Receiver {
            buf: Vec::new(),
            data: Vec::new(),
            expected: 1,
            errors: 0,
            crc: true,
            handshakes: 0,
            status: Status::Handshaking,
            limit: MAX_FILE,
        }
    }

    /// Initial handshake byte to send.
    pub fn start(&mut self) -> Vec<u8> {
        self.handshake()
    }

    fn handshake(&mut self) -> Vec<u8> {
        self.handshakes += 1;
        self.crc = self.handshakes <= CRC_ATTEMPTS;
        vec![if self.crc { CRC_REQUEST } else { NAK }]
    }

    /// Call every [`crate::TIMEOUT_MS`] without input.
    pub fn on_timeout(&mut self) -> Vec<u8> {
        match self.status {
            Status::Handshaking => self.handshake(),
            Status::Transferring => {
                self.buf.clear();
                self.reject()
            }
            _ => Vec::new(),
        }
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        CANCEL.to_vec()
    }

    fn reject(&mut self) -> Vec<u8> {
        self.errors += 1;
        if self.errors > MAX_ERRORS {
            self.status = Status::Failed("too many errors");
            CANCEL.to_vec()
        } else {
            vec![NAK]
        }
    }

    fn trailer_len(&self) -> usize {
        if self.crc { 2 } else { 1 }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if self.status.is_finished() {
            return out;
        }
        self.buf.extend_from_slice(input);
        while let Some(&first) = self.buf.first() {
            let need = match first {
                EOT => {
                    self.buf.clear();
                    out.push(ACK);
                    self.status = Status::Complete;
                    break;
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
                SOH => 3 + 128 + self.trailer_len(),
                STX => 3 + 1024 + self.trailer_len(),
                _ => {
                    // line noise between packets
                    self.buf.remove(0);
                    continue;
                }
            };
            if self.buf.len() < need {
                break;
            }
            let pkt: Vec<u8> = self.buf.drain(..need).collect();
            self.status = Status::Transferring;
            out.extend(self.packet(&pkt));
            if self.status.is_finished() {
                break;
            }
        }
        out
    }

    fn packet(&mut self, pkt: &[u8]) -> Vec<u8> {
        let n = pkt.len();
        let (blk, cmp) = (pkt[1], pkt[2]);
        let payload = &pkt[3..n - self.trailer_len()];
        let sum_ok = if self.crc {
            crc16(payload) == u16::from_be_bytes([pkt[n - 2], pkt[n - 1]])
        } else {
            checksum(payload) == pkt[n - 1]
        };
        if !sum_ok || blk != !cmp {
            return self.reject();
        }
        if blk == self.expected {
            if self.data.len() + payload.len() > self.limit {
                self.status = Status::Failed(TOO_LARGE);
                return CANCEL.to_vec();
            }
            self.data.extend_from_slice(payload);
            self.expected = self.expected.wrapping_add(1);
            self.errors = 0;
            vec![ACK]
        } else if blk == self.expected.wrapping_sub(1) {
            vec![ACK] // duplicate of the last block: our ACK was lost
        } else {
            self.status = Status::Failed("block sequence error");
            CANCEL.to_vec()
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }
    pub fn is_crc(&self) -> bool {
        self.crc
    }
    /// Received bytes, including any `SUB` padding of the last block.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    /// Received bytes with trailing `SUB` padding removed.
    pub fn trimmed_data(&self) -> &[u8] {
        let end = self
            .data
            .iter()
            .rposition(|&b| b != SUB)
            .map_or(0, |i| i + 1);
        &self.data[..end]
    }
    pub fn into_data(self) -> Vec<u8> {
        self.data
    }
}

// ------------------------------------------------------------------ sender

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SendState {
    Start,
    Ack,
    EotAck,
}

/// XMODEM sender. The receiver's first byte chooses CRC (`'C'`) or checksum
/// (`NAK`) mode.
#[derive(Debug)]
pub struct Sender {
    data: Vec<u8>,
    offset: usize,
    block: u8,
    one_k: bool,
    crc: bool,
    state: SendState,
    current: Vec<u8>,
    current_len: usize,
    errors: u32,
    last_was_can: bool,
    status: Status,
}

impl Sender {
    /// `one_k`: allow 1024-byte blocks (XMODEM-1K; CRC mode only).
    pub fn new(data: Vec<u8>, one_k: bool) -> Self {
        Sender {
            data,
            offset: 0,
            block: 1,
            one_k,
            crc: false,
            state: SendState::Start,
            current: Vec::new(),
            current_len: 0,
            errors: 0,
            last_was_can: false,
            status: Status::Handshaking,
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }
    pub fn sent(&self) -> usize {
        self.offset
    }
    pub fn remaining(&self) -> usize {
        self.data.len() - self.offset
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        CANCEL.to_vec()
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        match self.state {
            _ if self.status.is_finished() => Vec::new(),
            SendState::Start => Vec::new(),
            SendState::Ack => self.resend(),
            SendState::EotAck => {
                self.errors += 1;
                if self.errors > MAX_ERRORS {
                    self.status = Status::Failed("no response to EOT");
                    return CANCEL.to_vec();
                }
                vec![EOT]
            }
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
                (SendState::Start, CRC_REQUEST) => {
                    self.crc = true;
                    out.extend(self.next_block());
                }
                (SendState::Start, NAK) => {
                    self.crc = false;
                    out.extend(self.next_block());
                }
                (SendState::Ack, ACK) => {
                    self.offset += self.current_len;
                    self.block = self.block.wrapping_add(1);
                    self.errors = 0;
                    out.extend(self.next_block());
                }
                (SendState::Ack, NAK) => out.extend(self.resend()),
                (SendState::EotAck, ACK) => self.status = Status::Complete,
                (SendState::EotAck, NAK) => out.push(EOT),
                _ => {}
            }
        }
        out
    }

    fn next_block(&mut self) -> Vec<u8> {
        self.status = Status::Transferring;
        let remaining = self.remaining();
        if remaining == 0 {
            self.state = SendState::EotAck;
            return vec![EOT];
        }
        let size = if self.one_k && self.crc && remaining > ONE_K_THRESHOLD {
            1024
        } else {
            128
        };
        let take = remaining.min(size);
        let mut pkt = Vec::with_capacity(size + 5);
        pkt.push(if size == 1024 { STX } else { SOH });
        pkt.push(self.block);
        pkt.push(!self.block);
        pkt.extend_from_slice(&self.data[self.offset..self.offset + take]);
        pkt.resize(3 + size, SUB);
        if self.crc {
            let crc = crc16(&pkt[3..]);
            pkt.extend_from_slice(&crc.to_be_bytes());
        } else {
            let sum = checksum(&pkt[3..]);
            pkt.push(sum);
        }
        self.current_len = take;
        self.current = pkt.clone();
        self.state = SendState::Ack;
        pkt
    }

    fn resend(&mut self) -> Vec<u8> {
        self.errors += 1;
        if self.errors > MAX_ERRORS {
            self.status = Status::Failed("too many errors");
            return CANCEL.to_vec();
        }
        self.current.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 7 + 3) as u8).collect()
    }

    /// Run sender and receiver against each other until both finish.
    fn transfer(data: &[u8], one_k: bool, mut to_tx: Vec<u8>, rx: &mut Receiver) -> Sender {
        let mut tx = Sender::new(data.to_vec(), one_k);
        for _ in 0..10_000 {
            let to_rx = tx.on_bytes(&to_tx);
            to_tx = rx.on_bytes(&to_rx);
            if tx.status().is_finished() && rx.status().is_finished() {
                break;
            }
        }
        tx
    }

    #[test]
    fn oversized_file_is_refused() {
        let mut rx = Receiver::new();
        rx.limit = 300;
        let start = rx.start();
        let tx = transfer(&sample(1000), false, start, &mut rx);
        assert_eq!(rx.status(), &Status::Failed(TOO_LARGE));
        assert!(rx.data().len() <= 300);
        assert!(tx.status().is_finished(), "the sender was cancelled");
    }

    #[test]
    fn crc_vector() {
        assert_eq!(crc16(b"123456789"), 0x31C3);
    }

    #[test]
    fn crc_transfer() {
        let data = sample(1000);
        let mut rx = Receiver::new();
        let start = rx.start();
        let tx = transfer(&data, false, start, &mut rx);
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.status(), &Status::Complete);
        assert!(rx.is_crc());
        assert_eq!(rx.trimmed_data(), &data[..]);
        assert_eq!(rx.data().len(), 1024); // 8 × 128 incl. padding
    }

    #[test]
    fn one_k_transfer() {
        let data = sample(3000);
        let mut rx = Receiver::new();
        let start = rx.start();
        let tx = transfer(&data, true, start, &mut rx);
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.trimmed_data(), &data[..]);
        // 2 × 1K blocks, then 952 bytes remain (> 896) → 1K, total 3072
        assert_eq!(rx.data().len(), 3072);
    }

    #[test]
    fn checksum_fallback() {
        let data = sample(300);
        let mut rx = Receiver::new();
        assert_eq!(rx.start(), [CRC_REQUEST]);
        assert_eq!(rx.on_timeout(), [CRC_REQUEST]);
        assert_eq!(rx.on_timeout(), [CRC_REQUEST]);
        let nak = rx.on_timeout();
        assert_eq!(nak, [NAK]);
        let tx = transfer(&data, true, nak, &mut rx);
        assert_eq!(tx.status(), &Status::Complete);
        assert!(!rx.is_crc());
        assert_eq!(rx.trimmed_data(), &data[..]);
    }

    #[test]
    fn corrupt_block_is_nakked_and_not_stored() {
        let mut tx = Sender::new(sample(128), false);
        let mut rx = Receiver::new();
        let good = tx.on_bytes(&rx.start());
        let mut bad = good.clone();
        bad[10] ^= 0xFF;
        assert_eq!(rx.on_bytes(&bad), [NAK]);
        assert!(rx.data().is_empty(), "a rejected block must not be stored");
        assert_eq!(rx.on_bytes(&good), [ACK]);
        assert_eq!(rx.data().len(), 128);
    }

    #[test]
    fn duplicate_block_is_acked_and_discarded() {
        let mut tx = Sender::new(sample(256), false);
        let mut rx = Receiver::new();
        let first = tx.on_bytes(&rx.start());
        assert_eq!(rx.on_bytes(&first), [ACK]);
        assert_eq!(rx.on_bytes(&first), [ACK]);
        assert_eq!(rx.data().len(), 128);
    }

    #[test]
    fn packet_split_across_reads() {
        let mut tx = Sender::new(sample(128), false);
        let mut rx = Receiver::new();
        let pkt = tx.on_bytes(&rx.start());
        assert!(rx.on_bytes(&pkt[..50]).is_empty());
        assert_eq!(rx.on_bytes(&pkt[50..]), [ACK]);
    }

    #[test]
    fn remote_cancel() {
        let mut rx = Receiver::new();
        rx.start();
        rx.on_bytes(&[CAN, CAN]);
        assert_eq!(rx.status(), &Status::CancelledByRemote);
        let mut tx = Sender::new(sample(10), false);
        tx.on_bytes(&[CAN, CAN]);
        assert_eq!(tx.status(), &Status::CancelledByRemote);
    }

    #[test]
    fn too_many_errors_aborts() {
        let mut rx = Receiver::new();
        rx.start();
        // block-number complement wrong → rejected regardless of CRC
        let junk = [SOH, 1, 0x00]
            .iter()
            .copied()
            .chain([0u8; 130])
            .collect::<Vec<_>>();
        for _ in 0..MAX_ERRORS {
            assert_eq!(rx.on_bytes(&junk), [NAK]);
        }
        assert_eq!(rx.on_bytes(&junk), [CAN, CAN]);
        assert!(matches!(rx.status(), Status::Failed(_)));
    }
}
