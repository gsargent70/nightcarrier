//! What goes to the board, and how much of it still waits (CONN-16). The
//! window hands bytes over and never waits for the line: a thread of the
//! connection writes them, however long the board takes.

use std::net::TcpStream;
use std::ops::Deref;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Bytes are handed over in pieces of this size, so the count of what's
/// waiting keeps moving on a slow line.
pub const PIECE: usize = 4096;

/// How many bytes wait, all pieces together.
#[derive(Clone, Debug, Default)]
pub struct Waiting(Arc<AtomicUsize>);

impl Waiting {
    pub fn bytes(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }

    /// `bytes` in pieces, each counted until it's dropped: when it has been
    /// written, or never will be.
    pub fn pieces<'a>(&'a self, bytes: &'a [u8]) -> impl Iterator<Item = Piece> + 'a {
        bytes.chunks(PIECE).map(|chunk| {
            self.0.fetch_add(chunk.len(), Ordering::SeqCst);
            Piece {
                bytes: chunk.to_vec(),
                counted: self.clone(),
            }
        })
    }
}

#[derive(Debug)]
pub struct Piece {
    bytes: Vec<u8>,
    counted: Waiting,
}

impl Deref for Piece {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}

impl Drop for Piece {
    fn drop(&mut self) {
        self.counted.0.fetch_sub(self.bytes.len(), Ordering::SeqCst);
    }
}

#[cfg(test)]
impl From<Vec<u8>> for Piece {
    fn from(bytes: Vec<u8>) -> Piece {
        let counted = Waiting::default();
        counted.0.fetch_add(bytes.len(), Ordering::SeqCst);
        Piece { bytes, counted }
    }
}

/// The call's socket, once there is one: hanging up shuts it when the
/// board has left the thread that would close it properly stuck.
#[derive(Clone, Debug, Default)]
pub struct Socket(Arc<Mutex<Option<TcpStream>>>);

impl Socket {
    /// Note `sock`. (Without a second handle to it there's nothing to shut:
    /// the call then ends when the board lets go.)
    pub fn set(&self, sock: &TcpStream) {
        if let Ok(mut s) = self.0.lock() {
            *s = sock.try_clone().ok();
        }
    }

    /// Shut it both ways. That frees a thread stuck writing, except on
    /// Windows, where a write under way goes on until the board reads or
    /// hangs up; the thread then ends by itself, and nothing waits for it.
    pub fn shut(&self) {
        if let Ok(Some(s)) = self.0.lock().map(|mut s| s.take()) {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
}
