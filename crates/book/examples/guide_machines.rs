//! Show the machine guessed for each board of a real Telnet BBS Guide
//! download (BOOK-16): `cargo run -p nightcarrier-book --example
//! guide_machines -- DIR`, where DIR holds the zip's `syncterm.lst` and
//! `full_*.txt`. Prints every board given a machine, then the totals.

use nightcarrier_book::{guide, lists};

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("usage: guide_machines DIR"));
    let read =
        |p: &std::path::Path| String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned();
    let full = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_lowercase();
            n.starts_with("full_") && n.ends_with(".txt")
        })
        .expect("no full_*.txt");
    let mut boards = lists::parse_syncterm(&read(&dir.join("syncterm.lst")));
    let guide = guide::parse_full(&read(&full));
    let guessed = lists::apply_guide(&mut boards, &guide);
    let mut tally = std::collections::BTreeMap::new();
    for b in &boards {
        if let Some(m) = b.machine {
            println!("{m:8} {:24} {}", b.software, b.name);
        }
        *tally.entry(b.machine.unwrap_or("ansi")).or_insert(0) += 1;
    }
    let matched = boards.iter().filter(|b| !b.software.is_empty()).count();
    println!(
        "{} boards, {} in the guide's {} records, {guessed} given a machine: {tally:?}",
        boards.len(),
        matched,
        guide.len()
    );
}
