//! Fuzzing for everything in NightCarrier that reads data it didn't make:
//! bytes from a BBS (each machine's interpreter, Telnet, the transfer
//! protocols) and files a user might be handed (fonts, ROMs, address-book
//! entries).
//!
//! It runs on stable Rust with no extra crates. Inputs are random bytes,
//! random sequences of each target's own tokens (escape codes, Telnet
//! commands, protocol packets), and mutations of real transcripts, such as
//! a complete ZMODEM transfer. Each input must not panic and must leave
//! the screen or transfer in a sane state ([`check`]).
//!
//! `cargo test -p nightcarrier-fuzz` runs a short, fixed set of inputs;
//! `cargo run --release -p nightcarrier-fuzz -- [TARGET] [SECONDS]` runs
//! for longer with fresh seeds (see `src/main.rs`).

use std::time::{Duration, Instant};

use nightcarrier_core::{Machine, Screen};
use nightcarrier_transfer::{MAX_FILE, Transfer};

/// A small, fast, seedable random number generator (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number below `n` (`n` > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    pub fn byte(&mut self) -> u8 {
        self.next_u64() as u8
    }

    pub fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
}

/// Everything that can be fuzzed, by name.
pub const TARGETS: &[&str] = &[
    "c64",
    "vic20",
    "plus4",
    "pet",
    "pet80",
    "c128",
    "atari",
    "apple2",
    "ansi",
    "vt52",
    "cpm",
    "atarist",
    "msx",
    "amiga",
    "amiga-pc",
    "viewdata",
    "minitel",
    "coco",
    "telnet",
    "xmodem-rx",
    "xmodem-tx",
    "punter-rx",
    "multi-rx",
    "multi-tx",
    "ymodem-rx",
    "ymodem-tx",
    "kermit-rx",
    "kermit-tx",
    "punter-tx",
    "zmodem-rx",
    "zmodem-tx",
    "fonts",
    "book",
    "qwk",
];

/// Tokens that mean something to each kind of input.
fn dictionary(target: &str) -> Vec<Vec<u8>> {
    let mut d: Vec<Vec<u8>> = Vec::new();
    let mut add = |items: &[&[u8]]| d.extend(items.iter().map(|t| t.to_vec()));
    match target {
        "c64" | "vic20" | "plus4" | "pet" | "pet80" | "c128" => {
            add(&[
                b"\x93", b"\x13", b"\x0d", b"\x8d", b"\x0e", b"\x8e", b"\x12", b"\x92", b"\x14",
                b"\x94", b"\x11", b"\x91", b"\x1d", b"\x9d", b"\x09", b"\x89", b"\x18", b"\x0a",
                b"\x02", b"\x82", b"\x0f", b"\x8f", b"\x84", b"\x15", b"\x16", b"\x19", b"\x95",
                b"\x96", b"\x99", b"\x05", b"\x1c", b"\x9f", b"\xa0", b"\xff", b"\x22",
            ]);
            for l in b'@'..=b'Z' {
                d.push(vec![0x1B, l]);
            }
        }
        "atari" => add(&[
            b"\x1b", b"\x1c", b"\x1d", b"\x1e", b"\x1f", b"\x7d", b"\x7e", b"\x7f", b"\x9b",
            b"\x9c", b"\x9d", b"\x9e", b"\x9f", b"\xfd", b"\xfe", b"\xff", b"\x8b", b"\x8c",
        ]),
        "apple2" => {
            add(&[
                b"\x0d", b"\x0a", b"\x08", b"\x0b", b"\x0c", b"\x0e", b"\x0f", b"\x16", b"\x17",
                b"\x18", b"\x1b", b"\x19", b"\x1a", b"\x1c", b"\x1d", b"\x1f", b"\x8d", b"\x7f",
            ]);
            for l in b'@'..=b'_' {
                d.push(vec![0x0F, 0x1B, l]);
            }
        }
        "vt52" | "cpm" | "atarist" | "msx" => {
            add(&[
                b"\x1bY", b"\x1b=", b"\x1bF", b"\x1bG", b"\x1bI", b"\x1bJ", b"\x1bK", b"\x1bZ",
                b"\x1bE", b"\x1bR", b"\x1bT", b"\x1bB0", b"\x1bC4", b"\x1bB6", b"\x1bB7", b"\x1b*",
                b"\x1bL", b"\x0b", b"\x0c", b"\x1a", b"\x1e", b"\x17", b"\x18", b"\x09", b"\x08",
                b"\x0d", b"\x0a", // Atari ST
                b"\x1bb", b"\x1bc", b"\x1bp", b"\x1bq", b"\x1bv", b"\x1bw", b"\x1bd", b"\x1be",
                b"\x1bf", b"\x1bj", b"\x1bk", b"\x1bl", b"\x1bo", b"\x1bM", b"\x1bH",
                // MSX
                b"\x01", b"\x1c", b"\x1d", b"\x1f", b"\x1bx5", b"\x1by5", b"\x1bj",
            ]);
        }
        "ansi" | "amiga" | "amiga-pc" => {
            add(&[
                b"\x1b[",
                b"\x9b",
                b"\x1b",
                b";",
                b"?",
                b"0",
                b"1",
                b"7",
                b"25",
                b"80",
                b"65535",
                b"99999999999",
                b"\x0c",
                b"\x08",
                b"\x0d",
                b"\x0a",
                b"\x09",
                b"\x07",
                b"\x1b[6n",
                b"\x1b[s",
                b"\x1b[u",
                b"\x1b[2J",
                b"\x1b[r",
                b"\x1b[5;20r",
                b"\x1b[?6h",
                b"\x1b[0c",
                b" p",
                b"\x0e",
                b"\x0f",
                b"\x1b7",
                b"\x1b8",
                b"\x1bD",
                b"\x1bM",
                b"\x1b[|",
                b"\x1b[N",
                b"\x1b[M",
            ]);
            for l in b'@'..=b'~' {
                d.push(vec![l]);
            }
        }
        "viewdata" => {
            add(&[
                b"\x08", b"\x09", b"\x0a", b"\x0b", b"\x0c", b"\x0d", b"\x11", b"\x14", b"\x1e",
                b"\x1b", b"\x7f",
            ]);
            for a in 0x40..=0x5Fu8 {
                d.push(vec![0x1B, a]);
                d.push(vec![a + 0x40]);
            }
        }
        "coco" => add(&[
            b"\x0d\x0a",
            b"\x08",
            b"\x09",
            b"\x0c",
            b"\x1b",
            b"\x1b[",
            b"\x1b[6n",
            b"\x1b[!_",
            b"\x80",
            b"\x8f",
            b"\xff",
            b"\x7f",
        ]),
        "minitel" => {
            for c in 0..0x20u8 {
                d.push(vec![c]);
            }
            for a in 0x40..=0x5Fu8 {
                d.push(vec![0x1B, a]);
                d.push(vec![0x1F, a, 0x40 + (a & 0x1F) * 2]);
                d.push(vec![0x12, a]);
                d.push(vec![0x19, a, b'e']);
            }
            for l in b'@'..=b'P' {
                d.push(vec![0x1B, b'[', b'3', l]);
            }
            let more: &[&[u8]] = &[
                b"\x1f\x57\x67",
                b"\x1f\x58\x68",
                b"\x1b[4h",
                b"\x1b[24;40H",
                b"\x1b[99999999999P",
                b"\x1b:iC",
                b"\x1b:iE",
                b"\x1b;aXQ",
                b"\x1b;iYA",
                b"\x1b9{",
                b"\x1b9\x7f",
                b"\x1b:f\x05",
                b"\x1b%",
                b"\x1b%@",
                b"\x1b# _",
                b"\x1ba",
            ];
            d.extend(more.iter().map(|t| t.to_vec()));
        }
        "telnet" => add(&[
            b"\xff",
            b"\xff\xff",
            b"\xff\xfa",
            b"\xff\xf0",
            b"\xff\xfb\x00",
            b"\xff\xfd\x00",
            b"\xff\xfb\x01",
            b"\xff\xfd\x03",
            b"\xff\xfd\x18",
            b"\xff\xfd\x1f",
            b"\xff\xfe\x01",
            b"\xff\xfc\x03",
            b"\xff\xfa\x18\x01\xff\xf0",
            b"\xff\xf1",
            b"\xff\xf4",
            b"\r\0",
        ]),
        _ => {}
    }
    d
}

/// A random input for `target`, built from `seeds` (real transcripts) and
/// the target's dictionary.
pub fn input(rng: &mut Rng, target: &str, seeds: &[Vec<u8>]) -> Vec<u8> {
    let dict = dictionary(target);
    let mut out = match rng.below(4) {
        // Plain random bytes.
        0 => (0..rng.below(4096)).map(|_| rng.byte()).collect(),
        // Tokens, with some random bytes between.
        1 if !dict.is_empty() => {
            let mut v = Vec::new();
            for _ in 0..rng.below(2000) {
                if rng.chance(4) {
                    v.push(rng.byte());
                } else {
                    v.extend_from_slice(&dict[rng.below(dict.len())]);
                }
            }
            v
        }
        // A real transcript (or nothing), mutated.
        _ => seeds
            .get(rng.below(seeds.len().max(1)))
            .cloned()
            .unwrap_or_default(),
    };
    for _ in 0..rng.below(16) {
        mutate(rng, &mut out, &dict, seeds);
    }
    out
}

fn mutate(rng: &mut Rng, v: &mut Vec<u8>, dict: &[Vec<u8>], seeds: &[Vec<u8>]) {
    let at = |rng: &mut Rng, v: &Vec<u8>| rng.below(v.len() + 1);
    match rng.below(8) {
        0 if !v.is_empty() => {
            let i = rng.below(v.len());
            v[i] ^= 1 << rng.below(8);
        }
        1 if !v.is_empty() => {
            let i = rng.below(v.len());
            v[i] = rng.byte();
        }
        2 if !dict.is_empty() => {
            let i = at(rng, v);
            let t = dict[rng.below(dict.len())].clone();
            v.splice(i..i, t);
        }
        3 if !v.is_empty() => {
            let i = rng.below(v.len());
            let n = rng.below(v.len() - i + 1);
            v.drain(i..i + n);
        }
        4 if !v.is_empty() => {
            // Repeat a slice, sometimes many times (floods, long params).
            let i = rng.below(v.len());
            let n = 1 + rng.below((v.len() - i).min(64));
            let times = if rng.chance(8) {
                2000
            } else {
                1 + rng.below(8)
            };
            let piece: Vec<u8> = v[i..i + n].to_vec();
            let j = at(rng, v);
            v.splice(j..j, piece.iter().copied().cycle().take(n * times));
        }
        5 if !seeds.is_empty() => {
            let s = &seeds[rng.below(seeds.len())];
            if !s.is_empty() {
                let i = rng.below(s.len());
                let n = rng.below(s.len() - i + 1);
                let j = at(rng, v);
                v.splice(j..j, s[i..i + n].iter().copied());
            }
        }
        6 => v.truncate(rng.below(v.len() + 1)),
        _ => {
            let i = at(rng, v);
            v.insert(i, rng.byte());
        }
    }
}

/// What a run found wrong, other than a panic.
pub type Problem = String;

/// Run `data` through `target`. Panics propagate to the caller.
pub fn run(target: &str, data: &[u8], rng: &mut Rng) -> Result<(), Problem> {
    match target {
        "telnet" => telnet(data, rng),
        "xmodem-rx" | "xmodem-tx" | "punter-rx" | "punter-tx" | "multi-rx" | "multi-tx"
        | "kermit-rx" | "kermit-tx" | "ymodem-rx" | "ymodem-tx" | "zmodem-rx" | "zmodem-tx" => {
            transfer(target, data, rng)
        }
        "fonts" => {
            fonts(data);
            Ok(())
        }
        "book" => {
            book(data);
            Ok(())
        }
        "qwk" => qwk(data),
        _ => machine(target, data, rng),
    }
}

fn new_machine(target: &str) -> Box<dyn Machine> {
    use nightcarrier_c64::C64;
    match target {
        "c64" => Box::new(C64::new()),
        "vic20" => Box::new(C64::vic20()),
        "plus4" => Box::new(C64::plus4()),
        "pet" => Box::new(C64::pet()),
        "pet80" => Box::new(C64::pet80()),
        "c128" => Box::new(C64::c128()),
        "atari" => Box::new(nightcarrier_atari::Atari::new()),
        "apple2" => Box::new(nightcarrier_apple2::Apple2::new()),
        "ansi" => {
            // With a font, and CTerm fonts to switch to (TERM-23).
            let mut m = nightcarrier_ansi::Ansi::new();
            m.set_font(Some(nightcarrier_ansi::font::builtin()));
            m.set_font_source(std::sync::Arc::new(|n| {
                (n % 3 == 0)
                    .then(|| nightcarrier_core::BitmapFont::new(12, 20, vec![0x5A; 256 * 40]))
            }));
            Box::new(m)
        }
        "amiga" | "amiga-pc" => {
            let mut m = nightcarrier_ansi::Ansi::amiga();
            if target == "amiga-pc" {
                m.set_charset("pc", None);
            }
            Box::new(m)
        }
        "viewdata" => Box::new(nightcarrier_viewdata::Viewdata::new()),
        "minitel" => Box::new(nightcarrier_minitel::Minitel::new()),
        "coco" => {
            let mut m = nightcarrier_coco::Coco::new();
            m.set_font(Some(nightcarrier_coco::font::build()));
            Box::new(m)
        }
        "vt52" => Box::new(nightcarrier_vt52::Vt52::new()),
        "cpm" => Box::new(nightcarrier_vt52::Vt52::cpm()),
        "atarist" => Box::new(nightcarrier_vt52::Vt52::atari_st()),
        "msx" => Box::new(nightcarrier_vt52::Vt52::msx80()),
        other => panic!("unknown target {other}"),
    }
}

/// Feed the input in random pieces to a fresh machine, on a fixed and a
/// scrollback screen, then export what's on screen and feed that back.
fn machine(target: &str, data: &[u8], rng: &mut Rng) -> Result<(), Problem> {
    for fixed in [false, true] {
        let mut m = new_machine(target);
        let mut s = m.new_screen(fixed);
        let mut tune = nightcarrier_sound::music::Tune::default();
        let mut mixer = nightcarrier_sound::Mixer::default();
        let mut rest = data;
        while !rest.is_empty() {
            let n = 1 + rng.below(rest.len().min(512));
            m.feed(&rest[..n], &mut s);
            rest = &rest[n..];
            if m.take_reply().len() > 4096 {
                return Err("reply larger than 4 KiB for one batch".into());
            }
            check(&s)?;
            // Tunes (MACH-21) play to their end, and nothing is held long.
            for string in m.take_music() {
                let steps = tune.play(&string, 60.0);
                let seconds = nightcarrier_sound::length(&steps);
                if !(0.0..=60.1).contains(&seconds) {
                    return Err(format!("a tune of {seconds} s"));
                }
                mixer.play(nightcarrier_sound::Channel::Music, steps);
                mixer.fill(&mut [0.0; 256], 8000);
            }
            if let Some((_, held)) = m.held()
                && held > 5000
            {
                return Err(format!("{held} bytes held"));
            }
        }
        m.show_held(&mut s);
        check(&s)?;
        // Every glyph is in the font drawn with (before the export below
        // resets the machine and its CTerm fonts).
        let count = m.font().map(|f| f.glyph_count());
        for row in s.rows() {
            for cell in &row.cells {
                if let (Some(g), Some(n)) = (m.glyph(cell), count)
                    && usize::from(g) >= n
                {
                    return Err(format!("glyph {g} past the font's {n}"));
                }
                m.fallback_char(cell);
            }
        }
        for format in [
            nightcarrier_core::ExportFormat::Native,
            nightcarrier_core::ExportFormat::Text,
        ] {
            let bytes = m.export(&s.viewport_rows(), format);
            let mut again = m.new_screen(fixed);
            m.reset();
            m.feed(&bytes, &mut again);
            check(&again)?;
        }
    }
    Ok(())
}

/// The screen's invariants: the cursor is in the viewport, no row is wider
/// than the screen, and the history is within its limit.
pub fn check(s: &Screen) -> Result<(), Problem> {
    let (row, col) = s.cursor();
    if row < s.top() || row >= s.top() + s.height() || col >= s.cols() {
        return Err(format!(
            "cursor ({row}, {col}) outside the viewport (top {}, {}×{})",
            s.top(),
            s.cols(),
            s.height()
        ));
    }
    if let Some(r) = s.rows().iter().position(|r| r.cells.len() > s.cols()) {
        return Err(format!(
            "row {r} has {} cells on a {}-column screen",
            s.rows()[r].cells.len(),
            s.cols()
        ));
    }
    let limit = Screen::MAX_HISTORY + Screen::DROP_STEP + s.height();
    if s.rows().len() > limit {
        return Err(format!("{} rows kept (limit {limit})", s.rows().len()));
    }
    Ok(())
}

fn telnet(data: &[u8], rng: &mut Rng) -> Result<(), Problem> {
    let mut t = nightcarrier_telnet::Telnet::new("PETSCII", 40, 25);
    t.start();
    let mut rest = data;
    let mut total_data = 0;
    while !rest.is_empty() {
        let n = 1 + rng.below(rest.len().min(512));
        let d = t.decode(&rest[..n]);
        total_data += d.data.len();
        if d.reply.len() > 64 * n + 64 {
            return Err(format!("{} reply bytes for {n} input bytes", d.reply.len()));
        }
        rest = &rest[n..];
    }
    if total_data > data.len() {
        return Err("more data out than in".into());
    }
    let encoded = t.encode(data);
    if encoded.len() > data.len() * 2 + 8 {
        return Err("encoding more than doubled the data".into());
    }
    Ok(())
}

/// A transfer in progress against `data` as everything the other end
/// sends, delivered in random pieces with time passing.
fn transfer(target: &str, data: &[u8], rng: &mut Rng) -> Result<(), Problem> {
    let mut now = Instant::now();
    let file: Vec<u8> = (0..rng.below(3000)).map(|_| rng.byte()).collect();
    let (mut t, _) = start_transfer(target, file, now);
    let mut rest = data;
    while !rest.is_empty() {
        let n = 1 + rng.below(rest.len().min(1500));
        t.on_bytes(&rest[..n], now);
        rest = &rest[n..];
        if rng.chance(8) {
            now += Duration::from_millis(rng.below(5000) as u64);
            t.poll(now);
        }
        t.progress_text();
    }
    for _ in 0..rng.below(4) {
        now += Duration::from_secs(3);
        t.poll(now);
    }
    if let Some(r) = t.received()
        && r.len() > MAX_FILE
    {
        return Err("received more than MAX_FILE".into());
    }
    let files = t.take_files();
    if files
        .iter()
        .any(|f| f.data.len() > MAX_FILE || f.name.contains('/'))
    {
        return Err("a ZMODEM file is too large or its name has a '/'".into());
    }
    if t.take_punter_files()
        .iter()
        .any(|f| f.data.len() > MAX_FILE || f.name.len() > 18 || f.name.is_empty())
    {
        return Err("a Multi-Punter file is too large or its name is empty or too long".into());
    }
    if rng.chance(2) {
        t.cancel();
    }
    let _ = t.into_received(true);
    Ok(())
}

fn start_transfer(target: &str, file: Vec<u8>, now: Instant) -> (Transfer, Vec<u8>) {
    match target {
        "xmodem-rx" => Transfer::xmodem_receive(now),
        "xmodem-tx" => (Transfer::xmodem_send(file, false, now), Vec::new()),
        "punter-rx" => Transfer::punter_receive(now),
        "punter-tx" => (Transfer::punter_send(&file, 1, now), Vec::new()),
        "multi-rx" => (Transfer::multi_punter_receive(now), Vec::new()),
        "ymodem-rx" => Transfer::ymodem_receive(file.len() % 2 == 1, now),
        "ymodem-tx" => {
            let half = file.len() / 2;
            let files = vec![
                nightcarrier_transfer::ymodem::OutgoingFile {
                    name: "first.bin".into(),
                    data: file[..half].to_vec(),
                },
                nightcarrier_transfer::ymodem::OutgoingFile {
                    name: "second.txt".into(),
                    data: file[half..].to_vec(),
                },
            ];
            (Transfer::ymodem_send(files, now), Vec::new())
        }
        "kermit-rx" => Transfer::kermit_receive(now),
        "kermit-tx" => {
            let half = file.len() / 2;
            let outgoing = |name: &str, data: &[u8]| nightcarrier_transfer::kermit::OutgoingFile {
                name: name.into(),
                data: data.to_vec(),
            };
            let files = vec![
                outgoing("first.bin", &file[..half]),
                outgoing("second.txt", &file[half..]),
            ];
            Transfer::kermit_send(files, now)
        }
        "multi-tx" => {
            let half = file.len() / 2;
            let files = vec![
                nightcarrier_transfer::multi::OutgoingFile {
                    name: b"FIRST".to_vec(),
                    kind: b'P',
                    data: file[..half].to_vec(),
                },
                nightcarrier_transfer::multi::OutgoingFile {
                    name: b"SECOND".to_vec(),
                    kind: b'S',
                    data: file[half..].to_vec(),
                },
            ];
            Transfer::multi_punter_send(files, now)
        }
        "zmodem-rx" => Transfer::zmodem_receive(now),
        _ => Transfer::zmodem_send("FILE.ZIP", file, now),
    }
}

/// Real conversations between NightCarrier's own senders and receivers, for
/// each protocol: what each side sent, to seed the transfer targets.
pub fn transcripts(target: &str) -> Vec<Vec<u8>> {
    let protocol = target.split('-').next().unwrap_or(target);
    let rx_side = target.ends_with("-rx");
    let mut out = Vec::new();
    for size in [0usize, 1, 127, 1000, 5000] {
        let file: Vec<u8> = (0..size).map(|i| (i * 7 + i / 13) as u8).collect();
        let now = Instant::now();
        let (mut tx, mut to_rx) = start_transfer(&format!("{protocol}-tx"), file, now);
        let (mut rx, mut to_tx) = start_transfer(&format!("{protocol}-rx"), Vec::new(), now);
        let (mut sent_by_tx, mut sent_by_rx) = (to_rx.clone(), to_tx.clone());
        let mut clock = now;
        for _ in 0..3000 {
            let a = tx.on_bytes(&to_tx, clock);
            let b = rx.on_bytes(&to_rx, clock);
            sent_by_tx.extend_from_slice(&a);
            sent_by_rx.extend_from_slice(&b);
            (to_rx, to_tx) = (a, b);
            if to_rx.is_empty() && to_tx.is_empty() {
                clock += Duration::from_secs(3);
                to_rx = tx.poll(clock);
                to_tx = rx.poll(clock);
                sent_by_tx.extend_from_slice(&to_rx);
                sent_by_rx.extend_from_slice(&to_tx);
            }
            if tx.is_finished() && rx.is_finished() {
                break;
            }
        }
        out.push(if rx_side { sent_by_tx } else { sent_by_rx });
    }
    out
}

/// Seeds for each target.
pub fn seeds(target: &str) -> Vec<Vec<u8>> {
    match target {
        t if t.contains("modem") || t.starts_with("kermit") || t.starts_with("punter") || t.starts_with("multi") => {
            transcripts(t)
        }
        "fonts" => font_seeds(),
        "ansi" => vec![
            b"\x1b[c\x1b[<c\x1b[0;36 DA\x1b[1;33 D\x1b[?31h\x1b[1mB\x1b[=1n\x1b[=2n\x1b[=3n\x1b[1;255;0;0tC".to_vec(),
            b"\x1b[|MFT180O3L8CDE#F-G.4\x0e\x0f\x1b[MBN33P2<A>\x0e\x1b[MFED\x1b[=0M\x1b[NC\x0e".to_vec(),
            b"\x1bPCTerm:Font:46:AAAA\x1b\\\x1b[0;46 Dx\x1b]0;t\x07\x1b_SyncTERM:Q\x1b\\".to_vec(),
        ],
        "book" => vec![
            br#"{"addressBookEntry":"1","name":"X","description":"","address":"h","port":23,"background":0,"foreground":15,"echo":false,"columns":40,"screenshot":"AAEC"}"#.to_vec(),
            br#"{"addressBook":[{"name":"A","address":"b","port":6400}]}"#.to_vec(),
            br#"{"scale":999,"macros":["a",1],"scales":{"c64":3,"x":-1},"windowSize":[1,null],"addressBook":[{"name":"A","address":"b","port":1,"tls":"on"},{"name":"B","address":"b","port":2,"echo":7,"loginSteps":[{"wait":1,"send":"p"}]}]}"#.to_vec(),
            br#"{"addressBookEntry":"1","name":"W","address":"wss://[::1]:11235/t","port":443,"telnet":true,"tls":true}"#.to_vec(),
            br#"{"nightcarrierAddressBook":1,"entries":[{"name":"A","address":"b","port":23,"machine":"apple2","ssh":true},{"name":"B","address":"B ","port":23}]}"#.to_vec(),
            b"\tPort =23\r\n\tConnectionType =Telnet\r\n[Board]\r\n\tAddress =h\r\n\tScreenMode =C64\r\n[B2]\nAddress=x\nPort=99999\nConnectionType=SSH\n".to_vec(),
            b"----------------------------------------\n   B2 &amp; C\n   Telnet: x:6400\n      SSH: x\n Software: C-Net, Custom   Total Nodes: 1\n\nA C64 &amp; PETSCII board.\n----------------------------------------\n".to_vec(),
        ],
        "qwk" => {
            use nightcarrier_qwk::testing::{Extras, control_dat, messages_dat, qwk, sample};
            let (bbs, conferences, messages) = sample();
            let mut seeds = vec![control_dat(&bbs, &conferences)];
            for extras in [Extras::None, Extras::Kludges, Extras::HeadersDat] {
                let (dat, headers) = messages_dat(&messages, extras);
                seeds.push(dat);
                seeds.push(headers.into_bytes());
                seeds.push(qwk(&bbs, &conferences, &messages, extras));
            }
            seeds
        }
        _ => Vec::new(),
    }
}

fn font_seeds() -> Vec<Vec<u8>> {
    let mut psf1 = vec![0x36, 0x04, 0x02, 8];
    psf1.extend(std::iter::repeat_n(0x3C, 512 * 8));
    psf1.extend_from_slice(&[0x41, 0x00, 0xFF, 0xFF]);
    let mut psf2 = vec![0x72, 0xB5, 0x4A, 0x86, 0, 0, 0, 0, 32, 0, 0, 0, 1, 0, 0, 0];
    psf2.extend_from_slice(&[2, 0, 0, 0, 16, 0, 0, 0, 16, 0, 0, 0, 8, 0, 0, 0]);
    psf2.extend(std::iter::repeat_n(0x18, 32));
    psf2.extend_from_slice(b"A\xff\xff");
    let mut hunk = vec![
        0, 0, 0x03, 0xF3, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    hunk.extend_from_slice(&[
        0, 0, 0, 0x40, 0, 0, 0x03, 0xE9, 0, 0, 0, 0x40, 0x70, 0xFF, 0x4E, 0x75,
    ]);
    hunk.extend(std::iter::repeat_n(0, 240));
    let mut rom = vec![0x11, 0x14];
    rom.extend_from_slice(b"\0\0topaz.font\0");
    rom.extend(std::iter::repeat_n(0, 1000));
    // An Apple II video ROM's shape: a blank space and an `L`.
    let mut apple = vec![0; 2048];
    apple[0xCC * 8..0xCC * 8 + 7].copy_from_slice(&[1, 1, 1, 1, 1, 1, 0x7F]);
    vec![
        psf1,
        psf2,
        hunk,
        rom,
        apple,
        vec![0; 1024],
        vec![0; 2048],
        vec![0; 4096],
    ]
}

/// Font and ROM parsers, as used for files chosen in Settings.
fn fonts(data: &[u8]) {
    let _ = nightcarrier_ansi::font::from_bytes(data);
    let _ = nightcarrier_ansi::font::from_bytes_in(data, &nightcarrier_ansi::amiga::latin1_table());
    let _ = nightcarrier_ansi::amiga::diskfont(data);
    let _ = nightcarrier_ansi::amiga::topaz_from_rom(data);
    let _ = nightcarrier_atari::font::from_bytes(data);
    let _ = nightcarrier_apple2::font::from_bytes(data);
    let _ = nightcarrier_vt52::st::from_rom(data);
    let _ = nightcarrier_vt52::msx::from_bytes(data);
    let _ = nightcarrier_c64::chargen::from_bytes(data);
    let _ = nightcarrier_c64::chargen::plus4_from_bytes(data);
    let _ = nightcarrier_c64::chargen::c128_from_bytes(data);
}

/// A QWK mail packet (MAIL-01): the input as the packet itself, and as
/// each of the files inside a well-formed one. Whatever reads can be
/// quoted and answered, and the answers read back as that many messages.
fn qwk(data: &[u8]) -> Result<(), Problem> {
    use nightcarrier_qwk::testing::{Extras, control_dat, messages_dat, sample};
    use nightcarrier_qwk::{Packet, Reply, Stamp, quote, rep_messages, wrap, zip};
    let when = Stamp {
        year: 2026,
        month: 12,
        day: 26,
        hour: 21,
        minute: 5,
    };
    let (bbs, conferences, messages) = sample();
    let control = control_dat(&bbs, &conferences);
    let (dat, headers) = messages_dat(&messages, Extras::HeadersDat);
    let mut packets = vec![data.to_vec()];
    for members in [
        [
            ("CONTROL.DAT", data),
            ("MESSAGES.DAT", &dat[..]),
            ("HEADERS.DAT", headers.as_bytes()),
        ],
        [
            ("CONTROL.DAT", &control[..]),
            ("MESSAGES.DAT", data),
            ("HEADERS.DAT", headers.as_bytes()),
        ],
        [
            ("CONTROL.DAT", &control[..]),
            ("MESSAGES.DAT", &dat[..]),
            ("HEADERS.DAT", data),
        ],
    ] {
        packets.push(zip::write(&members, when));
    }
    for (i, packet) in packets.iter().enumerate() {
        let name = String::from_utf8_lossy(&data[..data.len().min(12)]).into_owned();
        let Ok(p) = Packet::read(packet, Some(&name)) else {
            if i == 2 || i == 3 {
                return Err(format!("packet {i} wasn't read at all"));
            }
            continue;
        };
        if nightcarrier_qwk::board_id(&p.bbs.id).as_deref() != Some(p.bbs.id.as_str()) {
            return Err(format!("the board's id is {:?}", p.bbs.id));
        }
        let replies: Vec<Reply> = p
            .messages
            .iter()
            .take(200)
            .map(|m| Reply {
                conference: m.conference,
                to: m.from.clone(),
                subject: m.subject.clone(),
                body: quote(m),
                private: m.private,
                reference: m.number,
            })
            .collect();
        for r in &replies {
            if wrap(&r.body, 79).iter().any(|l| l.chars().count() > 79) {
                return Err("a wrapped line is longer than 79".into());
            }
        }
        for long in [false, true] {
            let msg = rep_messages(&p.bbs.id, &p.bbs.user, &replies, long, when);
            if !msg.len().is_multiple_of(nightcarrier_qwk::BLOCK) {
                return Err("a reply file isn't whole blocks".into());
            }
            let again = zip::write(
                &[("CONTROL.DAT", &control[..]), ("MESSAGES.DAT", &msg[..])],
                when,
            );
            let again = Packet::read(&again, None).map_err(|e| format!("replies: {e}"))?;
            if again.damaged || again.messages.len() != replies.len() {
                return Err(format!(
                    "{} replies read back as {} (damaged: {})",
                    replies.len(),
                    again.messages.len(),
                    again.damaged
                ));
            }
        }
    }
    Ok(())
}

/// Address-book entries and `.ncbook` files, as imported, NightCarrier's config, and public
/// BBS lists (`syncterm.lst`), with the Telnet BBS Guide's full listing.
fn book(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    if let Ok(mut e) = nightcarrier_book::Entry::from_ccgbbs(&text) {
        let _ = e.validate();
        let _ = e.screenshot_bytes();
        let _ = e.to_ccgbbs();
        // WebSocket addresses (CONN-13), and switching protocols on them.
        let _ = (e.target(), e.host(), e.dial_port(), e.protocol());
        for p in nightcarrier_book::Protocol::ALL {
            e.set_protocol(p);
            let _ = e.target();
        }
    }
    if let Some(ws) = nightcarrier_book::WebSocketAddress::parse(&text) {
        let _ = ws.url(23);
    }
    if let Ok(entries) = nightcarrier_book::file::read_entries(&text) {
        let again = nightcarrier_book::file::to_ncbook(&entries);
        let mut book = nightcarrier_book::default_book();
        let _ = nightcarrier_book::file::add_entries(&mut book, entries).describe();
        let _ = nightcarrier_book::file::read_entries(&again);
    }
    // Whatever was rescued from a damaged settings file reads back whole.
    let (config, trouble) = nightcarrier_book::Config::rescue(data);
    let saved = serde_json::to_vec(&config).unwrap();
    assert_eq!(nightcarrier_book::Config::rescue(&saved), (config, None));
    if let Some(nightcarrier_book::rescue::Trouble::Lost(names)) = trouble {
        assert!(!names.is_empty());
    }
    let guide = nightcarrier_book::guide::parse_full(&text);
    for g in &guide {
        let _ = g.machine();
    }
    let mut boards = nightcarrier_book::lists::parse_syncterm(&text);
    nightcarrier_book::lists::apply_guide(&mut boards, &guide);
    for board in boards {
        let _ = board.importable();
        let _ = board.entry(board.machine.unwrap_or("ansi")).to_ccgbbs();
    }
}

/// A failing input: its bytes, what went wrong, and the seed that replays
/// it with [`run_one`].
pub struct Failure {
    pub data: Vec<u8>,
    pub why: Problem,
    pub seed: u64,
}

/// Run `count` inputs for `target` from `seed`, catching panics. Returns
/// the first failure.
pub fn campaign(target: &str, seed: u64, count: usize) -> Option<Failure> {
    let seeds = seeds(target);
    let mut rng = Rng::new(seed);
    for _ in 0..count {
        let data = input(&mut rng, target, &seeds);
        let run_seed = rng.next_u64();
        if let Err(why) = run_one(target, &data, run_seed) {
            return Some(Failure {
                data,
                why,
                seed: run_seed,
            });
        }
    }
    None
}

/// Run one input; a panic becomes an error message.
pub fn run_one(target: &str, data: &[u8], seed: u64) -> Result<(), Problem> {
    let mut rng = Rng::new(seed);
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(target, data, &mut rng))) {
        Ok(result) => result,
        Err(e) => Err(format!(
            "panic: {}",
            e.downcast_ref::<String>()
                .map(String::as_str)
                .or(e.downcast_ref::<&str>().copied())
                .unwrap_or("?")
        )),
    }
}
