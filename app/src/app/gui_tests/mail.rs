//! Terminal → Offline Mail (MAIL-02): QWK packets downloaded from a
//! board, read off line.

use egui_kittest::kittest::Queryable;

use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, click_item, shows, shows_containing, wait_for,
};
use super::transfers::lrzsz;
use crate::dialogs::script;
use nightcarrier_qwk::testing::{Extras, qwk, sample};

/// The sample board's packet: five messages, two of them to the caller.
pub fn packet() -> Vec<u8> {
    let (bbs, conferences, messages) = sample();
    qwk(&bbs, &conferences, &messages, Extras::HeadersDat)
}

/// A packet downloaded from a board is offered in the status bar, opens
/// in the mail window, and what's read there is still read next time.
#[test]
fn a_downloaded_packet_is_read_off_line() {
    let Some(sz) = lrzsz("sz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let s = Scratch::new("mail-download");
    let board_dir = s.dir.join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    std::fs::write(board_dir.join("VERT.QWK"), packet()).unwrap();
    let board = FakeBoard::start(Behaviour::Program(sz, vec!["VERT.QWK".into()], board_dir));
    let mut config = s.config();
    config.address_book = vec![board.entry("Mail board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "Mail board");
    wait_for(&mut h, 30.0, "the packet", |h| {
        h.state().transfer.is_none() && h.state().saved_files.len() == 1
    });
    h.run_steps(3);
    // Nothing is taken in until asked.
    assert!(!s.dir.join("mail").exists());
    assert!(h.state().windows.mail.is_none());

    click(&mut h, "Read Mail in VERT.QWK");
    assert_eq!(h.state().status, "5 new messages from Vertrauen");
    assert!(shows_containing(&h, "Offline Mail: Vertrauen"));
    assert!(h.query_by_label("Read Mail in VERT.QWK").is_none());
    // The download itself stays where it was.
    assert!(s.dir.join("downloads/VERT.QWK").exists());

    // It opens on the mail written to you.
    assert!(shows(&h, "To You  (2 new of 2)"));
    assert!(shows(&h, "General  (2 new of 2)"));
    assert!(shows(&h, "Choose a message, or Next Unread."));
    click(&mut h, "Your account");
    assert!(shows(&h, "A private word."));
    assert!(shows_containing(&h, "in E-mail, private"));
    assert!(shows(&h, "To You  (1 new of 2)"));
    assert!(shows(&h, "E-mail  (1)"));

    // A conference, a long subject from HEADERS.DAT, the PC characters.
    click(&mut h, "General  (2 new of 2)");
    assert!(shows(
        &h,
        "Re: A subject line that runs well past twenty-five characters"
    ));
    click(&mut h, "Welcome");
    assert!(shows_containing(&h, "The café is open: ┌─┐ 50% off."));
    assert!(shows(&h, "General  (1 new of 2)"));

    // The board's own text, without its colour codes.
    click(&mut h, "HELLO");
    assert!(shows(&h, "Welcome to the board"));

    // Next time, what was read still is.
    drop(h);
    let mut h = app(&s.config_path());
    super::support::press(&mut h, eframe::egui::Modifiers::ALT, eframe::egui::Key::O);
    h.run_steps(3);
    assert!(shows(&h, "To You  (1 new of 2)"));
    assert!(shows(&h, "General  (1 new of 2)"));
    assert!(shows(&h, "Retro Computing  (2 new of 2)"));
}

/// Packets open from a file too; one that's here already, or isn't a
/// packet, says so; Next Unread walks everything; Delete removes it.
#[test]
fn packets_open_from_files_and_can_be_deleted() {
    let s = Scratch::new("mail-file");
    s.save(&s.config());
    let file = s.dir.join("vert.qwk");
    std::fs::write(&file, packet()).unwrap();
    let junk = s.dir.join("JUNK.QWK");
    std::fs::write(&junk, b"\x60\xEA an ARJ file").unwrap();
    let mut h = app(&s.config_path());
    click(&mut h, "Terminal");
    click_item(&mut h, "Offline Mail");
    assert!(shows(&h, "No mail yet"));

    script::answer(vec![junk]);
    click(&mut h, "Open Packet…");
    h.run_steps(3);
    let why = "JUNK.QWK: this packet is packed with ARJ, which NightCarrier can't unpack: \
               choose ZIP in the board's mail settings";
    assert_eq!(h.state().status, why);
    // In the status bar and in the mail window.
    assert_eq!(h.query_all_by_label(why).count(), 2);
    assert!(shows(&h, "No mail yet"));
    assert!(!s.dir.join("mail").exists());

    script::answer(vec![file.clone()]);
    click(&mut h, "Open Packet…");
    h.run_steps(3);
    assert_eq!(h.state().status, "5 new messages from Vertrauen");
    let seen = script::seen();
    let dialog = seen.last().unwrap();
    assert_eq!(dialog.title, "Open a QWK mail packet");
    assert!(dialog.extensions[0].contains(&"qwk".to_string()));
    assert_eq!(
        h.query_all_by_label(why).count(),
        0,
        "the old complaint has gone"
    );
    script::answer(vec![file]);
    click(&mut h, "Open Packet…");
    h.run_steps(3);
    assert_eq!(
        h.state().status,
        "vert.qwk is already in your mail from Vertrauen"
    );

    // Every message once, yours first.
    let mut read = Vec::new();
    for _ in 0..5 {
        click(&mut h, "Next Unread");
        let mail = h.state().windows.mail.as_ref().unwrap();
        let m = &mail.board.as_ref().unwrap().packet.messages[mail.selected.unwrap()];
        read.push(m.number);
    }
    assert_eq!(read, [17, 9, 4243, 4242, 10]);
    assert!(shows(&h, "Retro Computing  (2)"));
    click(&mut h, "Next Unread");
    assert_eq!(h.state().status, "No unread mail.");
    click(&mut h, "Mark Unread");
    assert!(shows(&h, "Retro Computing  (1 new of 2)"));

    // Deleting asks first.
    click(&mut h, "Delete Mail…");
    assert!(shows(&h, "Delete all the mail from this board?"));
    click(&mut h, "Keep");
    assert!(s.dir.join("mail/VERT/packets").is_dir());
    click(&mut h, "Delete Mail…");
    click(&mut h, "Delete");
    assert_eq!(h.state().status, "Deleted the mail from Vertrauen.");
    assert!(shows(&h, "No mail yet"));
    assert!(!s.dir.join("mail/VERT").exists());
}
