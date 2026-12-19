//! Sound on Windows and macOS, through cpal. The device stays open until
//! the mixer runs dry.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};

use super::{LINGER, Shared};

/// After the last sample is handed over, for the device to play it.
const TAIL: Duration = Duration::from_millis(200);
/// A device that asks for nothing this long isn't playing.
const PATIENCE: Duration = Duration::from_secs(5);

/// What the device's thread reports.
enum News {
    /// It took samples; `true` when the mixer has run dry.
    Took(bool),
    Failed(String),
}

pub fn play(shared: &Arc<Shared>) -> Result<(), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no sound device found")?;
    let config = device
        .default_output_config()
        .map_err(|e| format!("the sound device: {e}"))?;
    let format = config.sample_format();
    let config: StreamConfig = config.into();
    match format {
        SampleFormat::F32 => run::<f32>(&device, config, shared),
        SampleFormat::I16 => run::<i16>(&device, config, shared),
        SampleFormat::I32 => run::<i32>(&device, config, shared),
        SampleFormat::U16 => run::<u16>(&device, config, shared),
        SampleFormat::U8 => run::<u8>(&device, config, shared),
        SampleFormat::F64 => run::<f64>(&device, config, shared),
        other => Err(format!("the sound device wants {other} samples")),
    }
}

fn run<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    shared: &Arc<Shared>,
) -> Result<(), String> {
    let rate = config.sample_rate;
    let channels = usize::from(config.channels).max(1);
    let (tell, news) = channel();
    let errors = tell.clone();
    let mixed = shared.clone();
    let mut pcm = Vec::new();
    let stream = device
        .build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                fill(out, channels, rate, &mixed, &mut pcm, &tell);
            },
            move |e: cpal::Error| {
                // These play on.
                if !matches!(
                    e.kind(),
                    ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied
                ) {
                    let _ = errors.send(News::Failed(format!("the sound device: {e}")));
                }
            },
            None,
        )
        .map_err(|e| format!("the sound device: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("the sound device: {e}"))?;
    wait(&news, TAIL)
}

/// Wait until the mixer has been dry for `tail`. A sound that starts in
/// that time plays on: the device is still taking samples.
fn wait(news: &Receiver<News>, tail: Duration) -> Result<(), String> {
    let mut dry: Option<Instant> = None;
    loop {
        match news.recv_timeout(PATIENCE) {
            Ok(News::Took(false)) => dry = None,
            Ok(News::Took(true)) => {
                if dry.get_or_insert_with(Instant::now).elapsed() >= tail {
                    return Ok(());
                }
            }
            Ok(News::Failed(why)) => return Err(why),
            Err(_) => return Err("the sound device stopped asking for sound".into()),
        }
    }
}

/// One buffer for the device: the mixed sound on every speaker. The
/// device's thread never waits: if the app is adding a sound this very
/// moment, the buffer is silent.
fn fill<T: SizedSample + FromSample<f32>>(
    out: &mut [T],
    channels: usize,
    rate: u32,
    shared: &Shared,
    pcm: &mut Vec<f32>,
    tell: &Sender<News>,
) {
    pcm.clear();
    pcm.resize(out.len() / channels, 0.0);
    let mut dry = false;
    if let Ok(mut mixer) = shared.mixer.try_lock() {
        mixer.fill(pcm, rate);
        dry = mixer.quiet_for(LINGER, rate);
    }
    for (frame, v) in out.chunks_mut(channels).zip(pcm.iter().chain([&0.0])) {
        frame.fill(T::from_sample(*v));
    }
    let _ = tell.send(News::Took(dry));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sound that starts while the device is about to close keeps it
    /// open, so it isn't cut in two.
    #[test]
    fn a_late_sound_keeps_the_device_open() {
        let (tell, news) = channel();
        let tail = Duration::from_millis(50);
        let device = std::thread::spawn(move || {
            let mut sent = 0;
            let mut took = |dry| {
                std::thread::sleep(Duration::from_millis(20));
                sent += 1;
                tell.send(News::Took(dry)).is_ok().then_some(sent)
            };
            // Dry for a moment, a late sound, then dry for good.
            for dry in [false, true, true, false, false] {
                took(dry);
            }
            let mut last = 5;
            while let Some(n) = took(true) {
                last = n;
            }
            last
        });
        assert_eq!(wait(&news, tail), Ok(()));
        drop(news);
        assert!(device.join().unwrap() > 6, "closed before the sound ended");
    }
}
