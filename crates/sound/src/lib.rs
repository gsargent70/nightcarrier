#![forbid(unsafe_code)]
//! Sounds for NightCarrier, worked out from scratch (no recordings) and
//! without a sound device: a sound is a list of [`Step`]s, and a [`Mixer`]
//! turns the steps waiting on its [`Channel`]s into samples at whatever
//! rate the device wants. The app's `audio` module plays them.

pub mod modem;
pub mod music;

use std::collections::VecDeque;
use std::f32::consts::TAU;

/// One stretch of a sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub voice: Voice,
    /// How long until the next step starts.
    pub seconds: f32,
    /// The part of `seconds` the voice sounds for (a gap follows it).
    pub gate: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Voice {
    Silence,
    /// The PC speaker's square wave, at this frequency.
    Speaker(f32),
    /// Pure tones, each `(frequency, loudness 0–1)`, and hiss (0–1).
    Line {
        tones: Vec<(f32, f32)>,
        hiss: f32,
    },
}

impl Step {
    pub fn new(voice: Voice, seconds: f32) -> Step {
        Step {
            voice,
            seconds,
            gate: 1.0,
        }
    }
}

/// How long a sound lasts, in seconds.
pub fn length(steps: &[Step]) -> f32 {
    steps.iter().map(|s| s.seconds).sum()
}

/// The terminal bell: a short, soft beep (TERM-28). The silence after it
/// keeps a run of bells apart.
pub fn bell() -> Vec<Step> {
    vec![
        Step::new(
            Voice::Line {
                tones: vec![(880.0, 0.8), (1760.0, 0.2)],
                hiss: 0.0,
            },
            0.14,
        ),
        Step::new(Voice::Silence, 0.2),
    ]
}

/// What a sound is for. Sounds on one channel wait for each other; the
/// channels play together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Bell,
    Music,
    Modem,
}

/// How many [`Channel`]s there are.
pub const CHANNELS: usize = 3;

/// The steps of one channel being played.
#[derive(Debug)]
struct Synth {
    waiting: VecDeque<Step>,
    /// Samples into the first waiting step.
    at: u64,
    /// Seconds cut off step lengths so far by rounding to whole samples,
    /// made up in the next step, so a long tune keeps time.
    owed: f64,
    /// Where each tone is in its cycle (0–1).
    phases: Vec<f32>,
    noise: u32,
}

impl Default for Synth {
    fn default() -> Self {
        Synth {
            waiting: VecDeque::new(),
            at: 0,
            owed: 0.0,
            phases: Vec::new(),
            noise: 0x2545_F491,
        }
    }
}

/// Tones start and stop over this long, so they don't click.
const RAMP: f32 = 0.003;

impl Synth {
    fn clear(&mut self) {
        self.waiting.clear();
        self.at = 0;
        self.owed = 0.0;
    }

    fn next(&mut self, rate: f32) -> f32 {
        let sounding = loop {
            let Some(step) = self.waiting.front() else {
                return 0.0;
            };
            let exact = f64::from(step.seconds.max(0.0)) * f64::from(rate) + self.owed;
            let length = exact.round().max(0.0) as u64;
            if self.at < length {
                break (length as f32 * step.gate.clamp(0.0, 1.0)) as u64;
            }
            self.owed = exact - length as f64;
            self.at = 0;
            self.waiting.pop_front();
        };
        let at = self.at;
        self.at += 1;
        if at >= sounding {
            return 0.0;
        }
        let ramp = (RAMP * rate).max(1.0);
        let edge = ((at as f32 + 0.5) / ramp)
            .min((sounding - at) as f32 / ramp)
            .min(1.0);
        let voice = &self.waiting[0].voice;
        edge * match voice {
            Voice::Silence => 0.0,
            Voice::Speaker(f) => {
                self.phases.resize(1, 0.0);
                0.35 * square(&mut self.phases[0], f / rate)
            }
            Voice::Line { tones, hiss } => {
                self.phases.resize(tones.len(), 0.0);
                let mut v = 0.0;
                for (phase, (f, loud)) in self.phases.iter_mut().zip(tones) {
                    v += loud * (*phase * TAU).sin();
                    *phase = (*phase + f / rate).fract();
                }
                if *hiss > 0.0 {
                    // xorshift: the same hiss every time.
                    self.noise ^= self.noise << 13;
                    self.noise ^= self.noise >> 17;
                    self.noise ^= self.noise << 5;
                    v += hiss * (self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0);
                }
                0.5 * v
            }
        }
    }
}

/// A square wave with its corners rounded off (PolyBLEP), so high notes
/// don't whistle. `step` is the part of a cycle one sample takes.
fn square(phase: &mut f32, step: f32) -> f32 {
    // Too high for the device: nothing to hear.
    if !(0.0..0.5).contains(&step) || step == 0.0 {
        return 0.0;
    }
    let corner = |t: f32| {
        if t < step {
            let t = t / step;
            t + t - t * t - 1.0
        } else if t > 1.0 - step {
            let t = (t - 1.0) / step;
            t * t + t + t + 1.0
        } else {
            0.0
        }
    };
    let t = *phase;
    let v = if t < 0.5 { 1.0 } else { -1.0 };
    let v = v + corner(t) - corner((t + 0.5).fract());
    *phase = (t + step).fract();
    v
}

/// The sounds playing and waiting, mixed into samples.
#[derive(Debug)]
pub struct Mixer {
    channels: [Synth; CHANNELS],
    gain: f32,
    /// Samples since anything last played.
    quiet: u64,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer {
            channels: Default::default(),
            gain: gain(50),
            quiet: 0,
        }
    }
}

/// The loudness of a volume setting (0–100), by ear rather than by number.
fn gain(volume: u8) -> f32 {
    let v = f32::from(volume.min(100)) / 100.0;
    v * v
}

impl Mixer {
    pub fn set_volume(&mut self, volume: u8) {
        self.gain = gain(volume);
    }

    /// Add a sound after those waiting on its channel.
    pub fn play(&mut self, channel: Channel, steps: impl IntoIterator<Item = Step>) {
        self.channels[channel as usize].waiting.extend(steps);
        self.quiet = 0;
    }

    /// Stop a channel and forget what waits on it.
    pub fn stop(&mut self, channel: Channel) {
        self.channels[channel as usize].clear();
    }

    pub fn stop_all(&mut self) {
        self.channels.iter_mut().for_each(Synth::clear);
    }

    /// Is anything playing or waiting?
    pub fn busy(&self) -> bool {
        self.channels.iter().any(|c| !c.waiting.is_empty())
    }

    /// The next samples, one channel of sound, each from -1 to 1.
    pub fn fill(&mut self, out: &mut [f32], rate: u32) {
        let rate = rate.max(1) as f32;
        for sample in out {
            if self.busy() {
                self.quiet = 0;
            } else {
                self.quiet += 1;
            }
            let v: f32 = self.channels.iter_mut().map(|c| c.next(rate)).sum();
            *sample = (v * self.gain).clamp(-1.0, 1.0);
        }
    }

    /// Nothing has played for `seconds`: the device can be let go.
    pub fn quiet_for(&self, seconds: f32, rate: u32) -> bool {
        !self.busy() && self.quiet as f32 >= seconds * rate as f32
    }
}

#[cfg(test)]
mod tests;
