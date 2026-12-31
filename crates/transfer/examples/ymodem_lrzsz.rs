//! Check the YMODEM engines against lrzsz (`sb` / `rb`) over pipes.
//!
//! ```sh
//! cargo run -p nightcarrier-transfer --example ymodem_lrzsz -- recv OUTDIR FILE...  # sb FILE... → us
//! cargo run -p nightcarrier-transfer --example ymodem_lrzsz -- send WORKDIR FILE... # us → rb (in WORKDIR)
//! ```
//!
//! `YMODEM_G=1` makes our receiver ask for YMODEM-G. Extra lrzsz options can
//! go in `LRZSZ_OPTS` (e.g. `-k` for 1K blocks from `sb`). Exits non-zero
//! on failure.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use nightcarrier_transfer::Status;
use nightcarrier_transfer::ymodem::{OutgoingFile, Receiver, Sender};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts: Vec<String> = std::env::var("LRZSZ_OPTS")
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect();
    let g = std::env::var_os("YMODEM_G").is_some();
    let (mode, rest) = args.split_first().expect("recv|send DIR FILE...");
    let (dir, files) = rest.split_first().expect("DIR FILE...");
    let mut cmd = match mode.as_str() {
        "recv" => {
            // Named lrzsz-sb, it doesn't know it's sb: say YMODEM.
            let mut c = Command::new(tool("sb"));
            c.arg("--ymodem").args(&opts).args(files);
            c
        }
        "send" => {
            // Without --ymodem, rb offers ZMODEM for 50 s first.
            let mut c = Command::new(tool("rb"));
            c.arg("--ymodem").args(&opts).current_dir(dir);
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
        E::R(Receiver::new(g))
    } else {
        let list = files
            .iter()
            .map(|f| OutgoingFile {
                name: std::path::Path::new(f)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                data: std::fs::read(f).expect("read file"),
            })
            .collect();
        E::S(Sender::new(list))
    };
    let first = match &mut e {
        E::R(r) => r.start(),
        E::S(_) => Vec::new(),
    };
    to_child.write_all(&first).unwrap();
    let start = Instant::now();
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
        let got = rx.recv_timeout(Duration::from_secs(3));
        if std::env::var_os("YLOG").is_some() {
            match &got {
                Ok(b) => eprintln!(
                    "{:6.2} in  {:02x?}",
                    start.elapsed().as_secs_f32(),
                    &b[..b.len().min(12)]
                ),
                Err(e) => eprintln!("{:6.2} {e:?}", start.elapsed().as_secs_f32()),
            }
        }
        let mut out = match got {
            Ok(bytes) => match &mut e {
                E::R(r) => r.on_bytes(&bytes),
                E::S(s) => s.on_bytes(&bytes),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => match &mut e {
                E::R(r) => r.on_timeout(),
                E::S(s) => s.on_timeout(),
            },
            Err(_) => {
                println!("lrzsz closed its output");
                // A sender that hangs up without the end block: our
                // receiver's timeouts finish the batch.
                if let E::R(r) = &mut e {
                    for _ in 0..5 {
                        r.on_timeout();
                    }
                }
                break;
            }
        };
        // (YMODEM-G's file comes in pieces.)
        if let E::S(s) = &mut e {
            while s.streaming() {
                out.extend(s.more());
            }
        }
        if let E::R(r) = &mut e {
            for f in r.take_completed() {
                std::fs::write(std::path::Path::new(dir).join(&f.name), &f.data).unwrap();
                println!("received {} ({} bytes)", f.name, f.data.len());
                saved += 1;
            }
        }
        if std::env::var_os("YLOG").is_some() && !out.is_empty() {
            eprintln!(
                "{:6.2} out {:02x?} ({} bytes)",
                start.elapsed().as_secs_f32(),
                &out[..out.len().min(6)],
                out.len()
            );
        }
        if !out.is_empty() && to_child.write_all(&out).is_err() {
            break;
        }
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

/// `sb`/`rb`, or Arch's `lrzsz-sb`/`lrzsz-rb`.
fn tool(name: &str) -> String {
    let arch = format!("lrzsz-{name}");
    let on_path = |n: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(n).is_file()))
    };
    if on_path(name) { name.into() } else { arch }
}
