//! A running transfer: wraps a protocol engine with its retry timer and
//! progress messages. Time is passed in, so this is
//! deterministic to test and independent of any UI or socket.

use std::time::{Duration, Instant};

use crate::{Status, TIMEOUT_MS, punter, xmodem, zmodem};

/// ZMODEM waits longer before re-asking: senders may pause between files.
const ZMODEM_TIMEOUT_MS: u64 = 5000;

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    XmodemReceive,
    XmodemSend,
    Xmodem1kSend,
    PunterReceive,
    PunterSend,
    ZmodemReceive,
    ZmodemSend,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::XmodemReceive => "Xmodem receive",
            Kind::XmodemSend => "Xmodem send",
            Kind::Xmodem1kSend => "Xmodem-1k send",
            Kind::PunterReceive => "Punter receive",
            Kind::PunterSend => "Punter send",
            Kind::ZmodemReceive => "Zmodem receive",
            Kind::ZmodemSend => "Zmodem send",
        }
    }

    /// Protocol name for status messages.
    pub fn protocol(self) -> &'static str {
        match self {
            Kind::PunterReceive | Kind::PunterSend => "Punter",
            Kind::ZmodemReceive | Kind::ZmodemSend => "Zmodem",
            _ => "Xmodem",
        }
    }

    pub fn is_receive(self) -> bool {
        matches!(
            self,
            Kind::XmodemReceive | Kind::PunterReceive | Kind::ZmodemReceive
        )
    }
}

#[derive(Debug)]
enum Engine {
    XmodemReceive(xmodem::Receiver),
    XmodemSend(xmodem::Sender),
    PunterReceive(punter::Receiver),
    PunterSend(punter::Sender),
    ZmodemReceive(zmodem::Receiver),
    ZmodemSend(zmodem::Sender),
}

/// Dispatch a method call to whichever engine is running.
macro_rules! each {
    ($engine:expr, $e:ident => $body:expr) => {
        match $engine {
            Engine::XmodemReceive($e) => $body,
            Engine::XmodemSend($e) => $body,
            Engine::PunterReceive($e) => $body,
            Engine::PunterSend($e) => $body,
            Engine::ZmodemReceive($e) => $body,
            Engine::ZmodemSend($e) => $body,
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

    fn new(kind: Kind, engine: Engine, now: Instant) -> Transfer {
        let ms = match kind {
            Kind::ZmodemReceive | Kind::ZmodemSend => ZMODEM_TIMEOUT_MS,
            _ => TIMEOUT_MS,
        };
        Transfer {
            kind,
            engine,
            last_activity: now,
            timeout: Duration::from_millis(ms),
        }
    }

    /// ZMODEM files finished since the last call (each has a safe name).
    pub fn take_files(&mut self) -> Vec<zmodem::ReceivedFile> {
        match &mut self.engine {
            Engine::ZmodemReceive(r) => r.take_completed(),
            _ => Vec::new(),
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn status(&self) -> &Status {
        each!(&self.engine, e => e.status())
    }

    pub fn is_finished(&self) -> bool {
        self.status().is_finished()
    }

    /// Feed received bytes; returns bytes to transmit.
    pub fn on_bytes(&mut self, input: &[u8], now: Instant) -> Vec<u8> {
        self.last_activity = now;
        each!(&mut self.engine, e => e.on_bytes(input))
    }

    /// Call regularly; fires the protocol timeout after [`TIMEOUT_MS`] of
    /// silence. Returns bytes to transmit.
    pub fn poll(&mut self, now: Instant) -> Vec<u8> {
        if self.is_finished() || now.duration_since(self.last_activity) < self.timeout {
            return Vec::new();
        }
        self.last_activity = now;
        each!(&mut self.engine, e => e.on_timeout())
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
            Engine::ZmodemSend(s) => (s.sent(), s.remaining()),
            _ => (0, 0),
        }
    }

    /// Status-bar text.
    pub fn progress_text(&self) -> String {
        if let Engine::ZmodemReceive(r) = &self.engine {
            return zmodem_receive_text(r);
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
    fn cancel_reports_user() {
        let (mut rx, _) = Transfer::xmodem_receive(Instant::now());
        assert_eq!(rx.cancel(), [CAN, CAN]);
        assert!(rx.is_finished());
        assert_eq!(rx.progress_text(), "Xmodem cancelled by user");
        assert!(rx.into_received(true).is_none());
    }
}
