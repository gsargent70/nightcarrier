//! Check the ZMODEM engines against lrzsz (`sz` / `rz`) over pipes.
//!
//! ```sh
//! cargo run -p nightcarrier-transfer --example zmodem_lrzsz -- recv OUTDIR FILE...   # sz FILE... → us
//! cargo run -p nightcarrier-transfer --example zmodem_lrzsz -- send FILE WORKDIR     # us → rz (in WORKDIR)
//! ```
//!
//! Extra lrzsz options can go in `LRZSZ_OPTS` (e.g. `-e` to escape all
//! control characters, `-8` for 8K blocks). Exits non-zero on failure.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use nightcarrier_transfer::Status;
use nightcarrier_transfer::zmodem::{Receiver, Sender};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts: Vec<String> = std::env::var("LRZSZ_OPTS")
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect();
    let (mode, rest) = args.split_first().expect("recv|send ...");
    let mut cmd = match mode.as_str() {
        "recv" => {
            let mut c = Command::new(tool("sz"));
            c.args(&opts).args(&rest[1..]);
            c
        }
        "send" => {
            let mut c = Command::new(tool("rz"));
            c.args(&opts).current_dir(&rest[1]);
            c
        }
        _ => panic!("recv|send"),
    };
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("lrzsz installed?");
    let mut to_child = child.stdin.take().unwrap();
    let mut from_child = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 16384];
        while let Ok(n) = from_child.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    enum E {
        R(Receiver),
        S(Sender),
    }
    let mut e = if mode == "recv" {
        E::R(Receiver::new())
    } else {
        let data = std::fs::read(&rest[0]).expect("read file");
        let name = std::path::Path::new(&rest[0])
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        E::S(Sender::new(&name, data))
    };
    let first = match &mut e {
        E::R(r) => r.start(),
        E::S(s) => s.start(),
    };
    to_child.write_all(&first).unwrap();
    let start = Instant::now();
    // ZLOG=DIR records both directions (out.bin = ours, in.bin = lrzsz's).
    let log = std::env::var_os("ZLOG").map(std::path::PathBuf::from);
    let mut log_out = first.clone();
    let mut log_in = Vec::new();
    let mut saved = 0;
    loop {
        let status = match &e {
            E::R(r) => r.status().clone(),
            E::S(s) => s.status().clone(),
        };
        if status.is_finished() {
            println!("status: {status:?} after {:?}", start.elapsed());
            break;
        }
        let out = match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(bytes) => match (log_in.extend_from_slice(&bytes), &mut e).1 {
                E::R(r) => r.on_bytes(&bytes),
                E::S(s) => s.on_bytes(&bytes),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => match &mut e {
                E::R(r) => r.on_timeout(),
                E::S(s) => s.on_timeout(),
            },
            Err(_) => {
                println!("lrzsz closed its output");
                break;
            }
        };
        if let E::R(r) = &mut e {
            for f in r.take_completed() {
                let path = std::path::Path::new(&rest[0]).join(&f.name);
                std::fs::write(&path, &f.data).unwrap();
                println!("received {} ({} bytes)", f.name, f.data.len());
                saved += 1;
            }
        }
        log_out.extend_from_slice(&out);
        if !out.is_empty() && to_child.write_all(&out).is_err() {
            break;
        }
    }
    if let Some(dir) = &log {
        std::fs::write(dir.join("out.bin"), &log_out).unwrap();
        std::fs::write(dir.join("in.bin"), &log_in).unwrap();
    }
    let _ = to_child.flush();
    drop(to_child);
    let code = child.wait().unwrap();
    println!("lrzsz exit: {code}, files received here: {saved}");
    let ok = match &e {
        E::R(r) => r.status() == &Status::Complete,
        E::S(s) => s.status() == &Status::Complete,
    } && code.success();
    std::process::exit(if ok { 0 } else { 1 });
}

/// `sz`/`rz`, or Arch's `lrzsz-sz`/`lrzsz-rz`.
fn tool(name: &str) -> String {
    let arch = format!("lrzsz-{name}");
    let on_path = |n: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(n).is_file()))
    };
    if on_path(name) { name.into() } else { arch }
}
