//! Check the Kermit engine against a real Kermit over pipes.
//!
//! ```sh
//! cargo run -p nightcarrier-transfer --example kermit_peer -- recv OUTDIR gkermit -X -i -s FILE...
//! cargo run -p nightcarrier-transfer --example kermit_peer -- send FILE... -- gkermit -X -i -r
//! ```
//!
//! `recv` saves what the command sends in OUTDIR; `send` sends the files to
//! it. `KLOG=1` shows the packets, and `KNOISE=9` damages one piece of data in
//! nine, both ways. `tools/kermit-test/run.sh` runs the whole
//! set of checks. Exits non-zero on failure.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use nightcarrier_transfer::Transfer;
use nightcarrier_transfer::kermit::OutgoingFile;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let now = Instant::now();
    let (dir, command, (mut transfer, first)) = match args.first().map(String::as_str) {
        Some("recv") => (&args[1][..], &args[2..], Transfer::kermit_receive(now)),
        Some("send") => {
            let end = args.iter().position(|a| a == "--").expect("-- COMMAND");
            let files = args[1..end]
                .iter()
                .map(|f| OutgoingFile {
                    name: Path::new(f)
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    data: std::fs::read(f).expect("read file"),
                })
                .collect();
            (".", &args[end + 1..], Transfer::kermit_send(files, now))
        }
        _ => panic!("recv OUTDIR COMMAND... | send FILE... -- COMMAND..."),
    };
    let log = std::env::var_os("KLOG").is_some();
    let show = |way: &str, b: &[u8]| {
        if log && !b.is_empty() {
            let text = b[..b.len().min(70)].escape_ascii();
            eprintln!(
                "{:6.2} {way} {} {text}",
                now.elapsed().as_secs_f32(),
                b.len()
            );
        }
    };

    let noise: Option<u32> = std::env::var("KNOISE").ok().and_then(|n| n.parse().ok());
    let mut pieces = 0;
    let mut damage = |b: &mut Vec<u8>| {
        pieces += u32::from(!b.is_empty());
        if !b.is_empty() && noise.is_some_and(|n| pieces % n == 0) {
            let at = b.len() * 2 / 3;
            b[at] ^= 2;
        }
    };

    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the command");
    let mut to_child = child.stdin.take().unwrap();
    let mut from_child = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 16384];
        while let Ok(n @ 1..) = from_child.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    show("out", &first);
    to_child.write_all(&first).unwrap();
    while !transfer.is_finished() {
        let mut out = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(mut b) => {
                damage(&mut b);
                show("in ", &b);
                transfer.on_bytes(&b, Instant::now())
            }
            Err(mpsc::RecvTimeoutError::Timeout) => transfer.poll(Instant::now()),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                println!("the command closed its output");
                break;
            }
        };
        for f in transfer.take_files() {
            println!("received {} ({} bytes)", f.name, f.data.len());
            std::fs::write(Path::new(dir).join(&f.name), &f.data).unwrap();
        }
        // (Nobody is left to send the last answer again.)
        if !transfer.is_finished() {
            damage(&mut out);
        }
        show("out", &out);
        if to_child.write_all(&out).is_err() {
            break;
        }
    }
    let took = now.elapsed().as_secs_f32();
    println!("{} ({took:.2} s)", transfer.progress_text());
    drop(to_child);
    let code = child.wait().unwrap();
    let ok = transfer.status() == &nightcarrier_transfer::Status::Complete && code.success();
    std::process::exit(if ok { 0 } else { 1 });
}
