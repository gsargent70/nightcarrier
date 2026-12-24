#![forbid(unsafe_code)]
//! File-transfer protocols (XMODEM, YMODEM, Punter, Multi-Punter, ZMODEM, Kermit) as sans-IO
//! state machines.
//!
//! Each engine consumes received bytes (`on_bytes`) and timer ticks
//! (`on_timeout`) and returns the bytes to transmit. The caller owns the
//! socket and the timer (`TIMEOUT_MS`), so the engines are trivially testable
//! and usable from any event loop.

pub mod kermit;
pub mod multi;
pub mod punter;
pub mod session;
pub mod xmodem;
pub mod ymodem;
pub mod zmodem;

pub use session::{Kind, Transfer};

/// Retry/handshake timer period.
pub const TIMEOUT_MS: u64 = 2000;

/// The largest file a receiver keeps in memory; a longer one is refused and
/// the transfer cancelled, so a runaway or hostile sender can't exhaust
/// memory. 256 MiB is far beyond any file a BBS of these machines offers.
pub const MAX_FILE: usize = 256 * 1024 * 1024;

/// Why a transfer stopped at [`MAX_FILE`].
pub const TOO_LARGE: &str = "file larger than 256 MiB";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Handshaking,
    Transferring,
    Complete,
    CancelledByRemote,
    CancelledByUser,
    Failed(&'static str),
}

impl Status {
    pub fn is_finished(&self) -> bool {
        !matches!(self, Status::Handshaking | Status::Transferring)
    }
}
