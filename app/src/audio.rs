//! Playing sounds (TERM-28). Nothing is opened until the first sound, on a
//! thread of its own, and a computer without sound just stays quiet: the
//! reason shows in Settings.
//!
//! On Linux this talks to PipeWire or PulseAudio over its socket
//! (`audio/pulse.rs`), with no sound library to link, so the program
//! starts on systems that have none. Windows and macOS use their own sound
//! systems through cpal (`audio/device.rs`).
//!
//! Tests and test-control runs never make a sound: [`Audio`] then only
//! notes what it was asked to play.

use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use nightcarrier_sound::{CHANNELS, Channel, Mixer, Step, length};

#[cfg(any(windows, target_os = "macos"))]
mod device;
#[cfg(target_os = "linux")]
mod pulse;

/// What the app and the playing thread share.
#[derive(Default)]
struct Shared {
    mixer: Mutex<Mixer>,
    /// Why the last sound couldn't be played.
    problem: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sound device is kept this long after a sound, for the next.
const LINGER: f32 = 0.3;

pub struct Audio {
    shared: Arc<Shared>,
    /// Wakes the playing thread; `None` until the first sound.
    wake: Option<mpsc::Sender<()>>,
    /// When each channel's last sound ends.
    ends: [Option<Instant>; CHANNELS],
    /// No device: only note what would play.
    silent: bool,
    /// What was asked for, while `silent`.
    #[cfg(any(test, feature = "test-control"))]
    pub played: Vec<(Channel, Vec<Step>)>,
}

impl Audio {
    pub fn new(volume: u8) -> Audio {
        let audio = Audio {
            shared: Arc::default(),
            wake: None,
            ends: [None; CHANNELS],
            silent: cfg!(test) || std::env::var_os("NIGHTCARRIER_CONTROL").is_some(),
            #[cfg(any(test, feature = "test-control"))]
            played: Vec::new(),
        };
        audio.set_volume(volume);
        audio
    }

    pub fn set_volume(&self, volume: u8) {
        lock(&self.shared.mixer).set_volume(volume);
    }

    /// Play a sound after those waiting on its channel.
    pub fn play(&mut self, channel: Channel, steps: Vec<Step>) {
        // A failure stopped what was waiting, on every channel. Nothing is
        // wrong now until this one fails too.
        if lock(&self.shared.problem).take().is_some() {
            self.ends = [None; CHANNELS];
        }
        let now = Instant::now();
        let from = self.ends[channel as usize].map_or(now, |t| t.max(now));
        self.ends[channel as usize] =
            Some(from + Duration::from_secs_f32(length(&steps).clamp(0.0, 1e6)));
        if self.silent {
            #[cfg(any(test, feature = "test-control"))]
            self.played.push((channel, steps));
            return;
        }
        lock(&self.shared.mixer).play(channel, steps);
        let awake = self.wake.as_ref().is_some_and(|w| w.send(()).is_ok());
        if !awake {
            self.wake = start(self.shared.clone());
        }
    }

    /// Stop a channel at once, with what waits on it.
    pub fn stop(&mut self, channel: Channel) {
        self.ends[channel as usize] = None;
        lock(&self.shared.mixer).stop(channel);
    }

    /// How long the sounds on this channel still take, in seconds.
    pub fn left(&self, channel: Channel) -> f32 {
        if lock(&self.shared.problem).is_some() {
            return 0.0;
        }
        self.ends[channel as usize].map_or(0.0, |t| {
            t.saturating_duration_since(Instant::now()).as_secs_f32()
        })
    }

    /// Is a sound playing, or waiting to, on this channel?
    pub fn playing(&self, channel: Channel) -> bool {
        self.ends[channel as usize].is_some_and(|t| Instant::now() < t)
            && lock(&self.shared.problem).is_none()
    }

    /// As the playing thread does when the sound system fails.
    #[cfg(test)]
    pub fn fail(&self, why: &str) {
        lock(&self.shared.mixer).stop_all();
        *lock(&self.shared.problem) = Some(why.into());
    }

    /// Why there's no sound, if the last one couldn't be played.
    pub fn problem(&self) -> Option<String> {
        lock(&self.shared.problem).clone()
    }
}

/// Start the thread that plays what's in the mixer. It ends with the app.
fn start(shared: Arc<Shared>) -> Option<mpsc::Sender<()>> {
    let (wake, woken) = mpsc::channel();
    wake.send(()).ok()?;
    let spawned = std::thread::Builder::new()
        .name("sound".into())
        .spawn(move || {
            while woken.recv().is_ok() {
                if !lock(&shared.mixer).busy() {
                    continue;
                }
                let result = play_waiting(&shared);
                if result.is_err() {
                    lock(&shared.mixer).stop_all();
                }
                *lock(&shared.problem) = result.err();
            }
        });
    spawned.ok().map(|_| wake)
}

/// Open the sound device, play until the mixer has been empty for
/// [`LINGER`], and close it.
fn play_waiting(shared: &Arc<Shared>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    return pulse::play(shared);
    #[cfg(any(windows, target_os = "macos"))]
    return device::play(shared);
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = shared;
        Err("sound isn't supported on this system".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real sound device takes two sounds, one after the other
    /// (silently: the volume is 0), and is let go after each. On demand,
    /// as CI has none:
    /// `cargo test -p nightcarrier the_real_device -- --ignored`
    #[test]
    #[ignore = "needs a sound device"]
    fn the_real_device_plays() {
        let mut audio = Audio::new(0);
        audio.silent = false;
        for _ in 0..2 {
            let start = Instant::now();
            audio.play(Channel::Bell, nightcarrier_sound::bell());
            assert!(audio.playing(Channel::Bell));
            while lock(&audio.shared.mixer).busy() {
                assert!(start.elapsed() < Duration::from_secs(5), "never played");
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_secs(1));
            assert_eq!(audio.problem(), None);
            assert!(!audio.playing(Channel::Bell));
            let took = start.elapsed().as_secs_f32();
            assert!(took > 1.2, "gave up after {took} s");
        }
    }
}
