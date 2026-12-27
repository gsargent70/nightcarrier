//! QWK offline mail (MAIL-01): a board packs your new messages into a
//! `.QWK` packet to download, you read and answer them off line, and the
//! answers go back in a `.REP` packet.
//!
//! [`Packet::read`] reads a packet (a ZIP file; `docs/qwk.md` has the
//! layout), [`rep`] writes the reply packet. Nothing here touches the
//! disk or the clock.

mod packet;
mod reply;
pub mod testing;
mod text;
pub mod zip;

pub use packet::{Bbs, Bulletin, Conference, Message, Packet};
pub use reply::{Reply, SHORT_FIELD, quote, rep, rep_messages, wrap};

/// One block of `MESSAGES.DAT`: headers are one block, bodies fill whole
/// ones.
pub const BLOCK: usize = 128;
/// The end of a line in a message body.
pub const NEWLINE: u8 = 0xE3;

/// A date and time, to stamp replies with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

/// A board's QWK id as packets and file names carry it: up to eight
/// letters and digits, in capitals. `None` if `text` isn't one.
pub fn board_id(text: &str) -> Option<String> {
    let id = text.trim().to_ascii_uppercase();
    let ok = (1..=8).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(id)
}
