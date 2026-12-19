//! ANSI music (MACH-21): the subset of IBM BASIC's `PLAY` strings that PC
//! boards send, as SyncTERM's published CTerm manual describes it.

use crate::{Step, Voice, length};

/// C in octave 0, in hertz.
const C0: f32 = 65.406;
/// The notes there are: seven octaves of twelve.
const NOTES: i32 = 7 * 12;

/// Where a tune stands between strings: boards often send one tune in
/// several, setting the tempo only in the first.
#[derive(Clone, Debug, PartialEq)]
pub struct Tune {
    octave: i32,
    /// Notes are 1/`length` of a whole note unless they say otherwise.
    length: f32,
    /// Quarter notes a minute.
    tempo: f32,
    /// The part of its time a note sounds for.
    gate: f32,
}

impl Default for Tune {
    fn default() -> Self {
        Tune {
            octave: 4,
            length: 4.0,
            tempo: 120.0,
            gate: NORMAL,
        }
    }
}

const NORMAL: f32 = 7.0 / 8.0;
const LEGATO: f32 = 1.0;
const STACCATO: f32 = 3.0 / 4.0;

/// The music string being read.
struct Text<'a>(&'a [u8]);

impl Text<'_> {
    /// The next character, if it's one of `any` (upper case).
    fn take(&mut self, any: &[u8]) -> Option<u8> {
        self.0 = self.0.trim_ascii_start();
        let (first, rest) = self.0.split_first()?;
        let c = first.to_ascii_uppercase();
        any.contains(&c).then(|| {
            self.0 = rest;
            c
        })
    }

    fn number(&mut self) -> Option<u32> {
        let mut n: Option<u32> = None;
        while let Some(d) = self.take(b"0123456789") {
            n = Some(
                n.unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(u32::from(d - b'0')),
            );
        }
        n
    }
}

/// A note length a tune may ask for.
fn legal(n: u32) -> Option<f32> {
    (1..=64).contains(&n).then_some(n as f32)
}

impl Tune {
    /// The sound of one music string, at most `limit` seconds of it.
    /// What isn't music is skipped.
    pub fn play(&mut self, string: &[u8], limit: f32) -> Vec<Step> {
        let mut text = Text(string);
        let mut steps = Vec::new();
        let mut seconds = 0.0;
        while let Some(c) = text.0.first().map(u8::to_ascii_uppercase) {
            text.0 = &text.0[1..];
            let step = match c {
                b'M' => {
                    // MF and MB (wait for the music, or don't) are the
                    // same here: the music never holds the board up.
                    match text.take(b"FBNLS") {
                        Some(b'N') => self.gate = NORMAL,
                        Some(b'L') => self.gate = LEGATO,
                        Some(b'S') => self.gate = STACCATO,
                        _ => {}
                    }
                    continue;
                }
                b'T' => {
                    if let Some(n) = text.number() {
                        self.tempo = n.clamp(32, 255) as f32;
                    }
                    continue;
                }
                b'O' => {
                    if let Some(n) = text.number() {
                        self.octave = n.min(6) as i32;
                    }
                    continue;
                }
                b'L' => {
                    if let Some(n) = text.number().and_then(legal) {
                        self.length = n;
                    }
                    continue;
                }
                b'<' => {
                    self.octave = (self.octave - 1).max(0);
                    continue;
                }
                b'>' => {
                    self.octave = (self.octave + 1).min(6);
                    continue;
                }
                b'N' => {
                    let n = text.number().filter(|n| *n <= 71);
                    self.note(n.map(|n| n as i32), &mut text)
                }
                b'A'..=b'G' => {
                    let semitone = [9, 11, 0, 2, 4, 5, 7][usize::from(c - b'A')];
                    self.note(Some(self.octave * 12 + semitone), &mut text)
                }
                b'P' => self.note(None, &mut text),
                _ => continue,
            };
            seconds += step.seconds;
            if seconds > limit {
                break;
            }
            steps.push(step);
        }
        debug_assert!(length(&steps) <= limit.max(0.0) * 1.001);
        steps
    }

    /// A note (or a pause, `None`) with what follows it: sharps, flats, a
    /// dot and its own length, in any order.
    fn note(&self, note: Option<i32>, text: &mut Text) -> Step {
        let mut note = note;
        let mut length = self.length;
        let mut dot = 1.0;
        loop {
            if let Some(c) = text.take(b"+#-.") {
                let by = match c {
                    b'.' => {
                        dot = 1.5;
                        0
                    }
                    b'-' => -1,
                    _ => 1,
                };
                note = note.map(|n| n.saturating_add(by));
            } else if let Some(n) = text.number() {
                length = legal(n).unwrap_or(self.length);
            } else {
                break;
            }
        }
        let voice = match note {
            Some(n) if (0..NOTES).contains(&n) => Voice::Speaker(C0 * 2f32.powf(n as f32 / 12.0)),
            _ => Voice::Silence,
        };
        Step {
            voice,
            seconds: 240.0 / self.tempo / length * dot,
            gate: self.gate,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(s: &str) -> Vec<Step> {
        Tune::default().play(s.as_bytes(), 1e6)
    }

    /// Each step as `(hertz, milliseconds)`, 0 Hz for silence.
    fn notes(s: &str) -> Vec<(i32, i32)> {
        play(s)
            .iter()
            .map(|s| {
                let f = match s.voice {
                    Voice::Speaker(f) => f,
                    _ => 0.0,
                };
                (f.round() as i32, (s.seconds * 1000.0).round() as i32)
            })
            .collect()
    }

    #[test]
    fn the_manuals_frequencies() {
        let c: Vec<f32> = (0..=6)
            .map(|o| match play(&format!("O{o}C"))[0].voice {
                Voice::Speaker(f) => f,
                _ => 0.0,
            })
            .collect();
        for (got, want) in c
            .iter()
            .zip([65.406, 130.81, 261.62, 523.25, 1046.5, 2093.0, 4186.0])
        {
            assert!((got - want).abs() < want * 2e-4, "{got} {want}");
        }
        // Equal temperament's A above middle C.
        assert_eq!(notes("O2A"), [(440, 500)]);
        assert_eq!(notes("O2CDEFGAB")[6].0, 494);
    }

    #[test]
    fn lengths_tempo_and_dots() {
        assert_eq!(notes("O2 A"), [(440, 500)]);
        assert_eq!(notes("O2A8"), [(440, 250)]);
        assert_eq!(notes("O2L8AA4A"), [(440, 250), (440, 500), (440, 250)]);
        // Dots don't add up.
        assert_eq!(notes("O2A.A..A8."), [(440, 750), (440, 750), (440, 375)]);
        assert_eq!(notes("T240O2A"), [(440, 250)]);
        // Out of range: the nearest tempo, and no such length.
        assert_eq!(notes("T9999O2A")[0].1, 235);
        assert_eq!(notes("T1O2A")[0].1, 1875);
        assert_eq!(notes("O2L0AL65A0A99"), [(440, 500); 3]);
        assert_eq!(notes("P2P"), [(0, 1000), (0, 500)]);
    }

    #[test]
    fn sharps_flats_octaves_and_numbers() {
        assert_eq!(notes("O2C++"), notes("O2D"));
        assert_eq!(notes("O2C##"), notes("O2D"));
        assert_eq!(notes("O2D--"), notes("O2C"));
        // Applied in order, whichever side of the length they are.
        assert_eq!(notes("O2C+8"), notes("O2C8+"));
        assert_eq!(notes("O2>C<C<C"), notes("O3CO2CO1C"));
        assert_eq!(notes("O9C>C"), notes("O6CC"));
        assert_eq!(notes("O0<C"), notes("O0C"));
        assert_eq!(notes("N0N33"), notes("O0CO2A"));
        assert_eq!(notes("N72")[0].0, 0);
        assert_eq!(notes("O0C-")[0].0, 0);
        // Lower case, and spaces anywhere.
        assert_eq!(notes("o2 l 1 6 a +"), notes("O2L16A+"));
    }

    #[test]
    fn how_notes_are_joined() {
        let gates: Vec<f32> = play("CMLCMSCMNCMBCMFC").iter().map(|s| s.gate).collect();
        assert_eq!(gates, [NORMAL, LEGATO, STACCATO, NORMAL, NORMAL, NORMAL]);
    }

    /// A tune in two strings carries on in the second.
    #[test]
    fn a_tune_carries_on_in_the_next_string() {
        let mut t = Tune::default();
        t.play(b"MLT240O2L8", 1e6);
        let second = t.play(b"A", 1e6);
        assert_eq!(second, play("MLT240O2L8A"));
    }

    #[test]
    fn no_longer_than_asked() {
        let long = "T32L1C".to_string() + &"C".repeat(5000);
        let mut t = Tune::default();
        let steps = t.play(long.as_bytes(), 300.0);
        assert_eq!(steps.len(), 40);
        assert!(t.play(b"C", 0.0).is_empty());
        assert!(t.play(b"C", -5.0).is_empty());
    }
}
