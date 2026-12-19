use super::*;

const RATE: u32 = 48_000;

/// A sound's samples at full volume, to its end.
pub(crate) fn render(steps: &[Step], rate: u32) -> Vec<f32> {
    let mut m = Mixer::default();
    m.set_volume(100);
    m.play(Channel::Bell, steps.iter().cloned());
    let mut out = vec![0.0; (length(steps) * rate as f32).round() as usize];
    m.fill(&mut out, rate);
    out
}

/// How strongly `samples` hold a tone at `f` (Goertzel: 1 for a full-scale
/// sine).
pub(crate) fn strength(samples: &[f32], f: f32, rate: u32) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, s) in samples.iter().enumerate() {
        let a = std::f64::consts::TAU * f64::from(f) * i as f64 / f64::from(rate);
        re += f64::from(*s) * a.cos();
        im += f64::from(*s) * a.sin();
    }
    (2.0 * re.hypot(im) / samples.len() as f64) as f32
}

fn speaker(f: f32, seconds: f32) -> Step {
    Step::new(Voice::Speaker(f), seconds)
}

#[test]
fn a_note_sounds_at_its_pitch_at_any_rate() {
    for rate in [22_050, 44_100, 48_000, 96_000] {
        for f in [65.4, 440.0, 2093.0, 4186.0] {
            let s = render(&[speaker(f, 0.5)], rate);
            let at = strength(&s, f, rate);
            assert!(at > 0.35, "{f} Hz at {rate}: {at}");
            for wrong in [f * 1.06, f / 1.06] {
                let off = strength(&s, wrong, rate);
                assert!(off < at / 10.0, "{f} Hz at {rate}: {off} at {wrong}");
            }
        }
    }
}

/// A raw square wave at 4186 Hz folds strong false tones below its pitch;
/// the rounded one mustn't.
#[test]
fn high_notes_have_no_false_low_tones() {
    let f = 4186.0;
    let s = render(&[speaker(f, 0.5)], RATE);
    let at = strength(&s, f, RATE);
    // 11th harmonic, folded back at 24 kHz.
    let folded = 48_000.0 - 11.0 * f;
    assert!(folded > 0.0 && folded < f);
    assert!(strength(&s, folded, RATE) < at / 50.0);
}

#[test]
fn a_gate_leaves_silence_after_the_note() {
    let note = Step {
        gate: 0.75,
        ..speaker(440.0, 0.4)
    };
    let s = render(&[note], RATE);
    let end = (0.3 * RATE as f32) as usize;
    assert!(s[end / 2..end - 500].iter().any(|v| v.abs() > 0.2));
    assert!(s[end..].iter().all(|v| *v == 0.0));
}

/// Steps that aren't whole numbers of samples don't shift a long tune.
#[test]
fn a_long_tune_keeps_time() {
    let n = 5000;
    let mut steps = vec![Step::new(Voice::Silence, 0.010_01); n];
    steps.push(speaker(1000.0, 0.1));
    let rate = 44_100;
    let start = render(&steps, rate)
        .iter()
        .position(|v| *v != 0.0)
        .expect("the note") as f32
        / rate as f32;
    assert!((start - 50.05).abs() < 0.002, "{start}");
}

/// Nothing jumps: notes start and end softly, whatever comes next.
#[test]
fn edges_do_not_click() {
    let tone = Voice::Line {
        tones: vec![(300.0, 1.0)],
        hiss: 0.0,
    };
    let s = render(
        &[
            Step::new(tone.clone(), 0.0511),
            Step::new(Voice::Silence, 0.01),
            Step::new(tone, 0.0333),
        ],
        RATE,
    );
    let jump = std::iter::once(&0.0)
        .chain(&s)
        .zip(s.iter().chain(std::iter::once(&0.0)))
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(jump < 0.03, "{jump}");
}

#[test]
fn volume_goes_from_nothing_to_full() {
    let peak = |volume| {
        let mut m = Mixer::default();
        m.set_volume(volume);
        m.play(Channel::Bell, bell());
        let mut out = vec![0.0; 4800];
        m.fill(&mut out, RATE);
        out.iter().fold(0.0f32, |a, v| a.max(v.abs()))
    };
    assert_eq!(peak(0), 0.0);
    assert!(peak(50) > 0.05 && peak(50) < peak(100));
    assert!(peak(100) <= 1.0 && peak(255) == peak(100));
}

#[test]
fn stopping_is_at_once_and_quiet_is_counted() {
    let mut m = Mixer::default();
    m.play(Channel::Bell, vec![speaker(440.0, 10.0); 3]);
    let mut out = vec![0.0; 1000];
    m.fill(&mut out, RATE);
    assert!(m.busy() && !m.quiet_for(0.0, RATE));
    m.stop(Channel::Bell);
    m.fill(&mut out, RATE);
    assert!(out.iter().all(|v| *v == 0.0));
    assert!(!m.busy());
    assert!(!m.quiet_for(0.25, RATE));
    m.fill(&mut vec![0.0; 12_000], RATE);
    assert!(m.quiet_for(0.25, RATE));
    // A new sound starts the count again.
    m.play(Channel::Bell, bell());
    assert!(!m.quiet_for(0.25, RATE));
}

/// A bell sounds over a tune, and stopping the tune leaves it alone.
#[test]
fn channels_play_together() {
    let mut m = Mixer::default();
    m.set_volume(100);
    m.play(Channel::Music, [speaker(300.0, 1.0)]);
    m.play(Channel::Bell, [speaker(1000.0, 1.0)]);
    let mut out = vec![0.0; 12_000];
    m.fill(&mut out, RATE);
    assert!(strength(&out, 300.0, RATE) > 0.3 && strength(&out, 1000.0, RATE) > 0.3);
    m.stop(Channel::Music);
    m.fill(&mut out, RATE);
    assert!(strength(&out, 300.0, RATE) < 0.02 && strength(&out, 1000.0, RATE) > 0.3);
}

/// Odd numbers from a tune or a device never panic or leave -1 to 1.
#[test]
fn odd_numbers_are_harmless() {
    let mut steps = Vec::new();
    for f in [0.0, -5.0, f32::NAN, f32::INFINITY, 1e9, 23_999.0] {
        for seconds in [0.0, -1.0, 0.01] {
            for gate in [-1.0, 0.0, 2.0, f32::NAN] {
                steps.push(Step {
                    voice: Voice::Speaker(f),
                    seconds,
                    gate,
                });
            }
        }
    }
    for rate in [0, 1, 8000, 192_000] {
        let mut m = Mixer::default();
        m.play(Channel::Bell, steps.clone());
        let mut out = vec![9.0; 100_000];
        m.fill(&mut out, rate);
        assert!(out.iter().all(|v| (-1.0..=1.0).contains(v)), "{rate}");
    }
}
