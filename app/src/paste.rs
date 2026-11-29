//! Paced "Paste to BBS".
//!
//! Real BBSes (and the modem bridges in front of them) read input slowly,
//! so pasted text goes out a character at a time with a short pause, plus a
//! longer pause after each RETURN for line editors that redraw a prompt.

use std::time::{Duration, Instant};

/// RETURN in every profile so far (PETSCII, ASCII).
const CR: u8 = 0x0D;

/// How far behind schedule a paste may fall before pacing restarts.
const MAX_LAG: Duration = Duration::from_millis(50);

pub struct Paste {
    bytes: Vec<u8>,
    pos: usize,
    next: Instant,
    char_delay: Duration,
    line_delay: Duration,
    /// Characters left out because the machine has no equivalent.
    pub skipped: usize,
}

impl Paste {
    pub fn new(
        bytes: Vec<u8>,
        skipped: usize,
        char_delay: Duration,
        line_delay: Duration,
        now: Instant,
    ) -> Self {
        Paste {
            bytes,
            pos: 0,
            next: now,
            char_delay,
            line_delay,
            skipped,
        }
    }

    /// The bytes due at `now`. Bytes follow a schedule, so the rate holds
    /// even though frames are coarser than the delay; after a stall longer
    /// than [`MAX_LAG`] the schedule restarts instead of bursting.
    pub fn due(&mut self, now: Instant) -> &[u8] {
        let start = self.pos;
        while self.pos < self.bytes.len() && now >= self.next {
            let b = self.bytes[self.pos];
            self.pos += 1;
            let delay = self.char_delay
                + if b == CR {
                    self.line_delay
                } else {
                    Duration::ZERO
                };
            if !delay.is_zero() {
                self.next += delay;
                if now > self.next + MAX_LAG {
                    self.next = now + delay;
                }
            }
        }
        &self.bytes[start..self.pos]
    }

    /// When the next byte is due (for scheduling a repaint).
    pub fn next_at(&self) -> Instant {
        self.next
    }

    pub fn sent(&self) -> usize {
        self.pos
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_finished(&self) -> bool {
        self.pos >= self.bytes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn paces_characters_and_lines() {
        let t0 = Instant::now();
        let mut p = Paste::new(b"AB\rC".to_vec(), 0, 10 * MS, 100 * MS, t0);
        assert_eq!(p.due(t0), b"A");
        assert_eq!(p.due(t0 + 5 * MS), b"");
        assert_eq!(p.due(t0 + 10 * MS), b"B");
        assert_eq!(p.due(t0 + 20 * MS), b"\r");
        assert_eq!(p.due(t0 + 100 * MS), b"", "line pause not over yet");
        assert_eq!(p.due(t0 + 130 * MS), b"C");
        assert!(p.is_finished());
    }

    #[test]
    fn coarse_frames_keep_the_rate() {
        let t0 = Instant::now();
        let mut p = Paste::new(b"ABCDEF".to_vec(), 0, 10 * MS, Duration::ZERO, t0);
        assert_eq!(p.due(t0), b"A");
        assert_eq!(p.due(t0 + 17 * MS), b"B");
        assert_eq!(p.due(t0 + 34 * MS), b"CD");
        assert_eq!(p.due(t0 + 51 * MS), b"EF");
    }

    #[test]
    fn late_frames_do_not_burst() {
        let t0 = Instant::now();
        let mut p = Paste::new(b"ABCD".to_vec(), 0, 10 * MS, Duration::ZERO, t0);
        assert_eq!(p.due(t0 + 500 * MS), b"A");
        assert_eq!(p.due(t0 + 505 * MS), b"");
        assert_eq!(p.due(t0 + 510 * MS), b"B");
    }

    #[test]
    fn zero_delays_send_everything_at_once() {
        let t0 = Instant::now();
        let mut p = Paste::new(b"AB\rCD\r".to_vec(), 0, Duration::ZERO, Duration::ZERO, t0);
        assert_eq!(p.due(t0), b"AB\rCD\r");
        assert_eq!((p.sent(), p.len()), (6, 6));
    }

    #[test]
    fn line_delay_alone_sends_a_line_at_a_time() {
        let t0 = Instant::now();
        let mut p = Paste::new(b"AB\rCD".to_vec(), 0, Duration::ZERO, 50 * MS, t0);
        assert_eq!(p.due(t0), b"AB\r");
        assert_eq!(p.due(t0 + 49 * MS), b"");
        assert_eq!(p.due(t0 + 50 * MS), b"CD");
    }
}
