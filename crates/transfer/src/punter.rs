//! Punter ("C1") protocol: block primitives plus sans-IO
//! receiver and sender.
//!
//! ## Blocks
//!
//! | offset | field                                     |
//! |--------|-------------------------------------------|
//! | 0–1    | additive checksum (LE)                    |
//! | 2–3    | cyclic checksum (LE)                      |
//! | 4      | size of the *next* block (incl. header)   |
//! | 5–6    | block number (LE); high byte `$FF` = last |
//!
//! Both checksums cover bytes 4..end.
//!
//! ## Exchange
//!
//! The receiver drives everything with three-letter codes. Each block is
//! requested the same way:
//!
//! ```text
//! receiver: GOO (previous block good / start) or BAD (resend)
//! sender:   ACK
//! receiver: S/B          ("send block")
//! sender:   <block>
//! ```
//!
//! After the last block of a phase is acknowledged, the closing
//! handshake replaces the block:
//!
//! ```text
//! receiver: GOO → sender: ACK → receiver: S/B → sender: SYN
//! receiver: SYN → sender: S/B
//! ```
//!
//! A transfer has two phases:
//! 1. the file-type phase, one 8-byte block (header + type byte: 1 = PRG, 2 = SEQ);
//! 2. the data phase: a 7-byte header-only block announcing the size of the
//!    first data block, then data blocks of up to 255 bytes, each announcing
//!    the size of the next.
//!
//! Both directions are checked against a real C64 Punter implementation
//! (CCGMS 2017 in VICE, via tcpser; `docs/testing-with-vice.md`).

use crate::{MAX_FILE, Status, TOO_LARGE};

pub const GOO: &[u8; 3] = b"GOO";
pub const BAD: &[u8; 3] = b"BAD";
pub const ACK: &[u8; 3] = b"ACK";
pub const SEND_BLOCK: &[u8; 3] = b"S/B";
pub const SYN: &[u8; 3] = b"SYN";

pub const HEADER_LEN: usize = 7;
/// Largest block, including the header.
pub const MAX_BLOCK: usize = 255;
/// Size of the file-type block.
pub const TYPE_BLOCK_LEN: usize = HEADER_LEN + 1;

pub const FILE_TYPE_PRG: u8 = 1;
pub const FILE_TYPE_SEQ: u8 = 2;

/// Consecutive retries tolerated mid-transfer.
pub const MAX_RETRIES: u32 = 10;
/// Handshake attempts before giving up (2 s apart → about a minute for the
/// user to start the transfer on the BBS).
pub const MAX_HANDSHAKES: u32 = 30;

/// `(additive, cyclic)` checksums over `bytes` (block bytes 4..end).
pub fn checksums(bytes: &[u8]) -> (u16, u16) {
    let mut add = 0u16;
    let mut cyc = 0u16;
    for &b in bytes {
        add = add.wrapping_add(b as u16);
        cyc ^= b as u16;
        cyc = cyc.rotate_left(1);
    }
    (add, cyc)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockHeader {
    pub additive: u16,
    pub cyclic: u16,
    pub next_size: u8,
    pub number: u16,
}

impl BlockHeader {
    pub fn is_last(&self) -> bool {
        self.number & 0xFF00 == 0xFF00
    }
}

/// Parse and verify a complete block. Returns the header and payload, or
/// `None` if it is too short or the checksums do not match.
pub fn parse_block(block: &[u8]) -> Option<(BlockHeader, &[u8])> {
    if block.len() < HEADER_LEN {
        return None;
    }
    let h = BlockHeader {
        additive: u16::from_le_bytes([block[0], block[1]]),
        cyclic: u16::from_le_bytes([block[2], block[3]]),
        next_size: block[4],
        number: u16::from_le_bytes([block[5], block[6]]),
    };
    (checksums(&block[4..]) == (h.additive, h.cyclic)).then_some((h, &block[HEADER_LEN..]))
}

/// Build a block.
pub fn build_block(next_size: u8, number: u16, payload: &[u8]) -> Vec<u8> {
    let mut b = vec![0, 0, 0, 0, next_size];
    b.extend_from_slice(&number.to_le_bytes());
    b.extend_from_slice(payload);
    let (add, cyc) = checksums(&b[4..]);
    b[0..2].copy_from_slice(&add.to_le_bytes());
    b[2..4].copy_from_slice(&cyc.to_le_bytes());
    b
}

/// The single block of the file-type phase.
pub fn type_block(file_type: u8) -> Vec<u8> {
    build_block(0, 0xFF00, &[file_type])
}

/// Blocks of the data phase: a header-only block announcing the first data
/// block's size, then the data blocks, the last flagged with `$FF`.
pub fn data_blocks(data: &[u8]) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![&[]]
    } else {
        data.chunks(MAX_BLOCK - HEADER_LEN).collect()
    };
    let size = |c: &[u8]| (c.len() + HEADER_LEN) as u8;
    let mut blocks = vec![build_block(size(chunks[0]), 0, &[])];
    for (i, c) in chunks.iter().enumerate() {
        let last = i + 1 == chunks.len();
        let next = if last { 0 } else { size(chunks[i + 1]) };
        let n = ((i + 1) % 0xFF00) as u16;
        let number = if last { 0xFF00 | (n & 0xFF) } else { n };
        blocks.push(build_block(next, number, c));
    }
    blocks
}

/// Find the earliest of `codes` in `buf`, consuming input through it.
/// Without a match, all but the last two bytes are dropped (a code may be
/// split across reads).
fn take_code(buf: &mut Vec<u8>, codes: &[&[u8; 3]]) -> Option<[u8; 3]> {
    let hit = buf
        .windows(3)
        .enumerate()
        .find(|(_, w)| codes.iter().any(|c| &c[..] == *w));
    match hit {
        Some((i, w)) => {
            let code = [w[0], w[1], w[2]];
            buf.drain(..i + 3);
            Some(code)
        }
        None => {
            let keep = buf.len().saturating_sub(2);
            buf.drain(..keep);
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Type,
    Data,
}

// ---------------------------------------------------------------- receiver

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    Type,
    Header,
    Data,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    Block(BlockKind),
    Syn(Phase),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RxState {
    /// Sent GOO/BAD, waiting for the sender's ACK.
    AwaitAck(After),
    /// Sent S/B, waiting for a block.
    AwaitBlock(BlockKind),
    /// Sent S/B after the last block, waiting for SYN.
    AwaitSyn(Phase),
    /// Sent the final SYN; swallowing the sender's closing S/B.
    Finishing,
}

#[derive(Debug)]
pub struct Receiver {
    buf: Vec<u8>,
    data: Vec<u8>,
    file_type: Option<u8>,
    verdict: [u8; 3],
    state: RxState,
    next_size: usize,
    retries: u32,
    acked: bool,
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
            file_type: None,
            verdict: *GOO,
            state: RxState::AwaitAck(After::Block(BlockKind::Type)),
            next_size: 0,
            retries: 0,
            acked: false,
            status: Status::Handshaking,
            limit: MAX_FILE,
        }
    }

    /// The opening `GOO`.
    pub fn start(&mut self) -> Vec<u8> {
        self.verdict.to_vec()
    }

    pub fn status(&self) -> &Status {
        &self.status
    }
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    pub fn into_data(self) -> Vec<u8> {
        self.data
    }
    /// File type from the first phase (1 = PRG, 2 = SEQ by convention).
    pub fn file_type(&self) -> Option<u8> {
        self.file_type
    }

    /// Punter has no cancel code; the receiver simply stops answering.
    pub fn cancel(&mut self) -> Vec<u8> {
        if !self.status.is_finished() {
            self.status = Status::CancelledByUser;
        }
        Vec::new()
    }

    fn retry(&mut self) -> bool {
        self.retries += 1;
        let limit = if self.acked {
            MAX_RETRIES
        } else {
            MAX_HANDSHAKES
        };
        if self.retries > limit {
            self.status = Status::Failed(if self.acked {
                "too many retries"
            } else {
                "no response from sender"
            });
            false
        } else {
            true
        }
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        match self.state {
            RxState::AwaitAck(_) => {
                self.buf.clear();
                if self.retry() {
                    self.verdict.to_vec()
                } else {
                    Vec::new()
                }
            }
            RxState::AwaitBlock(kind) => {
                // Lost or truncated block: ask for it again.
                self.buf.clear();
                self.verdict = *BAD;
                self.state = RxState::AwaitAck(After::Block(kind));
                if self.retry() {
                    BAD.to_vec()
                } else {
                    Vec::new()
                }
            }
            RxState::AwaitSyn(_) => {
                self.buf.clear();
                if self.retry() {
                    SEND_BLOCK.to_vec()
                } else {
                    Vec::new()
                }
            }
            RxState::Finishing => {
                self.status = Status::Complete;
                Vec::new()
            }
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if self.status.is_finished() {
            return out;
        }
        self.buf.extend_from_slice(input);
        loop {
            let progressed = match self.state {
                RxState::AwaitAck(after) => match take_code(&mut self.buf, &[ACK, SEND_BLOCK]) {
                    Some(c) if &c == ACK => {
                        self.acked = true;
                        out.extend_from_slice(SEND_BLOCK);
                        self.state = match after {
                            After::Block(kind) => RxState::AwaitBlock(kind),
                            After::Syn(phase) => RxState::AwaitSyn(phase),
                        };
                        true
                    }
                    // The sender is waiting on us (e.g. its S/B after a
                    // phase change): repeat our verdict.
                    Some(_) => {
                        out.extend_from_slice(&self.verdict);
                        true
                    }
                    None => false,
                },
                RxState::AwaitBlock(kind) => {
                    let need = match kind {
                        BlockKind::Type => TYPE_BLOCK_LEN,
                        BlockKind::Header => HEADER_LEN,
                        BlockKind::Data => self.next_size,
                    };
                    if self.buf.len() < need {
                        false
                    } else {
                        let block: Vec<u8> = self.buf.drain(..need).collect();
                        self.block(kind, &block);
                        out.extend_from_slice(&self.verdict);
                        true
                    }
                }
                RxState::AwaitSyn(phase) => match take_code(&mut self.buf, &[SYN]) {
                    Some(_) => {
                        out.extend_from_slice(SYN);
                        self.retries = 0;
                        self.state = match phase {
                            Phase::Type => {
                                self.verdict = *GOO;
                                RxState::AwaitAck(After::Block(BlockKind::Header))
                            }
                            Phase::Data => RxState::Finishing,
                        };
                        true
                    }
                    None => false,
                },
                RxState::Finishing => {
                    if take_code(&mut self.buf, &[SEND_BLOCK]).is_some() {
                        self.status = Status::Complete;
                    }
                    false
                }
            };
            if !progressed || self.status.is_finished() {
                break;
            }
        }
        out
    }

    fn block(&mut self, kind: BlockKind, block: &[u8]) {
        let valid = parse_block(block).filter(|(h, _)| {
            kind != BlockKind::Header || (HEADER_LEN..=MAX_BLOCK).contains(&(h.next_size as usize))
        });
        let Some((header, payload)) = valid else {
            self.verdict = *BAD;
            self.state = RxState::AwaitAck(After::Block(kind));
            self.retry();
            return;
        };
        self.verdict = *GOO;
        self.retries = 0;
        self.status = Status::Transferring;
        self.state = match kind {
            BlockKind::Type => {
                self.file_type = payload.first().copied();
                RxState::AwaitAck(After::Syn(Phase::Type))
            }
            BlockKind::Header => {
                self.next_size = header.next_size as usize;
                RxState::AwaitAck(After::Block(BlockKind::Data))
            }
            BlockKind::Data => {
                if self.data.len() + payload.len() > self.limit {
                    self.status = Status::Failed(TOO_LARGE);
                    return;
                }
                self.data.extend_from_slice(payload);
                if header.is_last() {
                    RxState::AwaitAck(After::Syn(Phase::Data))
                } else if (HEADER_LEN..=MAX_BLOCK).contains(&(header.next_size as usize)) {
                    self.next_size = header.next_size as usize;
                    RxState::AwaitAck(After::Block(BlockKind::Data))
                } else {
                    self.status = Status::Failed("invalid block size");
                    return;
                }
            }
        };
    }
}

// ------------------------------------------------------------------ sender

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TxState {
    /// Waiting for GOO (send next) or BAD (resend).
    Verdict,
    /// Sent ACK, waiting for S/B to send the current block.
    BlockRequest,
    /// All blocks of the phase accepted; sent ACK, waiting for S/B.
    EndRequest,
    /// Sent SYN, waiting for the receiver's SYN.
    Syn,
}

#[derive(Debug)]
pub struct Sender {
    phase: Phase,
    type_blocks: Vec<Vec<u8>>,
    data_blocks: Vec<Vec<u8>>,
    idx: usize,
    pending: bool,
    state: TxState,
    buf: Vec<u8>,
    total: usize,
    acked_bytes: usize,
    retries: u32,
    status: Status,
}

impl Sender {
    /// `file_type`: [`FILE_TYPE_PRG`] or [`FILE_TYPE_SEQ`].
    pub fn new(data: &[u8], file_type: u8) -> Self {
        Sender {
            phase: Phase::Type,
            type_blocks: vec![type_block(file_type)],
            data_blocks: data_blocks(data),
            idx: 0,
            pending: false,
            state: TxState::Verdict,
            buf: Vec::new(),
            total: data.len(),
            acked_bytes: 0,
            retries: 0,
            status: Status::Handshaking,
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }
    pub fn sent(&self) -> usize {
        self.acked_bytes
    }
    pub fn remaining(&self) -> usize {
        self.total - self.acked_bytes
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if !self.status.is_finished() {
            self.status = Status::CancelledByUser;
        }
        Vec::new()
    }

    fn blocks(&self) -> &[Vec<u8>] {
        match self.phase {
            Phase::Type => &self.type_blocks,
            Phase::Data => &self.data_blocks,
        }
    }

    fn retry(&mut self, resend: &[u8]) -> Vec<u8> {
        self.retries += 1;
        let limit = if self.status == Status::Handshaking {
            MAX_HANDSHAKES
        } else {
            MAX_RETRIES
        };
        if self.retries > limit {
            self.status = Status::Failed("receiver stopped responding");
            Vec::new()
        } else {
            resend.to_vec()
        }
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.buf.clear();
        match self.state {
            TxState::Verdict => self.retry(&[]),
            TxState::BlockRequest | TxState::EndRequest => self.retry(ACK),
            TxState::Syn => self.retry(SYN),
        }
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if self.status.is_finished() {
            return out;
        }
        self.buf.extend_from_slice(input);
        while let Some(code) = take_code(&mut self.buf, &[GOO, BAD, SEND_BLOCK, SYN]) {
            match (self.state, &code) {
                (TxState::Verdict, c) if c == GOO || c == BAD => {
                    if c == GOO && self.pending {
                        if self.phase == Phase::Data && self.idx > 0 {
                            self.acked_bytes += self.blocks()[self.idx].len() - HEADER_LEN;
                        }
                        self.idx += 1;
                        self.retries = 0;
                    }
                    self.pending = false;
                    self.state = if self.idx == self.blocks().len() {
                        TxState::EndRequest
                    } else {
                        TxState::BlockRequest
                    };
                    out.extend_from_slice(ACK);
                }
                (TxState::BlockRequest, c) if c == SEND_BLOCK => {
                    out.extend_from_slice(&self.blocks()[self.idx]);
                    self.pending = true;
                    self.status = Status::Transferring;
                    self.state = TxState::Verdict;
                }
                (TxState::EndRequest, c) if c == SEND_BLOCK => {
                    out.extend_from_slice(SYN);
                    self.state = TxState::Syn;
                }
                (TxState::Syn, c) if c == SYN => {
                    out.extend_from_slice(SEND_BLOCK);
                    self.retries = 0;
                    match self.phase {
                        Phase::Type => {
                            self.phase = Phase::Data;
                            self.idx = 0;
                            self.state = TxState::Verdict;
                        }
                        Phase::Data => {
                            self.status = Status::Complete;
                            break;
                        }
                    }
                }
                _ => {} // duplicate or stale code
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_round_trip() {
        let blk = build_block(255, 3, b"HELLO");
        let (h, payload) = parse_block(&blk).expect("valid");
        assert_eq!(h.next_size, 255);
        assert_eq!(h.number, 3);
        assert!(!h.is_last());
        assert_eq!(payload, b"HELLO");
    }

    #[test]
    fn corrupted_block_rejected() {
        let mut blk = build_block(10, 0xFF01, b"DATA");
        assert!(parse_block(&blk).unwrap().0.is_last());
        blk[8] ^= 1;
        assert!(parse_block(&blk).is_none());
    }

    #[test]
    fn header_bytes_use_shift_semantics() {
        // The checksum shifts (not rotates) over header bytes 4–6; for byte
        // values that is identical to rotating from zero.
        let (_, cyc) = checksums(&[0xFF, 0xFF, 0xFF]);
        let shifted = ((((0xFFu16 << 1) ^ 0xFF) << 1) ^ 0xFF) << 1;
        assert_eq!(cyc, shifted);
    }

    #[test]
    fn data_block_layout() {
        let blocks = data_blocks(&[7u8; 600]);
        // header + 248 + 248 + 104
        assert_eq!(blocks.len(), 4);
        assert_eq!(blocks[0].len(), HEADER_LEN);
        assert_eq!(blocks[0][4], 255, "header announces first block size");
        assert_eq!(blocks[1].len(), 255);
        assert_eq!(blocks[2][4] as usize, 104 + HEADER_LEN);
        assert!(parse_block(&blocks[3]).unwrap().0.is_last());
        assert!(!parse_block(&blocks[2]).unwrap().0.is_last());
    }

    /// Run a sender and receiver against each other. `mangle` may alter
    /// sender→receiver traffic (return `None` to drop it).
    fn exchange(
        data: &[u8],
        file_type: u8,
        mangle: impl FnMut(usize, Vec<u8>) -> Option<Vec<u8>>,
    ) -> (Sender, Receiver) {
        exchange_with(Receiver::new(), data, file_type, mangle)
    }

    fn exchange_with(
        mut rx: Receiver,
        data: &[u8],
        file_type: u8,
        mut mangle: impl FnMut(usize, Vec<u8>) -> Option<Vec<u8>>,
    ) -> (Sender, Receiver) {
        let mut tx = Sender::new(data, file_type);
        let mut to_tx = rx.start();
        let mut n = 0;
        let mut deliver = |rx: &mut Receiver, bytes: Vec<u8>| -> Vec<u8> {
            if bytes.is_empty() {
                return Vec::new();
            }
            n += 1;
            mangle(n, bytes).map_or_else(Vec::new, |b| rx.on_bytes(&b))
        };
        for _ in 0..10_000 {
            let to_rx = tx.on_bytes(&to_tx);
            to_tx = deliver(&mut rx, to_rx);
            if tx.status().is_finished() && rx.status().is_finished() {
                break;
            }
            if to_tx.is_empty() {
                // Line went quiet: both retry timers fire.
                let from_tx = tx.on_timeout();
                to_tx = deliver(&mut rx, from_tx);
                to_tx.extend(rx.on_timeout());
            }
        }
        (tx, rx)
    }

    #[test]
    fn transfer_completes() {
        let file: Vec<u8> = (0..1000u32).map(|i| (i * 31) as u8).collect();
        let (tx, rx) = exchange(&file, FILE_TYPE_SEQ, |_, b| Some(b));
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.status(), &Status::Complete);
        assert_eq!(rx.file_type(), Some(FILE_TYPE_SEQ));
        assert_eq!(rx.data(), &file[..]);
        assert_eq!(tx.sent(), 1000);
    }

    #[test]
    fn oversized_file_is_refused() {
        let mut rx = Receiver::new();
        rx.limit = 500;
        let file = vec![7u8; 2000];
        let (_, rx) = exchange_with(rx, &file, FILE_TYPE_PRG, |_, b| Some(b));
        assert_eq!(rx.status(), &Status::Failed(TOO_LARGE));
        assert!(rx.data().len() <= 500);
    }

    #[test]
    fn empty_and_tiny_files() {
        for file in [&b""[..], b"X", &[0u8; 248], &[1u8; 249]] {
            let (tx, rx) = exchange(file, FILE_TYPE_PRG, |_, b| Some(b));
            assert_eq!(rx.status(), &Status::Complete, "len {}", file.len());
            assert_eq!(tx.status(), &Status::Complete);
            assert_eq!(rx.data(), file);
        }
    }

    #[test]
    fn corrupted_block_is_resent() {
        let file = vec![0x55u8; 700];
        let mut corrupted = 0;
        let (tx, rx) = exchange(&file, FILE_TYPE_PRG, |_, mut b| {
            if b.len() > 100 && corrupted == 0 {
                b[50] ^= 0xFF;
                corrupted += 1;
            }
            Some(b)
        });
        assert_eq!(corrupted, 1);
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.data(), &file[..]);
    }

    #[test]
    fn lost_block_recovers_via_timeout() {
        let file = vec![0xAAu8; 500];
        let mut dropped = false;
        let (tx, rx) = exchange(&file, FILE_TYPE_PRG, |_, b| {
            if b.len() > 100 && !dropped {
                dropped = true;
                return None;
            }
            Some(b)
        });
        assert!(dropped);
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.data(), &file[..]);
    }

    #[test]
    fn receiver_gives_up_without_sender() {
        let mut rx = Receiver::new();
        assert_eq!(rx.start(), GOO);
        for _ in 0..MAX_HANDSHAKES {
            assert_eq!(rx.on_timeout(), GOO);
        }
        assert!(rx.on_timeout().is_empty());
        assert!(matches!(rx.status(), Status::Failed(_)));
    }

    #[test]
    fn codes_split_across_reads() {
        let mut tx = Sender::new(b"HI", FILE_TYPE_PRG);
        assert!(tx.on_bytes(b"xG").is_empty());
        assert_eq!(tx.on_bytes(b"OO"), ACK);
    }
}
