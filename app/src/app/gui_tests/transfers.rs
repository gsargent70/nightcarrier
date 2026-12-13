//! Transfers through the whole app, with lrzsz on the board's end.

use std::path::PathBuf;

use super::support::{Behaviour, FakeBoard, Scratch, app, click, click_item, wait_for};
use crate::dialogs::script;

/// lrzsz's `name` (`sz`, `rz`, `sb`, `rb`): its path and the options that
/// make it speak YMODEM where needed. Arch calls them `lrzsz-sz` and so on.
pub fn lrzsz(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for n in [name.to_string(), format!("lrzsz-{name}")] {
        for dir in std::env::split_paths(&path) {
            let p = dir.join(&n);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Two test files with different lengths and contents.
fn two_files(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    std::fs::create_dir_all(dir).unwrap();
    let files = vec![
        (
            "FIRST.TXT".to_string(),
            (0..3000u32).map(|i| (i % 251) as u8).collect::<Vec<u8>>(),
        ),
        (
            "SECOND.BIN".to_string(),
            (0..20_000u32).map(|i| (i * 31 + 7) as u8).collect(),
        ),
    ];
    for (name, data) in &files {
        std::fs::write(dir.join(name), data).unwrap();
    }
    files
}

/// Ymodem Receive and Ymodem-G Receive from the Transfer menu, with
/// lrzsz's `sb` sending two files: both land in the download folder, byte
/// for byte.
#[test]
fn ymodem_receives_two_files() {
    let Some(sz) = lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    for item in ["Ymodem Receive", "Ymodem-G Receive"] {
        let s = Scratch::new("yrecv");
        let board_dir = s.dir.join("board");
        let files = two_files(&board_dir);
        let mut args = vec!["--ymodem".to_string()];
        args.extend(files.iter().map(|(n, _)| n.clone()));
        let board = FakeBoard::start(Behaviour::Program(sz.clone(), args, board_dir));
        let mut config = s.config();
        config.address_book = vec![board.entry("Files board", "ansi")];
        config.zmodem_auto = false;
        s.save(&config);
        let mut h = app(&s.config_path());
        super::keys::open_and_connect(&mut h, "Files board");
        wait_for(&mut h, 5.0, "the call", |h| h.state().is_connected());
        click(&mut h, "Transfer");
        click_item(&mut h, item);
        let downloads = s.dir.join("downloads");
        wait_for(&mut h, 30.0, "both files", |h| {
            h.state().transfer.is_none()
                && files.iter().all(|(n, d)| {
                    std::fs::read(downloads.join(n)).is_ok_and(|g| g.len() == d.len())
                })
        });
        for (name, data) in &files {
            assert_eq!(
                &std::fs::read(downloads.join(name)).unwrap(),
                data,
                "{item}: {name}"
            );
        }
    }
}

/// Ymodem Send… with two files picked: lrzsz's `rb` on the board gets
/// both, byte for byte.
#[test]
fn ymodem_sends_two_files() {
    let Some(rz) = lrzsz("rz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let s = Scratch::new("ysend");
    let mine = s.dir.join("mine");
    let files = two_files(&mine);
    let board_dir = s.dir.join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    let board = FakeBoard::start(Behaviour::Program(
        rz,
        vec!["--ymodem".into()],
        board_dir.clone(),
    ));
    let mut config = s.config();
    config.address_book = vec![board.entry("Upload board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "Upload board");
    wait_for(&mut h, 5.0, "the call", |h| h.state().is_connected());
    script::answer(files.iter().map(|(n, _)| mine.join(n)).collect());
    click(&mut h, "Transfer");
    click_item(&mut h, "Ymodem Send…");
    // rb may save names that are all capitals in lower case (Arch's lrzsz
    // does; on Ubuntu CI it kept them): accept either.
    let got = |n: &str| {
        let lower = board_dir.join(n.to_lowercase());
        if lower.exists() {
            lower
        } else {
            board_dir.join(n)
        }
    };
    let arrived = |h: &egui_kittest::Harness<'static, crate::app::App>| {
        h.state().transfer.is_none()
            && files
                .iter()
                .all(|(n, d)| std::fs::read(got(n)).is_ok_and(|g| g.len() == d.len()))
    };
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !arrived(&h) && std::time::Instant::now() < end {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if !arrived(&h) {
        let listing: Vec<String> = std::fs::read_dir(&board_dir)
            .unwrap()
            .flatten()
            .map(|e| {
                format!(
                    "{:?} {}",
                    e.file_name(),
                    e.metadata().map_or(0, |m| m.len())
                )
            })
            .collect();
        let want: Vec<String> = files
            .iter()
            .map(|(n, d)| format!("{n} {}", d.len()))
            .collect();
        panic!(
            "the upload didn't arrive; status: {}; the board has {listing:?}, wanted {want:?}",
            h.state().status
        );
    }
    for (name, data) in &files {
        assert_eq!(&std::fs::read(got(name)).unwrap(), data, "{name}");
    }
}
