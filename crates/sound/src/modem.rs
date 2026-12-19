//! A modem placing a call (CONN-14): the American telephone network's
//! tones, and a made-up handshake in the manner of V.32.

use crate::{Step, Voice};

fn tones(of: &[(f32, f32)], hiss: f32, seconds: f32) -> Step {
    Step::new(
        Voice::Line {
            tones: of.to_vec(),
            hiss,
        },
        seconds,
    )
}

fn pause(seconds: f32) -> Step {
    Step::new(Voice::Silence, seconds)
}

/// The two tones of a telephone key.
fn key(digit: u8) -> [(f32, f32); 2] {
    const ROWS: [f32; 4] = [697.0, 770.0, 852.0, 941.0];
    const COLUMNS: [f32; 3] = [1209.0, 1336.0, 1477.0];
    let (row, column) = match digit % 10 {
        0 => (3, 1),
        d => (usize::from(d - 1) / 3, usize::from(d - 1) % 3),
    };
    [(ROWS[row], 0.45), (COLUMNS[column], 0.5)]
}

/// The telephone number a board is called on: always the same for the
/// same address, and never anyone's (555 is the films' exchange).
pub fn number(address: &str, port: u16) -> [u8; 7] {
    // FNV-1a.
    let hash = address
        .bytes()
        .map(|b| b.to_ascii_lowercase())
        .chain(port.to_le_bytes())
        .fold(0x811C_9DC5u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    let digit = |place: u32| (hash / 10u32.pow(place) % 10) as u8;
    [5, 5, 5, digit(3), digit(2), digit(1), digit(0)]
}

/// Picking up the line, the dial tone, and the number.
pub fn dial(number: &[u8]) -> Vec<Step> {
    let mut steps = vec![
        pause(0.1),
        tones(&[(350.0, 0.35), (440.0, 0.35)], 0.0, 0.7),
        pause(0.1),
    ];
    for &digit in number {
        steps.push(tones(&key(digit), 0.0, 0.08));
        steps.push(pause(0.06));
    }
    steps.push(pause(0.4));
    steps
}

/// The board's telephone ringing, once, with the wait for the next ring.
pub fn ring() -> Vec<Step> {
    vec![tones(&[(440.0, 0.3), (480.0, 0.3)], 0.0, 2.0), pause(4.0)]
}

/// Nobody there: the busy signal, three times.
pub fn busy() -> Vec<Step> {
    let once = vec![tones(&[(480.0, 0.35), (620.0, 0.35)], 0.0, 0.5), pause(0.5)];
    std::iter::repeat_n(once, 3).flatten().collect()
}

/// Two modems agreeing on how to talk.
pub fn handshake() -> Vec<Step> {
    let calling = (1800.0, 0.35);
    let mut steps = vec![
        // The answering modem's tone.
        tones(&[(2100.0, 0.5)], 0.0, 0.7),
        pause(0.08),
        // Each tries the line with its own tones.
        tones(&[(600.0, 0.35), (3000.0, 0.3)], 0.02, 0.3),
        tones(&[(600.0, 0.35), (3000.0, 0.3), calling], 0.02, 0.25),
        tones(&[(1200.0, 0.35), (2400.0, 0.35), calling], 0.02, 0.06),
        tones(&[(600.0, 0.35), (3000.0, 0.3)], 0.04, 0.12),
        pause(0.05),
    ];
    // Training, then data both ways: more and more like noise.
    steps.push(tones(&[(1200.0, 0.25), (2400.0, 0.25)], 0.2, 0.25));
    steps.push(tones(&[calling], 0.45, 0.5));
    steps.push(pause(0.04));
    steps.push(tones(&[], 0.6, 0.7));
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::length;
    use crate::tests::{render, strength};

    #[test]
    fn keys_have_the_telephones_tones() {
        for (digit, low, high) in [
            (1, 697.0, 1209.0),
            (3, 697.0, 1477.0),
            (5, 770.0, 1336.0),
            (9, 852.0, 1477.0),
            (0, 941.0, 1336.0),
        ] {
            let s = render(&[tones(&key(digit), 0.0, 0.5)], 48_000);
            for f in [697.0, 770.0, 852.0, 941.0, 1209.0, 1336.0, 1477.0] {
                let heard = strength(&s, f, 48_000) > 0.15;
                assert_eq!(heard, f == low || f == high, "{digit}: {f} Hz");
            }
        }
    }

    #[test]
    fn a_board_keeps_its_number() {
        let a = number("bbs.example.com", 23);
        assert_eq!(a, number("BBS.example.com", 23));
        assert_eq!(a[..3], [5, 5, 5]);
        assert!(a.iter().all(|d| *d < 10));
        assert_ne!(a, number("bbs.example.com", 6400));
        assert_ne!(a, number("other.example.com", 23));
    }

    #[test]
    fn calls_are_short_and_not_too_loud() {
        let n = number("bbs.example.com", 23);
        assert!((1.5..3.0).contains(&length(&dial(&n))));
        assert!((2.0..3.5).contains(&length(&handshake())));
        assert_eq!(length(&ring()), 6.0);
        for steps in [dial(&n), ring(), busy(), handshake()] {
            let peak = render(&steps, 44_100)
                .iter()
                .fold(0.0f32, |a, v| a.max(v.abs()));
            assert!((0.2..0.8).contains(&peak), "{peak}");
        }
    }
}
