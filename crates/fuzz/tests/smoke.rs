//! A short, fixed fuzzing run of every target, as part of `cargo test`.

use nightcarrier_fuzz::{TARGETS, campaign};

#[test]
fn every_target_survives_fixed_inputs() {
    std::panic::set_hook(Box::new(|_| {}));
    let mut failures = Vec::new();
    for (i, target) in TARGETS.iter().enumerate() {
        if let Some(f) = campaign(target, 0x5EED + i as u64, 60) {
            failures.push(format!(
                "{target}: {} ({} bytes, seed {})",
                f.why,
                f.data.len(),
                f.seed
            ));
        }
    }
    let _ = std::panic::take_hook();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The transfer targets are seeded with complete, real conversations.
#[test]
fn transcripts_are_real_transfers() {
    for target in [
        "xmodem-rx",
        "xmodem-tx",
        "punter-rx",
        "punter-tx",
        "zmodem-rx",
        "zmodem-tx",
    ] {
        let t = nightcarrier_fuzz::transcripts(target);
        let longest = t.iter().map(Vec::len).max().unwrap_or(0);
        let need = if target.ends_with("-rx") { 5000 } else { 10 };
        assert!(
            longest >= need,
            "{target}: longest transcript {longest} bytes"
        );
    }
}
