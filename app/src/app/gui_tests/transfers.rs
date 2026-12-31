//! Transfers through the whole app, with lrzsz on the board's end.

use std::path::PathBuf;

use egui_kittest::kittest::{NodeT, Queryable};

use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, click_item, screen_text, shows, wait_for,
};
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

/// Open with (XFER-13): a finished download is offered in the status bar
/// and the Transfer menu, and nothing starts until one is clicked.
#[test]
fn a_download_opens_in_a_program_when_asked() {
    use crate::open_with::{FOLDERS, STARTED};
    let Some(sz) = lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let started = || STARTED.with(|s| s.borrow().clone());
    let s = Scratch::new("openwith");
    let programs = s.dir.join("programs");
    std::fs::create_dir_all(&programs).unwrap();
    let exe = |n: &str| programs.join(format!("{n}{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(exe("x64sc"), "").unwrap();
    std::fs::write(exe("mine"), "").unwrap();
    FOLDERS.with(|f| *f.borrow_mut() = vec![programs.clone()]);
    let board_dir = s.dir.join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    let names = ["GAME.D64", "NEWS.TXT", "STAR.XEX"];
    for n in names {
        std::fs::write(board_dir.join(n), n).unwrap();
    }
    let args = names.map(String::from).to_vec();
    let board = FakeBoard::start(Behaviour::Program(sz, args, board_dir));
    let mut config = s.config();
    config.address_book = vec![board.entry("Files board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    click(&mut h, "Transfer");
    assert!(
        h.get_by_label("Open Downloaded File")
            .accesskit_node()
            .is_disabled()
    );
    super::support::press(&mut h, Default::default(), eframe::egui::Key::Escape);
    super::keys::open_and_connect(&mut h, "Files board");
    let downloads = s.dir.join("downloads");
    wait_for(&mut h, 30.0, "the files", |h| {
        h.state().transfer.is_none() && h.state().saved_files.len() == 3
    });
    h.run_steps(3);

    // Only the C64 disk has a program; nothing has been started.
    assert_eq!(started(), []);
    let game = downloads.join("GAME.D64");
    click_item(&mut h, "Open GAME.D64 in VICE");
    assert_eq!(started(), [(exe("x64sc"), game.clone())]);
    assert_eq!(h.state().status, "Opening GAME.D64 in VICE");
    assert!(h.query_by_label("Open GAME.D64 in VICE").is_none());

    // Settings: choose one for Atari files; it's saved.
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    script::answer(vec![exe("mine")]);
    let label = "Program for Atari programs and disks";
    h.get_by_label(label).scroll_to_me();
    super::support::idle(&mut h, 0.3);
    click(&mut h, label);
    let saved = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    assert_eq!(saved.open_with.get("atari"), Some(&exe("mine")));
    h.state_mut().windows.show_settings = false;
    h.run_steps(3);

    // Both from the menu now.
    click(&mut h, "Transfer");
    click_item(&mut h, "Open Downloaded File");
    assert!(shows(&h, "GAME.D64 in VICE"));
    click_item(&mut h, "STAR.XEX in mine");
    assert_eq!(
        started().last(),
        Some(&(exe("mine"), downloads.join("STAR.XEX")))
    );

    // A file that has gone says so.
    std::fs::remove_file(&game).unwrap();
    click(&mut h, "Transfer");
    click_item(&mut h, "Open Downloaded File");
    click_item(&mut h, "GAME.D64 in VICE");
    assert_eq!(started().len(), 2);
    assert!(h.state().status.ends_with("isn't there any more"));
}

/// A file saved by hand (Xmodem, Punter) is offered too, until the next
/// call; without a program there's no button.
#[test]
fn a_saved_file_is_offered_until_the_next_call() {
    use crate::open_with::FOLDERS;
    let s = Scratch::new("openwith-one");
    let board = FakeBoard::start(Behaviour::Answer(b"Ready.".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", "c64")];
    s.save(&config);
    let mut h = app(&s.config_path());
    let file = s.dir.join("demo.prg");
    let label = "Open demo.prg in VICE";
    h.state_mut().received = Some(b"x".to_vec());
    h.state_mut().save_received(&file);
    h.run_steps(3);
    assert!(h.query_by_label(label).is_none());

    let exe = s.dir.join(format!("x64sc{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(exe, "").unwrap();
    FOLDERS.with(|f| *f.borrow_mut() = vec![s.dir.clone()]);
    h.state_mut().save_received(&file);
    h.run_steps(3);
    assert_eq!(h.state().saved_files, [file]);
    assert!(h.query_by_label(label).is_some());
    super::keys::open_and_connect(&mut h, "Test board");
    h.run_steps(3);
    assert!(h.query_by_label(label).is_none());
}

/// Kermit (XFER-14): a board that starts sending is answered by itself, and
/// its first packet never reaches the screen. Both files are saved whole.
#[test]
fn a_kermit_download_starts_by_itself() {
    use nightcarrier_transfer::kermit::{OutgoingFile, Sender};
    let s = Scratch::new("kermit-auto");
    let files = two_files(&s.dir.join("board"));
    let outgoing = files.iter().map(|(name, data)| OutgoingFile {
        name: name.clone(),
        data: data.clone(),
    });
    let mut sender = Sender::new(outgoing.collect());
    let mut hello = b"Start your Kermit.\r\n".to_vec();
    hello.extend(sender.start());
    let board = FakeBoard::start(Behaviour::Answer(hello));
    let mut config = s.config();
    config.address_book = vec![board.entry("CP/M board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "CP/M board");
    let mut read = 0;
    let downloads = s.dir.join("downloads");
    wait_for(&mut h, 30.0, "both files", |h| {
        let heard = board.received()[read..].to_vec();
        read += heard.len();
        board.send(&sender.on_bytes(&heard));
        h.state().saved_files.len() == 2 && h.state().transfer.is_none()
    });
    for (name, data) in &files {
        assert_eq!(&std::fs::read(downloads.join(name)).unwrap(), data);
    }
    let status = &h.state().status;
    assert!(
        status.starts_with("Kermit received 2 files, 23000 bytes — saved 2 files in"),
        "{status}"
    );
    let screen = screen_text(h.state());
    assert!(screen.contains("Start your Kermit."), "{screen}");
    assert!(!screen.contains("~*") && !screen.contains("S~"), "{screen}");
}

/// With the setting off, only the Transfer menu starts a download.
#[test]
fn a_kermit_download_waits_when_told_to() {
    let s = Scratch::new("kermit-manual");
    let first = nightcarrier_transfer::kermit::Sender::new(Vec::new()).start();
    let board = FakeBoard::start(Behaviour::Answer([b"Go. ".as_slice(), &first].concat()));
    let mut config = s.config();
    config.address_book = vec![board.entry("CP/M board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    let label = "Start downloads automatically";
    h.get_by_label(label).scroll_to_me();
    super::support::idle(&mut h, 0.3);
    click(&mut h, label);
    let saved = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    assert!(!saved.kermit_auto);
    h.state_mut().windows.show_settings = false;
    h.run_steps(3);
    super::keys::open_and_connect(&mut h, "CP/M board");
    wait_for(&mut h, 5.0, "the text", |h| {
        screen_text(h.state()).contains("Go.")
    });
    super::support::idle(&mut h, 0.5);
    assert!(h.state().transfer.is_none());
    click(&mut h, "Transfer");
    click_item(&mut h, "Kermit Receive");
    assert_eq!(h.state().status, "Kermit receive; waiting for the sender");
}

/// G-Kermit on the board sends two files; then takes two from Kermit Send…
#[test]
fn kermit_both_ways_with_g_kermit() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(gkermit) = std::env::split_paths(&path)
        .map(|d| d.join("gkermit"))
        .find(|p| p.is_file())
    else {
        eprintln!("G-Kermit isn't installed: skipped");
        return;
    };
    let s = Scratch::new("gkermit");
    let mine = s.dir.join("mine");
    let files = two_files(&mine);
    let board_dir = s.dir.join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    // -P: names as they are.
    let run = |more: &[&str], dir: &std::path::Path| {
        let args = ["-X", "-q", "-i", "-P"].iter().chain(more);
        let args = args.map(|a| a.to_string()).collect();
        FakeBoard::start(Behaviour::Program(gkermit.clone(), args, dir.into()))
    };
    let sends = run(&["-s", "FIRST.TXT", "SECOND.BIN"], &mine);
    let takes = run(&["-r"], &board_dir);
    let mut config = s.config();
    config.address_book = vec![
        sends.entry("Files board", "ansi"),
        takes.entry("Upload board", "ansi"),
    ];
    s.save(&config);
    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "Files board");
    wait_for(&mut h, 30.0, "both files", |h| {
        h.state().saved_files.len() == 2 && h.state().transfer.is_none()
    });
    for (name, data) in &files {
        let got = std::fs::read(s.dir.join("downloads").join(name)).unwrap();
        assert_eq!(&got, data, "{name}");
    }

    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "Upload board");
    wait_for(&mut h, 5.0, "the call", |h| h.state().is_connected());
    script::answer(files.iter().map(|(n, _)| mine.join(n)).collect());
    click(&mut h, "Transfer");
    click_item(&mut h, "Kermit Send…");
    wait_for(&mut h, 30.0, "the upload", |h| {
        h.state()
            .status
            .starts_with("Kermit sent 2 files, 23000 bytes")
    });
    for (name, data) in &files {
        assert_eq!(&std::fs::read(board_dir.join(name)).unwrap(), data);
    }
}

/// A download that can't be saved (XFER-15) is kept until it can be, or is
/// thrown away.
#[test]
fn a_download_that_cant_be_saved_is_kept() {
    let Some(sz) = lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let s = Scratch::new("unsaved");
    let board_dir = s.dir.join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    for n in ["ONE.TXT", "TWO.TXT"] {
        std::fs::write(board_dir.join(n), n).unwrap();
    }
    let args = vec!["ONE.TXT".into(), "TWO.TXT".into()];
    let board = FakeBoard::start(Behaviour::Program(sz, args, board_dir));
    let mut config = s.config();
    config.address_book = vec![board.entry("Files board", "ansi")];
    s.save(&config);
    // A file where the download folder should be.
    let downloads = s.dir.join("downloads");
    std::fs::write(&downloads, "in the way").unwrap();
    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "Files board");
    wait_for(&mut h, 20.0, "the download", |h| {
        h.state().unsaved.len() == 2 && h.state().transfer.is_none()
    });
    h.run_steps(3);
    assert!(shows(&h, "• ONE.TXT (7 bytes)"));
    // It doesn't come between you and the board.
    assert!(!h.state().windows.blocks_typing());
    click(&mut h, "Try Again");
    assert_eq!(h.state().unsaved.len(), 2, "still in the way");
    assert!(h.state().status.starts_with("Could not save"));

    // Somewhere else.
    let elsewhere = s.dir.join("elsewhere");
    crate::dialogs::script::answer(vec![elsewhere.clone()]);
    click(&mut h, "Save In…");
    h.run_steps(3);
    assert!(h.state().unsaved.is_empty());
    assert!(!shows(&h, "Try Again"));
    for n in ["ONE.TXT", "TWO.TXT"] {
        assert_eq!(std::fs::read_to_string(elsewhere.join(n)).unwrap(), n);
    }
    assert!(h.state().status.starts_with("Saved 2 files in"));
}
