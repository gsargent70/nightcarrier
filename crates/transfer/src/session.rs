//! A running transfer: wraps a protocol engine with its retry timer and
//! progress messages. Time is passed in, so this is
//! deterministic to test and independent of any UI or socket.

use std::time::{Duration, Instant};

use crate::{Status, TIMEOUT_MS, kermit, multi, punter, xmodem, ymodem, zmodem};

/// ZMODEM waits longer before re-asking: senders may pause between files.
const ZMODEM_TIMEOUT_MS: u64 = 5000;
/// So does Kermit, whose other end keeps time as well.
const KERMIT_TIMEOUT_MS: u64 = 5000;

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    XmodemReceive,
    XmodemSend,
    Xmodem1kSend,
    PunterReceive,
    PunterSend,
    MultiPunterReceive,
    MultiPunterSend,
    YmodemReceive,
    YmodemGReceive,
    YmodemSend,
    ZmodemReceive,
    ZmodemSend,
    KermitReceive,
    KermitSend,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::XmodemReceive => "Xmodem receive",
            Kind::XmodemSend => "Xmodem send",
            Kind::Xmodem1kSend => "Xmodem-1k send",
            Kind::PunterReceive => "Punter receive",
            Kind::PunterSend => "Punter send",
            Kind::MultiPunterReceive => "Multi-Punter receive",
            Kind::MultiPunterSend => "Multi-Punter send",
            Kind::YmodemReceive => "Ymodem receive",
            Kind::YmodemGReceive => "Ymodem-G receive",
            Kind::YmodemSend => "Ymodem send",
            Kind::ZmodemReceive => "Zmodem receive",
            Kind::ZmodemSend => "Zmodem send",
            Kind::KermitReceive => "Kermit receive",
            Kind::KermitSend => "Kermit send",
        }
    }

    /// Protocol name for status messages.
    pub fn protocol(self) -> &'static str {
        match self {
            Kind::PunterReceive | Kind::PunterSend => "Punter",
            Kind::MultiPunterReceive | Kind::MultiPunterSend => "Multi-Punter",
            Kind::YmodemReceive | Kind::YmodemSend => "Ymodem",
            Kind::YmodemGReceive => "Ymodem-G",
            Kind::ZmodemReceive | Kind::ZmodemSend => "Zmodem",
            Kind::KermitReceive | Kind::KermitSend => "Kermit",
            _ => "Xmodem",
        }
    }

    pub fn is_receive(self) -> bool {
        matches!(
            self,
            Kind::XmodemReceive
                | Kind::PunterReceive
                | Kind::MultiPunterReceive
                | Kind::YmodemReceive
                | Kind::YmodemGReceive
                | Kind::ZmodemReceive
                | Kind::KermitReceive
        )
    }

    /// Receives any number of files, each saved as it arrives.
    pub fn is_batch_receive(self) -> bool {
        self.is_receive() && !matches!(self, Kind::XmodemReceive | Kind::PunterReceive)
    }

    /// Sends any number of files.
    pub fn is_batch_send(self) -> bool {
        matches!(
            self,
            Kind::MultiPunterSend | Kind::YmodemSend | Kind::KermitSend
        )
    }

    /// A Commodore protocol, offered only where the machine has it.
    pub fn is_punter(self) -> bool {
        matches!(
            self,
            Kind::PunterReceive
                | Kind::PunterSend
                | Kind::MultiPunterReceive
                | Kind::MultiPunterSend
        )
    }
}

#[derive(Debug)]
enum Engine {
    XmodemReceive(xmodem::Receiver),
    XmodemSend(xmodem::Sender),
    PunterReceive(punter::Receiver),
    PunterSend(punter::Sender),
    MultiReceive(multi::Receiver),
    MultiSend(multi::Sender),
    YmodemReceive(ymodem::Receiver),
    YmodemSend(ymodem::Sender),
    ZmodemReceive(zmodem::Receiver),
    ZmodemSend(zmodem::Sender),
    KermitReceive(kermit::Receiver),
    KermitSend(kermit::Sender),
}

/// Dispatch a method call to whichever engine is running.
macro_rules! each {
    ($engine:expr, $e:ident => $body:expr) => {
        match $engine {
            Engine::XmodemReceive($e) => $body,
            Engine::XmodemSend($e) => $body,
            Engine::PunterReceive($e) => $body,
            Engine::PunterSend($e) => $body,
            Engine::MultiReceive($e) => $body,
            Engine::MultiSend($e) => $body,
            Engine::YmodemReceive($e) => $body,
            Engine::YmodemSend($e) => $body,
            Engine::ZmodemReceive($e) => $body,
            Engine::ZmodemSend($e) => $body,
            Engine::KermitReceive($e) => $body,
            Engine::KermitSend($e) => $body,
        }
    };
}

#[derive(Debug)]
pub struct Transfer {
    kind: Kind,
    engine: Engine,
    last_activity: Instant,
    timeout: Duration,
}

impl Transfer {
    /// Start an XMODEM receive. Returns the transfer and the handshake to
    /// transmit.
    pub fn xmodem_receive(now: Instant) -> (Transfer, Vec<u8>) {
        let mut rx = xmodem::Receiver::new();
        let out = rx.start();
        let t = Transfer::new(Kind::XmodemReceive, Engine::XmodemReceive(rx), now);
        (t, out)
    }

    /// Start an XMODEM send; the receiver's handshake starts the flow.
    pub fn xmodem_send(data: Vec<u8>, one_k: bool, now: Instant) -> Transfer {
        let kind = if one_k {
            Kind::Xmodem1kSend
        } else {
            Kind::XmodemSend
        };
        let engine = Engine::XmodemSend(xmodem::Sender::new(data, one_k));
        Transfer::new(kind, engine, now)
    }

    /// Start a Punter receive. Returns the transfer and the opening `GOO`.
    pub fn punter_receive(now: Instant) -> (Transfer, Vec<u8>) {
        let mut rx = punter::Receiver::new();
        let out = rx.start();
        let t = Transfer::new(Kind::PunterReceive, Engine::PunterReceive(rx), now);
        (t, out)
    }

    /// Start a Punter send. `file_type`: [`punter::FILE_TYPE_PRG`] or
    /// [`punter::FILE_TYPE_SEQ`].
    pub fn punter_send(data: &[u8], file_type: u8, now: Instant) -> Transfer {
        let engine = Engine::PunterSend(punter::Sender::new(data, file_type));
        Transfer::new(Kind::PunterSend, engine, now)
    }

    /// Start a Multi-Punter receive: wait for the sender's first header.
    pub fn multi_punter_receive(now: Instant) -> Transfer {
        Transfer::new(
            Kind::MultiPunterReceive,
            Engine::MultiReceive(multi::Receiver::new()),
            now,
        )
    }

    /// Start a Multi-Punter receive from a header spotted on screen.
    /// Returns the transfer and the opening `GOO`.
    pub fn multi_punter_from_header(header: multi::Header, now: Instant) -> (Transfer, Vec<u8>) {
        let (rx, out) = multi::Receiver::with_header(header);
        let t = Transfer::new(Kind::MultiPunterReceive, Engine::MultiReceive(rx), now);
        (t, out)
    }

    /// Start a Multi-Punter send. Returns the transfer and the first header.
    pub fn multi_punter_send(files: Vec<multi::OutgoingFile>, now: Instant) -> (Transfer, Vec<u8>) {
        let mut tx = multi::Sender::new(files);
        let out = tx.start();
        let t = Transfer::new(Kind::MultiPunterSend, Engine::MultiSend(tx), now);
        (t, out)
    }

    /// Start a YMODEM batch receive (`g`: YMODEM-G). Returns the transfer
    /// and the opening `C` / `G`. Files come out of [`Transfer::take_files`].
    pub fn ymodem_receive(g: bool, now: Instant) -> (Transfer, Vec<u8>) {
        let mut rx = ymodem::Receiver::new(g);
        let out = rx.start();
        let kind = if g {
            Kind::YmodemGReceive
        } else {
            Kind::YmodemReceive
        };
        let t = Transfer::new(kind, Engine::YmodemReceive(rx), now);
        (t, out)
    }

    /// Start a YMODEM batch send; the receiver's `C` or `G` starts it.
    pub fn ymodem_send(files: Vec<ymodem::OutgoingFile>, now: Instant) -> Transfer {
        let engine = Engine::YmodemSend(ymodem::Sender::new(files));
        Transfer::new(Kind::YmodemSend, engine, now)
    }

    /// Start a ZMODEM receive (batch). Returns the transfer and our
    /// `ZRINIT`. Finished files come out of [`Transfer::take_files`].
    pub fn zmodem_receive(now: Instant) -> (Transfer, Vec<u8>) {
        let mut rx = zmodem::Receiver::new();
        let out = rx.start();
        let t = Transfer::new(Kind::ZmodemReceive, Engine::ZmodemReceive(rx), now);
        (t, out)
    }

    /// Start a ZMODEM send of one file. Returns the transfer and the
    /// opening `rz` + `ZRQINIT`.
    pub fn zmodem_send(name: &str, data: Vec<u8>, now: Instant) -> (Transfer, Vec<u8>) {
        let mut tx = zmodem::Sender::new(name, data);
        let out = tx.start();
        let t = Transfer::new(Kind::ZmodemSend, Engine::ZmodemSend(tx), now);
        (t, out)
    }

    /// Start a Kermit receive (batch). Nothing is sent until the sender
    /// speaks or a while passes. Files come out of [`Transfer::take_files`].
    pub fn kermit_receive(now: Instant) -> (Transfer, Vec<u8>) {
        let engine = Engine::KermitReceive(kermit::Receiver::new());
        (Transfer::new(Kind::KermitReceive, engine, now), Vec::new())
    }

    /// Start a Kermit batch send. Returns the transfer and the first packet.
    pub fn kermit_send(files: Vec<kermit::OutgoingFile>, now: Instant) -> (Transfer, Vec<u8>) {
        let mut tx = kermit::Sender::new(files);
        let out = tx.start();
        let t = Transfer::new(Kind::KermitSend, Engine::KermitSend(tx), now);
        (t, out)
    }

    fn new(kind: Kind, engine: Engine, now: Instant) -> Transfer {
        let ms = match kind {
            Kind::ZmodemReceive | Kind::ZmodemSend => ZMODEM_TIMEOUT_MS,
            Kind::KermitReceive | Kind::KermitSend => KERMIT_TIMEOUT_MS,
            _ => TIMEOUT_MS,
        };
        Transfer {
            kind,
            engine,
            last_activity: now,
            timeout: Duration::from_millis(ms),
        }
    }

    /// ZMODEM, YMODEM and Kermit files finished since the last call (each has a
    /// safe name).
    pub fn take_files(&mut self) -> Vec<zmodem::ReceivedFile> {
        match &mut self.engine {
            Engine::ZmodemReceive(r) => r.take_completed(),
            Engine::YmodemReceive(r) => r
                .take_completed()
                .into_iter()
                .map(|f| zmodem::ReceivedFile {
                    name: f.name,
                    data: f.data,
                })
                .collect(),
            Engine::KermitReceive(r) => r
                .take_completed()
                .into_iter()
                .map(|f| zmodem::ReceivedFile {
                    name: f.name,
                    data: f.data,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Multi-Punter files finished since the last call.
    pub fn take_punter_files(&mut self) -> Vec<multi::ReceivedFile> {
        match &mut self.engine {
            Engine::MultiReceive(r) => r.take_completed(),
            _ => Vec::new(),
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn status(&self) -> &Status {
        each!(&self.engine, e => e.status())
    }

    /// The other end turned a file down (ZMODEM's skip, Kermit's refusal):
    /// the transfer completed, and the file didn't go.
    pub fn skipped(&self) -> bool {
        match &self.engine {
            Engine::ZmodemSend(s) => s.skipped(),
            Engine::KermitSend(s) => s.skipped(),
            _ => false,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.status().is_finished()
    }

    /// Feed received bytes; returns bytes to transmit.
    pub fn on_bytes(&mut self, input: &[u8], now: Instant) -> Vec<u8> {
        self.last_activity = now;
        each!(&mut self.engine, e => e.on_bytes(input))
    }

    /// A file is being sent without waiting for answers (YMODEM-G):
    /// [`Transfer::poll`] gives the next piece each time.
    pub fn streaming(&self) -> bool {
        matches!(&self.engine, Engine::YmodemSend(s) if s.streaming())
    }

    /// What was sent is still leaving, so an answer can't be due yet.
    pub fn still_sending(&mut self, now: Instant) {
        self.last_activity = now;
    }

    /// Call regularly, while the line has room for more; fires the protocol
    /// timeout after [`TIMEOUT_MS`] of silence. Returns bytes to transmit.
    pub fn poll(&mut self, now: Instant) -> Vec<u8> {
        if let Engine::YmodemSend(s) = &mut self.engine
            && s.streaming()
        {
            self.last_activity = now;
            return s.more();
        }
        if self.is_finished() || now.duration_since(self.last_activity) < self.timeout {
            return Vec::new();
        }
        self.last_activity = now;
        each!(&mut self.engine, e => e.on_timeout())
    }

    /// The connection closed. A YMODEM receive between files (the sender
    /// hung up instead of sending the end block) counts as complete.
    pub fn on_hangup(&mut self) {
        if let Engine::YmodemReceive(r) = &mut self.engine {
            r.on_hangup();
        }
    }

    /// Abort; returns the cancel sequence to transmit (none for Punter).
    pub fn cancel(&mut self) -> Vec<u8> {
        each!(&mut self.engine, e => e.cancel())
    }

    /// Bytes received so far (receive transfers only).
    pub fn received(&self) -> Option<&[u8]> {
        match &self.engine {
            Engine::XmodemReceive(r) => Some(r.data()),
            Engine::PunterReceive(r) => Some(r.data()),
            _ => None,
        }
    }

    /// Punter file type announced by the sender (1 = PRG, 2 = SEQ).
    pub fn file_type(&self) -> Option<u8> {
        match &self.engine {
            Engine::PunterReceive(r) => r.file_type(),
            _ => None,
        }
    }

    /// The completed file. `strip_padding` removes XMODEM's trailing `SUB`
    /// bytes (Punter has exact lengths). `None` unless this is a receive
    /// that completed successfully.
    pub fn into_received(self, strip_padding: bool) -> Option<Vec<u8>> {
        if self.status() != &Status::Complete {
            return None;
        }
        match self.engine {
            Engine::XmodemReceive(r) if strip_padding => Some(r.trimmed_data().to_vec()),
            Engine::XmodemReceive(r) => Some(r.into_data()),
            Engine::PunterReceive(r) => Some(r.into_data()),
            _ => None,
        }
    }

    fn sent_and_remaining(&self) -> (usize, usize) {
        match &self.engine {
            Engine::XmodemSend(s) => (s.sent(), s.remaining()),
            Engine::PunterSend(s) => (s.sent(), s.remaining()),
            Engine::MultiSend(s) => (s.sent(), s.progress().3),
            Engine::YmodemSend(s) => (s.sent(), s.progress().3),
            Engine::ZmodemSend(s) => (s.sent(), s.remaining()),
            Engine::KermitSend(s) => (s.sent().1, s.progress().3),
            _ => (0, 0),
        }
    }

    /// Status-bar text.
    pub fn progress_text(&self) -> String {
        match &self.engine {
            Engine::ZmodemReceive(r) => return zmodem_receive_text(r),
            Engine::MultiReceive(r) => return multi_receive_text(r),
            Engine::MultiSend(s) => return multi_send_text(s),
            Engine::YmodemReceive(r) => {
                return batch_receive_text(
                    self.kind.protocol(),
                    r.status(),
                    r.totals(),
                    r.progress(),
                    None,
                );
            }
            Engine::KermitReceive(r) => {
                return batch_receive_text(
                    "Kermit",
                    r.status(),
                    r.totals(),
                    r.progress(),
                    r.message(),
                );
            }
            Engine::KermitSend(s) => return kermit_send_text(s),
            Engine::YmodemSend(s) => return ymodem_send_text(s),
            _ => {}
        }
        let p = self.kind.protocol();
        let got = self.received().map_or(0, <[u8]>::len);
        let (sent, left) = self.sent_and_remaining();
        let rx = self.kind.is_receive();
        match self.status() {
            Status::CancelledByRemote => format!("{p} cancelled by endpoint"),
            Status::CancelledByUser => format!("{p} cancelled by user"),
            Status::Failed(why) => format!("{p} failed: {why}"),
            Status::Handshaking if rx => format!("{p} receive; handshaking"),
            Status::Handshaking => format!("{p} send; handshaking"),
            Status::Transferring if rx => format!("{p} receiving: {got} bytes"),
            Status::Transferring => format!("{p} sending: {left} bytes left"),
            Status::Complete if rx => format!("{p} received {got} bytes"),
            Status::Complete => format!("{p} sent {sent} bytes"),
        }
    }
}

/// A PETSCII name for the status bar.
fn shown_name(name: &[u8]) -> String {
    name.iter()
        .map(|&b| match b & 0x7F {
            c @ 0x20..=0x7E => c as char,
            _ => '?',
        })
        .collect()
}

fn files_text(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

fn multi_receive_text(r: &multi::Receiver) -> String {
    let (files, bytes) = r.totals();
    let done = if files > 0 {
        format!(" ({} done, {bytes} bytes)", files_text(files))
    } else {
        String::new()
    };
    match (r.status(), r.progress()) {
        (Status::CancelledByRemote, _) => format!("Multi-Punter cancelled by endpoint{done}"),
        (Status::CancelledByUser, _) => format!("Multi-Punter cancelled by user{done}"),
        (Status::Failed(why), _) => format!("Multi-Punter failed: {why}{done}"),
        (Status::Complete, _) => {
            format!("Multi-Punter received {}, {bytes} bytes", files_text(files))
        }
        (_, Some((name, got))) => {
            format!(
                "Multi-Punter receiving {}: {got} bytes{done}",
                shown_name(name)
            )
        }
        (_, None) => format!("Multi-Punter receive; waiting for the next file{done}"),
    }
}

fn multi_send_text(s: &multi::Sender) -> String {
    let (sent, total, name, left) = s.progress();
    match (s.status(), name) {
        (Status::CancelledByRemote, _) => "Multi-Punter cancelled by endpoint".into(),
        (Status::CancelledByUser, _) => "Multi-Punter cancelled by user".into(),
        (Status::Failed(why), _) => format!("Multi-Punter failed: {why} ({sent} of {total} sent)"),
        (Status::Complete, _) => {
            format!("Multi-Punter sent {}, {} bytes", files_text(sent), s.sent())
        }
        (_, Some(name)) => format!(
            "Multi-Punter sending {} ({} of {total}): {left} bytes left",
            shown_name(name),
            sent + 1
        ),
        (_, None) => format!("Multi-Punter send; {sent} of {total} sent"),
    }
}

/// A batch receive's text. `message`: why the other end stopped, in its
/// own words.
fn batch_receive_text(
    p: &str,
    status: &Status,
    (files, bytes): (usize, usize),
    progress: Option<(&str, usize, Option<usize>)>,
    message: Option<&str>,
) -> String {
    let done = if files > 0 {
        format!(" ({} done, {bytes} bytes)", files_text(files))
    } else {
        String::new()
    };
    match (status, progress) {
        (Status::CancelledByRemote, _) if message.is_some() => {
            format!(
                "{p} stopped by endpoint: {}{done}",
                message.unwrap_or_default()
            )
        }
        (Status::CancelledByRemote, _) => format!("{p} cancelled by endpoint{done}"),
        (Status::CancelledByUser, _) => format!("{p} cancelled by user{done}"),
        (Status::Failed(why), _) => format!("{p} failed: {why}{done}"),
        (Status::Complete, _) => format!("{p} received {}, {bytes} bytes", files_text(files)),
        (_, Some((name, got, Some(size)))) => {
            format!("{p} receiving {name}: {got} of {size} bytes{done}")
        }
        (_, Some((name, got, None))) => format!("{p} receiving {name}: {got} bytes{done}"),
        (_, None) => format!("{p} receive; waiting for the sender{done}"),
    }
}

fn ymodem_send_text(s: &ymodem::Sender) -> String {
    let (sent, total, name, left) = s.progress();
    match (s.status(), name) {
        (Status::CancelledByRemote, _) => "Ymodem cancelled by endpoint".into(),
        (Status::CancelledByUser, _) => "Ymodem cancelled by user".into(),
        (Status::Failed(why), _) => format!("Ymodem failed: {why} ({sent} of {total} sent)"),
        (Status::Complete, _) => format!("Ymodem sent {}, {} bytes", files_text(sent), s.sent()),
        (Status::Handshaking, _) => "Ymodem send; waiting for the receiver".into(),
        (_, Some(name)) => format!(
            "Ymodem sending {name} ({} of {total}): {left} bytes left",
            sent + 1
        ),
        (_, None) => format!("Ymodem send; {sent} of {total} sent"),
    }
}

fn kermit_send_text(s: &kermit::Sender) -> String {
    let (index, total, name, left) = s.progress();
    let (sent, bytes) = s.sent();
    match (s.status(), name) {
        (Status::CancelledByRemote, _) => match s.message() {
            Some(why) => format!("Kermit stopped by endpoint: {why} ({sent} of {total} sent)"),
            None => format!("Kermit cancelled by endpoint ({sent} of {total} sent)"),
        },
        (Status::CancelledByUser, _) => "Kermit cancelled by user".into(),
        (Status::Failed(why), _) => format!("Kermit failed: {why} ({sent} of {total} sent)"),
        (Status::Complete, _) if sent < total => {
            format!("Kermit sent {sent} of {total} files; the board refused the rest")
        }
        (Status::Complete, _) => format!("Kermit sent {}, {bytes} bytes", files_text(sent)),
        (Status::Handshaking, _) => "Kermit send; waiting for the receiver".into(),
        (_, Some(name)) => format!(
            "Kermit sending {name} ({} of {total}): {left} bytes left",
            index + 1
        ),
        (_, None) => format!("Kermit send; {sent} of {total} sent"),
    }
}

fn zmodem_receive_text(r: &zmodem::Receiver) -> String {
    let (files, bytes) = r.totals();
    let done = match files {
        0 => String::new(),
        1 => format!(" (1 file, {bytes} bytes done)"),
        n => format!(" ({n} files, {bytes} bytes done)"),
    };
    match (r.status(), r.progress()) {
        (Status::CancelledByRemote, _) => format!("Zmodem cancelled by endpoint{done}"),
        (Status::CancelledByUser, _) => format!("Zmodem cancelled by user{done}"),
        (Status::Failed(why), _) => format!("Zmodem failed: {why}{done}"),
        (Status::Complete, _) => match files {
            1 => format!("Zmodem received 1 file, {bytes} bytes"),
            n => format!("Zmodem received {n} files, {bytes} bytes"),
        },
        (_, Some((name, got, Some(size)))) => {
            format!("Zmodem receiving {name}: {got} of {size} bytes{done}")
        }
        (_, Some((name, got, None))) => format!("Zmodem receiving {name}: {got} bytes{done}"),
        (_, None) => format!("Zmodem receive; waiting for the sender{done}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xmodem::{CAN, CRC_REQUEST, NAK};

    fn data(n: usize) -> Vec<u8> {
        (0..n).map(|i| i as u8 ^ 0x5A).collect()
    }

    #[test]
    fn send_and_receive_sessions_complete() {
        let t0 = Instant::now();
        let file = data(700);
        let (mut rx, mut to_tx) = Transfer::xmodem_receive(t0);
        let mut tx = Transfer::xmodem_send(file.clone(), true, t0);
        assert_eq!(rx.progress_text(), "Xmodem receive; handshaking");
        assert_eq!(tx.progress_text(), "Xmodem send; handshaking");
        for _ in 0..100 {
            let to_rx = tx.on_bytes(&to_tx, t0);
            to_tx = rx.on_bytes(&to_rx, t0);
            if rx.is_finished() && tx.is_finished() {
                break;
            }
        }
        assert_eq!(tx.progress_text(), "Xmodem sent 700 bytes");
        assert_eq!(rx.progress_text(), "Xmodem received 768 bytes");
        assert_eq!(rx.into_received(true).unwrap(), file);
    }

    #[test]
    fn timeout_fires_only_after_silence() {
        let t0 = Instant::now();
        let (mut rx, first) = Transfer::xmodem_receive(t0);
        assert_eq!(first, [CRC_REQUEST]);
        assert!(rx.poll(t0 + Duration::from_millis(1999)).is_empty());
        assert_eq!(rx.poll(t0 + Duration::from_millis(2000)), [CRC_REQUEST]);
        assert!(rx.poll(t0 + Duration::from_millis(2500)).is_empty());
        assert_eq!(rx.poll(t0 + Duration::from_millis(4000)), [CRC_REQUEST]);
        // fourth attempt falls back to checksum mode
        assert_eq!(rx.poll(t0 + Duration::from_millis(6000)), [NAK]);
    }

    #[test]
    fn punter_sessions_complete() {
        let t0 = Instant::now();
        let file = data(600);
        let (mut rx, mut to_tx) = Transfer::punter_receive(t0);
        let mut tx = Transfer::punter_send(&file, punter::FILE_TYPE_SEQ, t0);
        assert_eq!(rx.progress_text(), "Punter receive; handshaking");
        for _ in 0..100 {
            let to_rx = tx.on_bytes(&to_tx, t0);
            to_tx = rx.on_bytes(&to_rx, t0);
            if rx.is_finished() && tx.is_finished() {
                break;
            }
        }
        assert_eq!(tx.progress_text(), "Punter sent 600 bytes");
        assert_eq!(rx.progress_text(), "Punter received 600 bytes");
        assert_eq!(rx.file_type(), Some(punter::FILE_TYPE_SEQ));
        assert_eq!(rx.into_received(true).unwrap(), file);
    }

    #[test]
    fn zmodem_sessions_complete() {
        let t0 = Instant::now();
        let file = data(5000);
        let (mut rx, mut to_tx) = Transfer::zmodem_receive(t0);
        let (mut tx, mut to_rx) = Transfer::zmodem_send("../A.TXT", file.clone(), t0);
        assert_eq!(rx.progress_text(), "Zmodem receive; waiting for the sender");
        let mut files = Vec::new();
        for _ in 0..100 {
            let r = rx.on_bytes(&to_rx, t0);
            to_rx = tx.on_bytes(&to_tx, t0);
            to_tx = r;
            files.extend(rx.take_files());
            if rx.is_finished() && tx.is_finished() {
                break;
            }
        }
        assert_eq!(tx.progress_text(), "Zmodem sent 5000 bytes");
        assert_eq!(rx.progress_text(), "Zmodem received 1 file, 5000 bytes");
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].name.as_str(), &files[0].data), ("A.TXT", &file));
    }

    #[test]
    fn multi_punter_sessions_complete() {
        let t0 = Instant::now();
        let mut rx = Transfer::multi_punter_receive(t0);
        let files = vec![
            multi::OutgoingFile {
                name: b"ONE".to_vec(),
                kind: b'P',
                data: data(300),
            },
            multi::OutgoingFile {
                name: b"TWO".to_vec(),
                kind: b'S',
                data: data(10),
            },
        ];
        let (mut tx, mut to_rx) = Transfer::multi_punter_send(files, t0);
        assert_eq!(
            rx.progress_text(),
            "Multi-Punter receive; waiting for the next file"
        );
        assert_eq!(
            tx.progress_text(),
            "Multi-Punter sending ONE (1 of 2): 300 bytes left"
        );
        let mut got = Vec::new();
        let mut now = t0;
        for _ in 0..1000 {
            let to_tx = rx.on_bytes(&to_rx, now);
            to_rx = tx.on_bytes(&to_tx, now);
            got.extend(rx.take_punter_files());
            if rx.is_finished() && tx.is_finished() {
                break;
            }
            if to_rx.is_empty() && to_tx.is_empty() {
                now += Duration::from_millis(TIMEOUT_MS);
                let to_tx = rx.poll(now);
                to_rx = tx.poll(now);
                to_rx.extend(tx.on_bytes(&to_tx, now));
            }
        }
        assert_eq!(tx.progress_text(), "Multi-Punter sent 2 files, 310 bytes");
        assert_eq!(
            rx.progress_text(),
            "Multi-Punter received 2 files, 310 bytes"
        );
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].data, data(10));
    }

    #[test]
    fn ymodem_sessions_complete() {
        let t0 = Instant::now();
        let files = vec![
            ymodem::OutgoingFile {
                name: "A.BIN".into(),
                data: data(3000),
            },
            ymodem::OutgoingFile {
                name: "B.TXT".into(),
                data: data(5),
            },
        ];
        for g in [false, true] {
            let (mut rx, mut to_tx) = Transfer::ymodem_receive(g, t0);
            let mut tx = Transfer::ymodem_send(files.clone(), t0);
            assert_eq!(tx.progress_text(), "Ymodem send; waiting for the receiver");
            let mut got = Vec::new();
            for _ in 0..1000 {
                let to_rx = tx.on_bytes(&to_tx, t0);
                to_tx = rx.on_bytes(&to_rx, t0);
                got.extend(rx.take_files());
                if rx.is_finished() && tx.is_finished() {
                    break;
                }
            }
            assert_eq!(tx.progress_text(), "Ymodem sent 2 files, 3005 bytes");
            let p = if g { "Ymodem-G" } else { "Ymodem" };
            assert_eq!(
                rx.progress_text(),
                format!("{p} received 2 files, 3005 bytes")
            );
            assert_eq!(got[0].data, data(3000));
            assert_eq!(got[1].name, "B.TXT");
        }
    }

    /// A megabyte by YMODEM-G to a board on a 14,400 bps modem, with half
    /// a megabyte of room in the systems between: it takes 12 minutes, and
    /// used to be given up 12 seconds after the last byte was handed over.
    #[test]
    fn ymodem_g_waits_for_a_slow_line() {
        let mut now = Instant::now();
        let file = data(1 << 20);
        let (mut rx, mut to_tx) = Transfer::ymodem_receive(true, now);
        let mut tx = Transfer::ymodem_send(
            vec![ymodem::OutgoingFile {
                name: "BIG.BIN".into(),
                data: file.clone(),
            }],
            now,
        );
        // Handed over; then on its way.
        let (mut waiting, mut between) = (Vec::new(), std::collections::VecDeque::new());
        let mut got = Vec::new();
        let mut most = 0;
        for _ in 0..3000 {
            now += Duration::from_millis(500);
            waiting.extend(tx.on_bytes(&std::mem::take(&mut to_tx), now));
            let room = (1usize << 19).saturating_sub(between.len());
            let leaving = room.min(waiting.len());
            between.extend(waiting.drain(..leaving));
            if leaving > 0 && !waiting.is_empty() {
                tx.still_sending(now);
            }
            if waiting.len() < 64 * 1024 {
                waiting.extend(tx.poll(now));
            }
            most = most.max(waiting.len());
            let arrived: Vec<u8> = between.drain(..between.len().min(720)).collect();
            to_tx = rx.on_bytes(&arrived, now);
            to_tx.extend(rx.poll(now));
            got.extend(rx.take_files());
            if rx.is_finished() && tx.is_finished() {
                break;
            }
        }
        assert_eq!(tx.status(), &Status::Complete);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].data, file);
        assert!(most < 100 * 1024, "handed over a piece at a time: {most}");
    }

    /// A receiver that never answers the end of the file is given up.
    #[test]
    fn ymodem_g_gives_up_in_the_end() {
        let mut now = Instant::now();
        let mut tx = Transfer::ymodem_send(
            vec![ymodem::OutgoingFile {
                name: "A".into(),
                data: data(5000),
            }],
            now,
        );
        tx.on_bytes(b"G", now);
        tx.on_bytes(&[0x06], now);
        assert!(!tx.on_bytes(b"G", now).is_empty());
        let start = now;
        while !tx.is_finished() {
            now += Duration::from_secs(1);
            // Not with the EOT again: it would come in the middle of what
            // follows.
            let sent = tx.poll(now);
            assert!(sent.is_empty() || tx.is_finished(), "{sent:?}");
        }
        let took = now.duration_since(start).as_secs();
        assert!((60..90).contains(&took), "{took} s");
    }

    #[test]
    fn kermit_sessions_complete() {
        let t0 = Instant::now();
        let file = |name: &str, n| kermit::OutgoingFile {
            name: name.into(),
            data: data(n),
        };
        let (mut rx, first) = Transfer::kermit_receive(t0);
        assert!(first.is_empty());
        let (mut tx, mut to_rx) =
            Transfer::kermit_send(vec![file("A.BIN", 30_000), file("B.TXT", 5)], t0);
        assert_eq!(rx.progress_text(), "Kermit receive; waiting for the sender");
        assert_eq!(tx.progress_text(), "Kermit send; waiting for the receiver");
        let (mut got, mut seen) = (Vec::new(), Vec::new());
        while !(rx.is_finished() && tx.is_finished()) {
            let to_tx = rx.on_bytes(&to_rx, t0);
            to_rx = tx.on_bytes(&to_tx, t0);
            got.extend(rx.take_files());
            seen.extend([rx.progress_text(), tx.progress_text()]);
        }
        assert_eq!(tx.progress_text(), "Kermit sent 2 files, 30005 bytes");
        assert_eq!(rx.progress_text(), "Kermit received 2 files, 30005 bytes");
        assert_eq!((got[0].data.len(), got[1].name.as_str()), (30_000, "B.TXT"));
        for want in [
            "Kermit receiving A.BIN: 0 of 30000 bytes",
            "Kermit sending B.TXT (2 of 2): 5 bytes left",
        ] {
            assert!(seen.iter().any(|s| s == want), "{want}: {seen:?}");
        }
        // The board's own words when it stops.
        let (mut rx, _) = Transfer::kermit_receive(t0);
        rx.on_bytes(&Transfer::kermit_send(Vec::new(), t0).0.cancel(), t0);
        assert_eq!(rx.progress_text(), "Kermit stopped by endpoint: Cancelled");
    }

    #[test]
    fn cancel_reports_user() {
        let (mut rx, _) = Transfer::xmodem_receive(Instant::now());
        assert_eq!(rx.cancel(), [CAN, CAN]);
        assert!(rx.is_finished());
        assert_eq!(rx.progress_text(), "Xmodem cancelled by user");
        assert!(rx.into_received(true).is_none());
    }
}
