//! The Rust side of `tools/qwk-test/run.sh`, which checks this crate
//! against packets written and read by a separate Python program.
//!
//! `qwk_peer read FILE.QWK` prints the packet as JSON.
//! `qwk_peer rep OUT.REP ID FROM LONG` writes a reply packet from the
//! replies on standard input, one a line: conference, to, subject,
//! private (0/1), reference and body, tab-separated, the body's line
//! ends written `\n`.

use std::io::Read;

use nightcarrier_qwk::{Packet, Reply, Stamp, rep};

fn json(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["read", file] => {
            let data = std::fs::read(file).map_err(|e| e.to_string())?;
            let name = std::path::Path::new(file)
                .file_name()
                .and_then(|n| n.to_str());
            let p = Packet::read(&data, name)?;
            let b = &p.bbs;
            let conferences: Vec<String> = p
                .conferences
                .iter()
                .map(|c| format!("[{},{}]", c.number, json(&c.name)))
                .collect();
            let messages: Vec<String> = p
                .messages
                .iter()
                .map(|m| {
                    format!(
                        "{{\"conference\":{},\"number\":{},\"to\":{},\"from\":{},\"subject\":{},\
                         \"when\":{},\"private\":{},\"reference\":{},\"body\":{}}}",
                        m.conference,
                        m.number,
                        json(&m.to),
                        json(&m.from),
                        json(&m.subject),
                        json(&m.when),
                        m.private,
                        m.reference,
                        json(&m.body)
                    )
                })
                .collect();
            let bulletins: Vec<String> = p
                .bulletins
                .iter()
                .map(|b| format!("[{},{}]", json(&b.name), json(&b.text)))
                .collect();
            println!(
                "{{\"name\":{},\"city\":{},\"phone\":{},\"sysop\":{},\"id\":{},\"user\":{},\
                 \"long_fields\":{},\"damaged\":{},\"conferences\":[{}],\"bulletins\":[{}],\
                 \"messages\":[{}]}}",
                json(&b.name),
                json(&b.city),
                json(&b.phone),
                json(&b.sysop),
                json(&b.id),
                json(&b.user),
                p.long_fields,
                p.damaged,
                conferences.join(","),
                bulletins.join(","),
                messages.join(",")
            );
            Ok(())
        }
        ["rep", out, id, from, long] => {
            let mut input = String::new();
            std::io::stdin()
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            let replies: Vec<Reply> = input
                .lines()
                .map(|line| {
                    let f: Vec<&str> = line.splitn(6, '\t').collect();
                    Reply {
                        conference: f[0].parse().expect("conference"),
                        to: f[1].into(),
                        subject: f[2].into(),
                        private: f[3] == "1",
                        reference: f[4].parse().expect("reference"),
                        body: f[5].replace("\\n", "\n"),
                    }
                })
                .collect();
            let when = Stamp {
                year: 2026,
                month: 12,
                day: 26,
                hour: 21,
                minute: 5,
            };
            let data = rep(id, from, &replies, *long == "1", when)?;
            std::fs::write(out, data).map_err(|e| e.to_string())
        }
        _ => Err("usage: qwk_peer read FILE | qwk_peer rep OUT ID FROM LONG".into()),
    }
}
