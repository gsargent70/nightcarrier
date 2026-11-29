//! Long fuzzing runs: `cargo run --release -p nightcarrier-fuzz -- [TARGET|all] [SECONDS] [OUT_DIR]`.
//!
//! Each target gets fresh random seeds until the time is up. A failing
//! input is saved to OUT_DIR (default `fuzz-failures/`) as
//! `TARGET-SEED.bin`, and the run stops with exit code 1. Reproduce one with
//! `cargo run --release -p nightcarrier-fuzz -- replay TARGET FILE SEED`
//! (the SEED from the file name).

use std::time::{Duration, Instant};

use nightcarrier_fuzz::{TARGETS, campaign, run_one};

fn main() {
    std::panic::set_hook(Box::new(|_| {})); // panics are reported below
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("replay") {
        let [_, target, file, seed] = &args[..] else {
            return eprintln!("usage: replay TARGET FILE SEED");
        };
        let data = std::fs::read(file).expect("read the input");
        let seed: u64 = seed.parse().expect("a numeric seed");
        match run_one(target, &data, seed) {
            Ok(()) => println!("ok"),
            Err(why) => {
                println!("FAIL: {why}");
                std::process::exit(1);
            }
        }
        return;
    }
    let target = args.first().map_or("all", String::as_str);
    let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let out = args.get(2).map_or("fuzz-failures", String::as_str);
    let targets: Vec<&str> = if target == "all" {
        TARGETS.to_vec()
    } else {
        vec![target]
    };
    let per = Duration::from_secs(secs) / targets.len() as u32;
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    for t in targets {
        let end = Instant::now() + per;
        let mut runs = 0;
        while Instant::now() < end {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let started = Instant::now();
            if let Some(f) = campaign(t, seed, 50) {
                std::fs::create_dir_all(out).expect("create the output folder");
                let path = format!("{out}/{t}-{}.bin", f.seed);
                std::fs::write(&path, &f.data).expect("save the input");
                println!("FAIL {t}: {}\n  saved {path}", f.why);
                std::process::exit(1);
            }
            if started.elapsed() > Duration::from_secs(10) {
                println!(
                    "slow {t}: 50 inputs took {:?} (seed {seed})",
                    started.elapsed()
                );
            }
            runs += 50;
        }
        println!("ok   {t}: {runs} inputs");
    }
}
