//! Kermit file transfer (XFER-14), receiving and sending batches.
//!
//! Written from the published protocol (F. da Cruz, *Kermit: A File
//! Transfer Protocol*). Everything travels in packets, each answered
//! before the next is sent:
//!
//! ```text
//! MARK LEN SEQ TYPE DATA… CHECK CR                      (up to 94 characters)
//! MARK  ␠  SEQ TYPE LENX1 LENX2 HCHECK DATA… CHECK CR   (up to 9024)
//!
//! sender: S (its limits)   receiver: Y (its own)
//! sender: F (a name)       receiver: Y
//! sender: A (size, type)   receiver: Y, or Y with "N" to refuse the file
//! sender: D (data) …       receiver: Y each, or N to have one again
//! sender: Z (end of file)  receiver: Y
//! sender: B (end of batch) receiver: Y
//! ```
//!
//! MARK is Ctrl-A; numbers are sent as a character, 32 higher. In the data,
//! control characters are sent as `#` and a letter, and, when both ends
//! agree, a repeated one as `~`, how many, and the character; a line that
//! isn't 8 bits wide sends bytes from 128 up as `&` and the lower half.
//!
//! Files travel byte for byte: no text conversion at this end.
//! Not done: sliding windows and servers. Checked against C-Kermit and
//! G-Kermit (see `examples/kermit_peer.rs`).

use crate::{MAX_FILE, Status, TOO_LARGE};

const MARK: u8 = 1;
const CR: u8 = 13;
/// The most characters after LEN in an ordinary packet.
const MAX_SHORT: usize = 94;
/// The longest packet of the long kind we offer to take.
const MAX_LONG: usize = 9000;
/// How long the other end should wait for us, in seconds.
const THEIR_TIMEOUT: usize = 10;
/// Failures in a row before giving up.
const MAX_ERRORS: u32 = 10;
/// Timeouts before giving up on the first packet.
const MAX_HANDSHAKES: u32 = 24;
/// Bytes a slow line still carries in one timeout: a long packet is given
/// that much longer before it's sent again.
const SLOW_LINE: usize = 600;
/// The most of the other end's message that's shown.
const MAX_MESSAGE: usize = 80;
/// The longest file name read.
const MAX_NAME: usize = 1000;

/// CAPAS bits.
const LONG_PACKETS: usize = 2;
const ATTRIBUTES: usize = 8;

const CONTROL_QUOTE: u8 = b'#';
const REPEAT: u8 = b'~';

fn tochar(n: usize) -> u8 {
    n as u8 + 32
}

/// The number a character stands for; `None` for one that isn't a number.
fn unchar(c: u8) -> Option<usize> {
    (32..127).contains(&c).then(|| usize::from(c) - 32)
}

fn ctl(c: u8) -> u8 {
    c ^ 64
}

/// Can this be a prefix for something?
fn is_prefix(c: u8) -> bool {
    matches!(c, 33..=62 | 96..=126)
}

fn sum(bytes: &[u8]) -> usize {
    bytes.iter().map(|&b| usize::from(b)).sum()
}

/// The CRC-CCITT Kermit uses: low bit first, starting from 0.
fn crc(bytes: &[u8]) -> usize {
    let mut crc = 0u16;
    for &b in bytes {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0x8408 } else { 0 };
        }
    }
    usize::from(crc)
}

/// The check of kind `size` (1, 2 or 3 characters) over `bytes`.
fn check(size: usize, bytes: &[u8]) -> Vec<u8> {
    match size {
        2 => {
            let s = sum(bytes);
            vec![tochar((s >> 6) & 63), tochar(s & 63)]
        }
        3 => {
            let c = crc(bytes);
            vec![
                tochar((c >> 12) & 15),
                tochar((c >> 6) & 63),
                tochar(c & 63),
            ]
        }
        _ => {
            let s = sum(bytes);
            vec![tochar((s + ((s >> 6) & 3)) & 63)]
        }
    }
}

// ----------------------------------------------------------------- packets

#[derive(Clone, Debug, PartialEq, Eq)]
struct Packet {
    seq: u8,
    kind: u8,
    data: Vec<u8>,
}

/// What reading a packet at the start of some bytes gives.
enum Read {
    /// A good packet, and how many bytes it took.
    Good(Packet, usize),
    /// More bytes are needed.
    More,
    Bad,
}

/// Read the packet that starts at `buf[0]`, a [`MARK`].
fn read_packet(buf: &[u8], check_size: usize) -> Read {
    let Some(&len) = buf.get(1) else {
        return Read::More;
    };
    // Where the data starts, and where the packet ends.
    let (start, end) = match unchar(len) {
        Some(0) => {
            let Some(head) = buf.get(1..7) else {
                return Read::More;
            };
            let (Some(x1), Some(x2)) = (unchar(head[3]), unchar(head[4])) else {
                return Read::Bad;
            };
            if check(1, &head[..5]) != head[5..] {
                return Read::Bad;
            }
            (7, 7 + x1 * 95 + x2)
        }
        Some(n @ 3..) => (4, 2 + n),
        _ => return Read::Bad,
    };
    if buf.len() < end {
        return Read::More;
    }
    let kind = buf[3];
    let Some(seq) = unchar(buf[2]).filter(|&n| n < 64) else {
        return Read::Bad;
    };
    // The packets that agree on a check have the simplest one, and so may
    // an E or N from an end that hasn't agreed on one yet.
    let mut sizes = vec![if matches!(kind, b'S' | b'I') {
        1
    } else {
        check_size
    }];
    if matches!(kind, b'E' | b'N') && check_size != 1 {
        sizes.push(1);
    }
    for size in sizes {
        if end >= start + size && check(size, &buf[1..end - size]) == buf[end - size..end] {
            let packet = Packet {
                seq: seq as u8,
                kind,
                data: buf[start..end - size].to_vec(),
            };
            return Read::Good(packet, end);
        }
    }
    Read::Bad
}

/// Finds packets among whatever else the line carries.
#[derive(Debug, Default)]
struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    /// The next good packet. `bad` is set when there was a damaged one.
    fn next(&mut self, check_size: usize, bad: &mut bool) -> Option<Packet> {
        let mut at = 0;
        let found = loop {
            match self.buf[at..].iter().position(|&b| b == MARK) {
                Some(i) => at += i,
                None => {
                    at = self.buf.len();
                    break None;
                }
            }
            match read_packet(&self.buf[at..], check_size) {
                Read::Good(packet, used) => {
                    at += used;
                    break Some(packet);
                }
                Read::More => break None,
                // It may have lost its end: look for another inside it.
                Read::Bad => {
                    *bad = true;
                    at += 1;
                }
            }
        };
        self.buf.drain(..at);
        found
    }
}

/// Watches what a board sends for a Kermit sender's first packet, when it
/// has begun a download. Returns the bytes from that packet on, and where in
/// `bytes` it starts (0 if it began in an earlier call, whose end `tail`
/// keeps).
pub fn spot(tail: &mut Vec<u8>, bytes: &[u8]) -> Option<(Vec<u8>, usize)> {
    let carried = tail.len();
    let mut joined = std::mem::take(tail);
    joined.extend_from_slice(bytes);
    for (at, _) in joined.iter().enumerate().filter(|&(_, &b)| b == MARK) {
        let rest = &joined[at..];
        // Only the first packet of all, with its limits: number 0, type S,
        // and of the ordinary kind.
        if rest.get(1) == Some(&tochar(0)) || rest.iter().skip(2).zip(b" S").any(|(a, b)| a != b) {
            continue;
        }
        match read_packet(rest, 1) {
            Read::Good(..) => return Some((rest.to_vec(), at.saturating_sub(carried))),
            Read::More => {
                *tail = rest.to_vec();
                return None;
            }
            Read::Bad => {}
        }
    }
    None
}

// ------------------------------------------------------------- agreements

/// What the two ends have agreed on.
#[derive(Clone, Debug)]
struct Terms {
    /// The most characters after LEN the other end takes in an ordinary
    /// packet, and in a long one if it takes those.
    short: usize,
    long: Option<usize>,
    /// Padding before our packets, and the character after them.
    pad: Vec<u8>,
    end: u8,
    /// The control prefix the other end uses.
    their_quote: u8,
    high_quote: Option<u8>,
    check: usize,
    repeat: Option<u8>,
    attributes: bool,
}

impl Default for Terms {
    fn default() -> Self {
        Terms {
            short: 80,
            long: None,
            pad: Vec::new(),
            end: CR,
            their_quote: CONTROL_QUOTE,
            high_quote: None,
            check: 1,
            repeat: None,
            attributes: false,
        }
    }
}

/// Our side of an S packet, or of its answer. `high_quote`, `check` and
/// `repeat` are what we ask for, or agree to.
fn limits(high_quote: u8, check: usize, repeat: u8) -> Vec<u8> {
    vec![
        tochar(MAX_SHORT),
        tochar(THEIR_TIMEOUT),
        tochar(0), // no padding
        ctl(0),
        tochar(usize::from(CR)),
        CONTROL_QUOTE,
        high_quote,
        b'0' + check as u8,
        repeat,
        tochar(LONG_PACKETS | ATTRIBUTES),
        tochar(0), // no windows
        tochar(MAX_LONG / 95),
        tochar(MAX_LONG % 95),
    ]
}

/// Read the other end's limits. Anything missing or senseless keeps its
/// usual value.
fn read_limits(data: &[u8]) -> Terms {
    let mut t = Terms::default();
    let number = |i: usize| data.get(i).and_then(|&c| unchar(c));
    if let Some(n) = number(0).filter(|n| (20..=MAX_SHORT).contains(n)) {
        t.short = n;
    }
    if let (Some(n), Some(&c)) = (number(2), data.get(3)) {
        t.pad = vec![ctl(c); n];
    }
    if let Some(n) = number(4).filter(|&n| (2..32).contains(&n)) {
        t.end = n as u8;
    }
    if let Some(&c) = data.get(5).filter(|&&c| is_prefix(c)) {
        t.their_quote = c;
    }
    t.high_quote = data.get(6).copied().filter(|&c| is_prefix(c));
    if let Some(c @ b'1'..=b'3') = data.get(7) {
        t.check = usize::from(c - b'0');
    }
    t.repeat = data.get(8).copied().filter(|&c| is_prefix(c));
    if let Some(caps) = number(9) {
        t.attributes = caps & ATTRIBUTES != 0;
        // More characters of them may follow: each but the last is odd.
        let mut last = 9;
        while number(last).is_some_and(|n| n & 1 == 1) {
            last += 1;
        }
        if caps & LONG_PACKETS != 0 {
            let n = match (number(last + 2), number(last + 3)) {
                (Some(a), Some(b)) => a * 95 + b,
                _ => 500,
            };
            t.long = (n > MAX_SHORT).then_some(n.min(MAX_LONG));
        }
    }
    t
}

impl Terms {
    fn packet(&self, seq: u8, kind: u8, data: &[u8]) -> Vec<u8> {
        self.packet_with(seq, kind, data, self.check)
    }

    fn packet_with(&self, seq: u8, kind: u8, data: &[u8], size: usize) -> Vec<u8> {
        let mut p = self.pad.clone();
        p.push(MARK);
        let from = p.len();
        let after = data.len() + size;
        if after + 2 <= self.short || self.long.is_none() {
            p.extend([tochar(after + 2), tochar(usize::from(seq)), kind]);
        } else {
            p.extend([tochar(0), tochar(usize::from(seq)), kind]);
            p.extend([tochar(after / 95), tochar(after % 95)]);
            let head = check(1, &p[from..]);
            p.extend(head);
        }
        p.extend_from_slice(data);
        let check = check(size, &p[from..]);
        p.extend(check);
        p.push(self.end);
        p
    }

    /// How much data fits in one ordinary packet to the other end.
    fn short_room(&self) -> usize {
        self.short - 2 - self.check
    }

    /// As much of `data` as fits in `room` characters, encoded, and how many
    /// bytes that was.
    fn encode(&self, data: &[u8], room: usize) -> (Vec<u8>, usize) {
        let mut out = Vec::with_capacity(room);
        let mut at = 0;
        while at < data.len() {
            let mut b = data[at];
            let mut run = 1;
            let mut one = Vec::with_capacity(5);
            if let Some(repeat) = self.repeat {
                let same = data[at..].iter().take(94).take_while(|&&x| x == b);
                let n = same.count();
                // Worth it from four on, for the shortest character.
                if n > 3 {
                    run = n;
                    one.extend([repeat, tochar(n)]);
                }
            }
            if let Some(q) = self.high_quote.filter(|_| b >= 128) {
                one.push(q);
                b &= 127;
            }
            let low = b & 127;
            if low < 32 || low == 127 {
                one.extend([CONTROL_QUOTE, ctl(b)]);
            } else if low == CONTROL_QUOTE
                || self.high_quote == Some(low)
                || self.repeat == Some(low)
            {
                one.extend([CONTROL_QUOTE, b]);
            } else {
                one.push(b);
            }
            if out.len() + one.len() > room {
                break;
            }
            out.extend(one);
            at += run;
        }
        (out, at)
    }

    /// Undo the other end's encoding; `None` when it makes no sense. (One
    /// packet can't hold more than about 300 KB.)
    fn decode(&self, data: &[u8]) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(data.len());
        let mut bytes = data.iter().copied();
        while let Some(mut b) = bytes.next() {
            let mut run = 1;
            if Some(b) == self.repeat {
                run = unchar(bytes.next()?)?;
                b = bytes.next()?;
            }
            let mut high = 0;
            if Some(b) == self.high_quote {
                high = 128;
                b = bytes.next()?;
            }
            if b == self.their_quote {
                b = bytes.next()?;
                if (63..=95).contains(&(b & 127)) {
                    b = ctl(b);
                }
            }
            out.resize(out.len() + run, b | high);
        }
        Some(out)
    }
}

/// The other end's reason for stopping, fit to show.
fn message(terms: &Terms, data: &[u8]) -> Option<String> {
    let text = terms.decode(data).unwrap_or_else(|| data.to_vec());
    let text: String = text
        .iter()
        .take(MAX_MESSAGE)
        .map(|&b| {
            if (32..127).contains(&b) {
                b as char
            } else {
                ' '
            }
        })
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn next(seq: u8) -> u8 {
    (seq + 1) % 64
}

fn before(seq: u8) -> u8 {
    (seq + 63) % 64
}

// ---------------------------------------------------------------- receiver

/// A finished file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceivedFile {
    /// A safe bare file name (see [`crate::zmodem::safe_name`]).
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RxState {
    /// Waiting for S.
    Start,
    /// Between files: F or B.
    Between,
    /// In a file: A, D or Z.
    File,
}

/// Receives a batch.
#[derive(Debug)]
pub struct Receiver {
    state: RxState,
    reader: Reader,
    terms: Terms,
    /// The packet we want next, and our answer to the last.
    seq: u8,
    answer: Vec<u8>,
    name: String,
    size: Option<usize>,
    data: Vec<u8>,
    errors: u32,
    done: Vec<ReceivedFile>,
    files: usize,
    bytes: usize,
    status: Status,
    message: Option<String>,
    limit: usize,
}

impl Default for Receiver {
    fn default() -> Self {
        Self::new()
    }
}

impl Receiver {
    /// Says nothing until the sender does, or a timeout passes.
    pub fn new() -> Self {
        Receiver {
            state: RxState::Start,
            reader: Reader::default(),
            terms: Terms::default(),
            seq: 0,
            answer: Vec::new(),
            name: String::new(),
            size: None,
            data: Vec::new(),
            errors: 0,
            done: Vec::new(),
            files: 0,
            bytes: 0,
            status: Status::Handshaking,
            message: None,
            limit: MAX_FILE,
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Why the other end stopped, in its own words.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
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
        (self.state == RxState::File).then_some((self.name.as_str(), self.data.len(), self.size))
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        self.terms.packet(self.seq, b'E', b"Cancelled")
    }

    fn fail(&mut self, why: &'static str) -> Vec<u8> {
        self.status = Status::Failed(why);
        self.terms.packet(self.seq, b'E', why.as_bytes())
    }

    /// Ask for the packet we want, again.
    fn ask_again(&mut self) -> Vec<u8> {
        self.errors += 1;
        let (most, why) = match self.state {
            RxState::Start => (MAX_HANDSHAKES, "the sender didn't start"),
            _ => (MAX_ERRORS, "too many errors"),
        };
        if self.errors > most {
            return self.fail(why);
        }
        self.terms.packet(self.seq, b'N', b"")
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.reader.buf.clear();
        self.ask_again()
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if self.status.is_finished() {
            return out;
        }
        self.reader.buf.extend_from_slice(input);
        let (mut good, mut bad) = (false, false);
        while let Some(p) = self.reader.next(self.terms.check, &mut bad) {
            good = true;
            out.extend(self.on_packet(p));
            if self.status.is_finished() {
                return out;
            }
        }
        // One request for whatever was damaged, unless a good one came too:
        // then the sender has its answer.
        if bad && !good {
            out.extend(self.ask_again());
        }
        out
    }

    fn on_packet(&mut self, p: Packet) -> Vec<u8> {
        match p.kind {
            b'E' => {
                self.message = message(&self.terms, &p.data);
                self.status = Status::CancelledByRemote;
                return Vec::new();
            }
            // Our own packets, sent back by the board.
            b'Y' | b'N' => return Vec::new(),
            _ => {}
        }
        if p.seq != self.seq {
            // The last one again: our answer was lost.
            return if p.seq == before(self.seq) {
                self.answer.clone()
            } else {
                Vec::new()
            };
        }
        let mut reply: &[u8] = b"";
        match (self.state, p.kind) {
            (RxState::Start, b'S') => return self.agree(&p.data),
            (RxState::Start, _) => return self.ask_again(),
            // (X is a file meant for the screen.)
            (RxState::Between, b'F' | b'X') => {
                let Some(mut name) = self.terms.decode(&p.data) else {
                    return self.ask_again();
                };
                name.truncate(MAX_NAME);
                self.name = crate::zmodem::safe_name(&String::from_utf8_lossy(&name));
                self.size = None;
                self.data.clear();
                self.state = RxState::File;
                self.status = Status::Transferring;
            }
            (RxState::Between, b'B') => self.status = Status::Complete,
            (RxState::File, b'A') => {
                self.size = attribute_size(&p.data);
                if self.size.is_some_and(|s| s > self.limit) {
                    return self.fail(TOO_LARGE);
                }
                reply = b"Y";
            }
            (RxState::File, b'D') => {
                let Some(more) = self.terms.decode(&p.data) else {
                    return self.ask_again();
                };
                if self.data.len() + more.len() > self.limit {
                    return self.fail(TOO_LARGE);
                }
                self.data.extend(more);
            }
            (RxState::File, b'Z') => {
                let data = std::mem::take(&mut self.data);
                let name = std::mem::take(&mut self.name);
                self.state = RxState::Between;
                // "D": the sender gave this file up partway.
                if p.data != b"D" {
                    self.files += 1;
                    self.bytes += data.len();
                    self.done.push(ReceivedFile { name, data });
                }
            }
            _ => return self.fail("the sender did something unexpected"),
        }
        self.errors = 0;
        self.answer = self.terms.packet(self.seq, b'Y', reply);
        self.seq = next(self.seq);
        self.answer.clone()
    }

    /// The sender's limits: answer with ours, in the simplest check.
    fn agree(&mut self, data: &[u8]) -> Vec<u8> {
        let mut terms = read_limits(data);
        // A prefix that already means something else can't be agreed to.
        let quotes = [terms.their_quote, CONTROL_QUOTE];
        terms.high_quote = terms.high_quote.filter(|c| !quotes.contains(c));
        let high = terms.high_quote;
        terms.repeat = terms
            .repeat
            .filter(|c| !quotes.contains(c) && Some(*c) != high);
        // Their high prefix, if they need one: our line is 8 bits wide.
        let ours = limits(
            if high.is_some() { b'Y' } else { b'N' },
            terms.check,
            terms.repeat.unwrap_or(b' '),
        );
        self.answer = terms.packet_with(0, b'Y', &ours, 1);
        self.terms = terms;
        self.state = RxState::Between;
        self.errors = 0;
        self.seq = 1;
        self.answer.clone()
    }
}

/// The file's length from an A packet: exact, or in units of 1024.
fn attribute_size(data: &[u8]) -> Option<usize> {
    let (mut exact, mut k) = (None, None);
    let mut rest = data;
    while let [tag, len, more @ ..] = rest {
        let n = unchar(*len)?;
        let value = std::str::from_utf8(more.get(..n)?).unwrap_or_default();
        match tag {
            b'1' => exact = value.trim().parse::<usize>().ok(),
            b'!' => k = value.trim().parse::<usize>().ok(),
            _ => {}
        }
        rest = &more[n..];
    }
    exact.or(k.map(|k| k.saturating_mul(1024)))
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
    /// Sent S.
    Start,
    Name,
    Attributes,
    Data,
    /// Sent Z; `given_up`: the receiver doesn't want the file.
    FileEnd {
        given_up: bool,
    },
    BatchEnd,
}

/// Sends a batch.
#[derive(Debug)]
pub struct Sender {
    files: Vec<OutgoingFile>,
    index: usize,
    offset: usize,
    state: TxState,
    reader: Reader,
    terms: Terms,
    seq: u8,
    /// The packet being answered, and how many file bytes it carries.
    current: Vec<u8>,
    carries: usize,
    errors: u32,
    /// Timeouts a long packet may still take to get through.
    patience: usize,
    sent_files: usize,
    sent_bytes: usize,
    /// The receiver wants no more files.
    enough: bool,
    status: Status,
    message: Option<String>,
}

impl Sender {
    pub fn new(files: Vec<OutgoingFile>) -> Self {
        Sender {
            files,
            index: 0,
            offset: 0,
            state: TxState::Start,
            reader: Reader::default(),
            terms: Terms::default(),
            seq: 0,
            current: Vec::new(),
            carries: 0,
            errors: 0,
            patience: 0,
            sent_files: 0,
            sent_bytes: 0,
            enough: false,
            status: Status::Handshaking,
            message: None,
        }
    }

    /// The opening S packet.
    pub fn start(&mut self) -> Vec<u8> {
        // `Y`: we'd use a high prefix if the other end needs one.
        self.send(b'S', &limits(b'Y', 3, REPEAT))
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Why the other end stopped, in its own words.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// `(files dealt with, files in all, current name, bytes left in it)`.
    pub fn progress(&self) -> (usize, usize, Option<&str>, usize) {
        let file = self.files.get(self.index);
        (
            self.index,
            self.files.len(),
            file.map(|f| f.name.as_str()),
            file.map_or(0, |f| f.data.len() - self.offset),
        )
    }

    /// Files and bytes the receiver took whole.
    pub fn sent(&self) -> (usize, usize) {
        (self.sent_files, self.sent_bytes)
    }

    /// The batch ended in order, and the receiver refused a file or gave
    /// one up.
    pub fn skipped(&self) -> bool {
        self.status == Status::Complete && self.sent_files < self.files.len()
    }

    pub fn cancel(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.status = Status::CancelledByUser;
        self.terms.packet(self.seq, b'E', b"Cancelled")
    }

    pub fn on_timeout(&mut self) -> Vec<u8> {
        if self.status.is_finished() {
            return Vec::new();
        }
        self.reader.buf.clear();
        if self.patience > 0 {
            self.patience -= 1;
            return Vec::new();
        }
        self.resend()
    }

    fn resend(&mut self) -> Vec<u8> {
        self.errors += 1;
        let (most, why) = match self.state {
            TxState::Start => (MAX_HANDSHAKES, "the receiver didn't answer"),
            _ => (MAX_ERRORS, "too many errors"),
        };
        if self.errors > most {
            self.status = Status::Failed(why);
            return self.terms.packet(self.seq, b'E', why.as_bytes());
        }
        self.patience = self.current.len() / SLOW_LINE;
        self.current.clone()
    }

    fn send(&mut self, kind: u8, data: &[u8]) -> Vec<u8> {
        self.current = self.terms.packet(self.seq, kind, data);
        self.patience = self.current.len() / SLOW_LINE;
        self.current.clone()
    }

    pub fn on_bytes(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if self.status.is_finished() {
            return out;
        }
        self.reader.buf.extend_from_slice(input);
        // Until S is answered the check is the simplest one, as it is in
        // that answer. A damaged answer is asked for by a timeout.
        while let Some(p) = self.reader.next(self.terms.check, &mut false) {
            out.extend(self.on_packet(p));
            if self.status.is_finished() {
                break;
            }
        }
        out
    }

    fn on_packet(&mut self, p: Packet) -> Vec<u8> {
        match p.kind {
            b'E' => {
                self.message = message(&self.terms, &p.data);
                self.status = Status::CancelledByRemote;
                Vec::new()
            }
            b'N' if p.seq == self.seq => self.resend(),
            // Asking for the next one says this one arrived.
            b'N' if p.seq == next(self.seq) && self.state != TxState::Start => self.answered(b""),
            b'Y' if p.seq == self.seq => self.answered(&p.data),
            _ => Vec::new(),
        }
    }

    /// The current packet arrived: send the next.
    fn answered(&mut self, data: &[u8]) -> Vec<u8> {
        self.errors = 0;
        self.offset += std::mem::take(&mut self.carries);
        self.seq = next(self.seq);
        match self.state {
            TxState::Start => {
                let theirs = read_limits(data);
                let high = theirs
                    .high_quote
                    .filter(|&c| c != CONTROL_QUOTE && c != theirs.their_quote);
                self.terms = Terms {
                    // They answer with what they agree to; anything but what
                    // we asked for means the simplest check, and no repeats.
                    check: if theirs.check == 3 { 3 } else { 1 },
                    repeat: theirs.repeat.filter(|&r| r == REPEAT && high != Some(r)),
                    high_quote: high,
                    ..theirs
                };
                self.status = Status::Transferring;
                self.next_file()
            }
            TxState::Name if self.terms.attributes => {
                self.state = TxState::Attributes;
                let size = self.files[self.index].data.len().to_string();
                // Type: binary, 8 bits; then the exact length.
                let mut a = vec![b'"', tochar(2), b'B', b'8', b'1', tochar(size.len())];
                a.extend(size.bytes());
                self.send(b'A', &a)
            }
            TxState::Attributes if data.first() == Some(&b'N') => self.end_file(true),
            TxState::Name | TxState::Attributes => {
                self.state = TxState::Data;
                self.next_data()
            }
            // The receiver's user gave up this file (X) or all of them (Z).
            TxState::Data if matches!(data, [b'X' | b'Z', ..]) => {
                self.enough = data[0] == b'Z';
                self.end_file(true)
            }
            TxState::Data => self.next_data(),
            TxState::FileEnd { given_up } => {
                if !given_up {
                    self.sent_files += 1;
                    self.sent_bytes += self.files[self.index].data.len();
                }
                self.index = if self.enough {
                    self.files.len()
                } else {
                    self.index + 1
                };
                self.next_file()
            }
            TxState::BatchEnd => {
                self.status = Status::Complete;
                Vec::new()
            }
        }
    }

    fn next_file(&mut self) -> Vec<u8> {
        self.offset = 0;
        let Some(file) = self.files.get(self.index) else {
            self.state = TxState::BatchEnd;
            return self.send(b'B', b"");
        };
        self.state = TxState::Name;
        let (name, _) = self
            .terms
            .encode(file.name.as_bytes(), self.terms.short_room());
        self.send(b'F', &name)
    }

    fn next_data(&mut self) -> Vec<u8> {
        let left = &self.files[self.index].data[self.offset..];
        if left.is_empty() {
            return self.end_file(false);
        }
        let room = match self.terms.long {
            Some(long) => long - self.terms.check,
            None => self.terms.short_room(),
        };
        let (data, used) = self.terms.encode(left, room);
        self.carries = used;
        self.send(b'D', &data)
    }

    fn end_file(&mut self, given_up: bool) -> Vec<u8> {
        self.state = TxState::FileEnd { given_up };
        self.send(b'Z', if given_up { b"D" } else { b"" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every byte value, long runs, and every prefix character.
    fn awkward() -> Vec<u8> {
        let mut d: Vec<u8> = (0..=255).collect();
        for b in [0, b'#', b'&', b'~', b'?', 127, 128, 0xA3, 0xFE, 255] {
            d.extend(vec![b; 1 + usize::from(b) % 7]);
            d.extend(vec![b; 200]);
        }
        d.extend((0..20_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8));
        d
    }

    fn file(name: &str, data: Vec<u8>) -> OutgoingFile {
        OutgoingFile {
            name: name.into(),
            data,
        }
    }

    /// Run both ends, `damage` changing what's on the line. Timeouts pass
    /// when nothing else happens.
    fn run(
        tx: &mut Sender,
        rx: &mut Receiver,
        mut damage: impl FnMut(&mut Vec<u8>),
    ) -> Vec<ReceivedFile> {
        let mut to_rx = tx.start();
        let mut got = Vec::new();
        for _ in 0..50_000 {
            damage(&mut to_rx);
            let mut to_tx = rx.on_bytes(&to_rx);
            damage(&mut to_tx);
            to_rx = tx.on_bytes(&to_tx);
            got.extend(rx.take_completed());
            if tx.status().is_finished() && rx.status().is_finished() {
                break;
            }
            if to_rx.is_empty() {
                to_rx = tx.on_timeout();
                let mut asked = rx.on_timeout();
                damage(&mut asked);
                to_rx.extend(tx.on_bytes(&asked));
            }
        }
        got
    }

    #[test]
    fn known_packets() {
        // CRC-CCITT as Kermit has it: the usual test string gives 0x2189.
        assert_eq!(crc(b"123456789"), 0x2189);
        assert_eq!(check(3, b"123456789"), [tochar(2), tochar(6), tochar(9)]);
        // NAK 0, the packet every waiting receiver sends.
        assert_eq!(Terms::default().packet(0, b'N', b""), b"\x01# N3\r");
    }

    #[test]
    fn encoding_comes_back_whole() {
        let data = awkward();
        for (high, repeat) in [
            (None, None),
            (None, Some(b'~')),
            (Some(b'&'), None),
            (Some(b'&'), Some(b'~')),
        ] {
            for room in [15, 91, 9000] {
                let t = Terms {
                    high_quote: high,
                    repeat,
                    ..Terms::default()
                };
                let (mut back, mut at) = (Vec::new(), 0);
                while at < data.len() {
                    let (enc, used) = t.encode(&data[at..], room);
                    assert!(used > 0 && enc.len() <= room);
                    assert!(enc.iter().all(|b| b & 127 >= 32 && b & 127 < 127));
                    assert!(high.is_none() || enc.is_ascii());
                    back.extend(t.decode(&enc).unwrap());
                    at += used;
                }
                assert_eq!(back, data);
            }
        }
    }

    #[test]
    fn a_batch_goes_through() {
        let mut tx = Sender::new(vec![
            file("a big.bin", awkward()),
            file("../etc/#small~", b"hi".to_vec()),
            file("empty", Vec::new()),
        ]);
        let mut rx = Receiver::new();
        let got = run(&mut tx, &mut rx, |_| {});
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(rx.status(), &Status::Complete);
        let names: Vec<_> = got.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["a big.bin", "#small~", "empty"]);
        assert_eq!(got[0].data, awkward());
        assert_eq!(got[1].data, b"hi");
        assert!(got[2].data.is_empty());
        let bytes = awkward().len() + 2;
        assert_eq!((tx.sent(), rx.totals()), ((3, bytes), (3, bytes)));
    }

    /// Lost, damaged and doubled packets, in both directions.
    #[test]
    fn a_bad_line_only_slows_it_down() {
        for every in [5, 7, 11] {
            let mut n = 0;
            let mut tx = Sender::new(vec![file("f", awkward()), file("g", awkward())]);
            let mut rx = Receiver::new();
            let got = run(&mut tx, &mut rx, |line| {
                n += 1;
                if line.is_empty() || n % every != 0 {
                    return;
                }
                match n / every % 4 {
                    0 => line.clear(),
                    1 => line[0] = b'x',
                    2 => {
                        let mid = line.len() / 2;
                        line[mid] ^= 4;
                    }
                    _ => line.extend(line.clone()),
                }
            });
            assert_eq!(tx.status(), &Status::Complete, "{every}");
            assert_eq!(rx.status(), &Status::Complete, "{every}");
            assert_eq!(got.len(), 2, "{every}");
            assert!(got.iter().all(|f| f.data == awkward()), "{every}");
        }
    }

    /// An old Kermit: short packets, the simplest check, no repeats, a
    /// 7-bit line, its own prefix, padding and line end.
    #[test]
    fn an_old_kermit_sets_the_terms() {
        let theirs = b"D( \x40*%&1 ";
        let mut rx = Receiver::new();
        let mut old = Terms {
            their_quote: b'%',
            ..Terms::default()
        };
        let answer = rx.on_bytes(&old.packet(0, b'S', theirs));
        assert_eq!(rx.terms.high_quote, Some(b'&'));
        assert_eq!((rx.terms.their_quote, rx.terms.end), (b'%', 10));
        let Read::Good(p, _) = read_packet(&answer, 1) else {
            panic!("{answer:?}")
        };
        assert_eq!(p.data[6..9], [b'Y', b'1', b' ']);
        rx.on_bytes(&old.packet(1, b'F', b"OLD.DAT"));
        // 1, 129, "%" and "~5" in its encoding.
        rx.on_bytes(&old.packet(2, b'D', b"%A&%A%%~5"));
        rx.on_bytes(&old.packet(3, b'Z', b""));
        rx.on_bytes(&old.packet(4, b'B', b""));
        assert_eq!(rx.status(), &Status::Complete);
        assert_eq!(rx.take_completed()[0].data, b"\x01\x81%~5");

        // And sending to one.
        let mut tx = Sender::new(vec![file("F", awkward())]);
        tx.start();
        old.high_quote = Some(b'&');
        let mut packet = tx.on_bytes(&old.packet(0, b'Y', b"D(\"\x40-#&1 "));
        let mut back = Vec::new();
        for seq in 1.. {
            assert_eq!(packet[..2], [0, 0], "padding");
            assert!(packet.len() <= 2 + 2 + 36 + 1 && packet.is_ascii());
            let Read::Good(p, _) = read_packet(&packet[2..], 1) else {
                panic!("{packet:?}")
            };
            match p.kind {
                b'D' => back.extend(
                    Terms {
                        high_quote: Some(b'&'),
                        ..Terms::default()
                    }
                    .decode(&p.data)
                    .unwrap(),
                ),
                b'A' => panic!("no attributes were agreed"),
                b'B' => break,
                _ => {}
            }
            packet = tx.on_bytes(&old.packet((seq % 64) as u8, b'Y', b""));
        }
        assert_eq!(back, awkward());
    }

    #[test]
    fn either_end_can_stop() {
        let mut rx = Receiver::new();
        let mut tx = Sender::new(vec![file("f", awkward())]);
        let answer = rx.on_bytes(&tx.start());
        rx.on_bytes(&tx.on_bytes(&answer));
        tx.on_bytes(&rx.cancel());
        assert_eq!(rx.status(), &Status::CancelledByUser);
        assert_eq!(tx.status(), &Status::CancelledByRemote);
        assert_eq!(tx.message(), Some("Cancelled"));
        assert!(rx.cancel().is_empty() && tx.on_timeout().is_empty());
        // What the board says is shown without its control codes.
        let mut rx = Receiver::new();
        rx.on_bytes(&Terms::default().packet(0, b'E', b"No such#[[2Jfile"));
        assert_eq!(rx.message(), Some("No such [2Jfile"));
    }

    /// The receiver can refuse one file (N to its attributes, X in its
    /// data) or the rest of the batch (Z).
    #[test]
    fn files_can_be_refused() {
        for (at, reply, want) in [
            (b'A', b"N", vec!["two"]),
            (b'D', b"X", vec!["two"]),
            (b'D', b"Z", vec![]),
        ] {
            let mut tx = Sender::new(vec![file("one", awkward()), file("two", vec![1; 9])]);
            let mut rx = Receiver::new();
            let mut line = tx.start();
            let (mut got, mut refused) = (Vec::new(), false);
            while !tx.status().is_finished() {
                let kind = line[3];
                let mut answer = rx.on_bytes(&line);
                if kind == at && !std::mem::replace(&mut refused, true) {
                    answer = rx.terms.packet(before(rx.seq), b'Y', reply);
                }
                line = tx.on_bytes(&answer);
                got.extend(rx.take_completed());
            }
            assert_eq!(tx.status(), &Status::Complete);
            assert_eq!(rx.status(), &Status::Complete);
            let names: Vec<_> = got.iter().map(|f| f.name.as_str()).collect();
            assert_eq!(names, want);
            assert_eq!(tx.sent().0, want.len());
            assert!(tx.skipped(), "a file didn't go");
        }
    }

    #[test]
    fn a_file_that_is_too_large_is_refused() {
        let start = |rx: &mut Receiver| {
            rx.limit = 1000;
            rx.on_bytes(&Terms::default().packet(0, b'S', &limits(b'Y', 1, REPEAT)));
            rx.on_bytes(&Terms::default().packet(1, b'F', b"F"));
        };
        for a in [&b"1$1001"[..], b"!!1", b"!4999999999999999999999"] {
            let mut rx = Receiver::new();
            start(&mut rx);
            rx.on_bytes(&Terms::default().packet(2, b'A', a));
            let too_large = rx.status() == &Status::Failed(TOO_LARGE);
            // (A size that isn't a number says nothing.)
            assert_eq!(too_large, a.len() < 10, "{a:?}");
        }
        // Without its size, the data itself: 11 runs of 94.
        let mut rx = Receiver::new();
        start(&mut rx);
        rx.on_bytes(&Terms::default().packet(2, b'D', &b"~~A".repeat(11)));
        assert_eq!(rx.status(), &Status::Failed(TOO_LARGE));
    }

    #[test]
    fn a_first_packet_is_spotted_however_it_arrives() {
        let s = Sender::new(vec![]).start();
        let mut stream = b"Begin your download\r\n\x01 oops \x01# N3\r".to_vec();
        let at = stream.len();
        stream.extend(&s);
        let mut tail = Vec::new();
        let (rest, found) = spot(&mut tail, &stream).unwrap();
        assert_eq!((rest.as_slice(), found), (&stream[at..], at));
        for cut in at + 1..at + s.len() - 1 {
            let mut tail = Vec::new();
            assert_eq!(spot(&mut tail, &stream[..cut]), None, "{cut}");
            let (rest, found) = spot(&mut tail, &stream[cut..]).unwrap();
            assert_eq!((rest.as_slice(), found), (&stream[at..], 0), "{cut}");
        }
        // Not a damaged one, nor any other packet.
        let mut bad = s.clone();
        bad[6] ^= 1;
        let t = Terms::default();
        for other in [bad, t.packet(1, b'S', b"~*"), t.packet(0, b'F', b"X")] {
            assert_eq!(spot(&mut Vec::new(), &other), None);
        }
    }

    #[test]
    fn both_give_up_on_silence() {
        let mut rx = Receiver::new();
        let mut tx = Sender::new(vec![file("f", vec![1])]);
        tx.start();
        for _ in 0..MAX_HANDSHAKES {
            assert_eq!(rx.on_timeout(), b"\x01# N3\r");
            assert_eq!(tx.on_timeout(), tx.current);
        }
        rx.on_timeout();
        tx.on_timeout();
        assert_eq!(rx.status(), &Status::Failed("the sender didn't start"));
        assert_eq!(tx.status(), &Status::Failed("the receiver didn't answer"));
    }

    /// A long packet isn't sent again while a slow line still carries it.
    #[test]
    fn a_long_packet_is_given_time() {
        let mut tx = Sender::new(vec![file("f", awkward())]);
        let mut rx = Receiver::new();
        let mut line = tx.start();
        while line.len() < 5000 {
            line = tx.on_bytes(&rx.on_bytes(&line));
        }
        let waits = line.len() / SLOW_LINE;
        assert!(waits >= 8);
        for _ in 0..waits {
            assert!(tx.on_timeout().is_empty());
        }
        assert_eq!(tx.on_timeout(), line);
    }
}
