//! Transfers through the whole app, with lrzsz on the board's end.

use std::path::PathBuf;

use egui_kittest::kittest::Queryable;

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

/// A board that sends a file and hangs up at once answered the dial
/// queue: it isn't called again as if it were busy, and the notice says
/// where the file went.
#[test]
fn a_quick_download_ends_the_dial_queue() {
    let Some(sz) = lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let s = Scratch::new("dialdl");
    let board_dir = s.dir.join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    std::fs::write(board_dir.join("NEWS.TXT"), b"Short news.\r\n").unwrap();
    let board = FakeBoard::start(Behaviour::Program(sz, vec!["NEWS.TXT".into()], board_dir));
    let mut config = s.config();
    config.address_book = vec![board.entry("Files board", "ansi")];
    config.dial_rounds = 3;
    config.dial_pause = 5;
    s.save(&config);
    let mut h = app(&s.config_path());
    super::support::set_focused(&mut h, false);
    let ctx = h.ctx.clone();
    let entry = config.address_book[0].clone();
    h.state_mut().start_dial(&ctx, vec![entry]);
    let downloads = s.dir.join("downloads");
    wait_for(&mut h, 20.0, "the download and the queue", |h| {
        h.state().dial.is_none() && downloads.join("NEWS.TXT").is_file()
    });
    // Past the old busy window: no second call.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(12);
    while std::time::Instant::now() < until {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(board.calls(), 1, "the board was called again");
    let shown = super::support::notifications();
    assert!(
        shown.iter().any(|(t, _)| t == "Files board answered"),
        "{shown:?}"
    );
    let saved = shown
        .iter()
        .find(|(t, _)| t == "Download finished")
        .map(|(_, b)| b.clone())
        .unwrap_or_default();
    assert!(saved.contains("NEWS.TXT"), "the notice says {saved:?}");
}

/// Transfer > Open Download Folder and Settings' Open buttons open the
/// download and log folders (made first if need be).
#[test]
fn the_download_and_log_folders_open() {
    let s = Scratch::new("openfolder");
    s.save(&s.config());
    let mut h = app(&s.config_path());
    let opened = || crate::open_folder::OPENED.with(|o| o.borrow().clone());
    click(&mut h, "Transfer");
    click_item(&mut h, "Open Download Folder");
    let downloads = s.dir.join("downloads");
    assert_eq!(opened(), vec![downloads.clone()]);
    assert!(downloads.is_dir());
    click(&mut h, "Terminal");
    click_item(&mut h, "Settings…");
    let buttons = h.query_all_by_label("Open").count();
    assert_eq!(buttons, 2, "an Open button for each folder");
    for i in 0..2 {
        super::support::idle(&mut h, 0.3);
        let b = h.query_all_by_label("Open").nth(i).unwrap();
        b.scroll_to_me();
        super::support::idle(&mut h, 0.3);
        h.query_all_by_label("Open").nth(i).unwrap().click();
        super::support::idle(&mut h, 0.3);
    }
    let log_dir = h.state().log_dir();
    assert_eq!(opened(), vec![downloads.clone(), downloads, log_dir]);
}
