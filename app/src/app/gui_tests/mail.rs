//! Terminal → Offline Mail (MAIL-02): QWK packets downloaded from a
//! board, read off line.

use egui_kittest::kittest::{NodeT, Queryable};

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
    // It's that board's mail (MAIL-04).
    let line = crate::mail::Line::new("Mail board", "127.0.0.1", board.port);
    assert_eq!(shown_board(&h).lines, [line]);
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

/// A text box of the mail window, by the name a screen reader says.
fn input<'h>(
    h: &'h egui_kittest::Harness<'static, crate::app::App>,
    name: &'static str,
) -> egui_kittest::Node<'h> {
    use eframe::egui::accesskit::Role;
    use egui_kittest::kittest::by;
    h.get(by().predicate(move |n| {
        matches!(n.role(), Role::TextInput | Role::MultilineTextInput)
            && n.label().as_deref() == Some(name)
    }))
}

fn type_into(
    h: &mut egui_kittest::Harness<'static, crate::app::App>,
    name: &'static str,
    text: &str,
) {
    super::support::fill(h, |h| input(h, name), text);
}

fn waiting(h: &egui_kittest::Harness<'static, crate::app::App>) -> Vec<nightcarrier_qwk::Reply> {
    let mail = h.state().windows.mail.as_ref().unwrap();
    mail.board.as_ref().unwrap().replies().to_vec()
}

fn shown_board<'h>(
    h: &'h egui_kittest::Harness<'static, crate::app::App>,
) -> &'h crate::mail::Board {
    h.state()
        .windows
        .mail
        .as_ref()
        .unwrap()
        .board
        .as_ref()
        .unwrap()
}

/// The board whose replies are on their way up.
fn uploading<'h>(h: &'h egui_kittest::Harness<'static, crate::app::App>) -> Option<&'h str> {
    h.state().rep_upload.as_ref().map(|(id, _)| id.as_str())
}

/// The replies in a reply packet, read back the way a board would.
fn replies_in(rep: &[u8]) -> Vec<nightcarrier_qwk::Message> {
    use nightcarrier_qwk::{Packet, testing, zip};
    let members = zip::read(rep).unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].name, "VERT.MSG");
    assert_eq!(&members[0].data[..8], b"VERT    ");
    let (bbs, conferences, _) = sample();
    let again = testing::pack(&bbs, &conferences, &members[0].data, None);
    Packet::read(&again, None).unwrap().messages
}

/// Write a reply and a new message off line; they wait through a restart,
/// and go up when the board asks for a ZMODEM upload (lrzsz's `rz` plays
/// the board and keeps what arrives).
#[test]
fn replies_are_written_kept_and_uploaded() {
    let Some(rz) = lrzsz("rz") else {
        eprintln!("lrzsz isn't installed: skipped");
        return;
    };
    let s = Scratch::new("mail-reply");
    let board_dir = s.dir.join("board");
    std::fs::create_dir_all(&board_dir).unwrap();
    let board = FakeBoard::start(Behaviour::Program(rz, Vec::new(), board_dir.clone()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Mail board", "ansi")];
    s.save(&config);
    let file = s.dir.join("VERT.QWK");
    std::fs::write(&file, packet()).unwrap();
    let mut h = app(&s.config_path());
    h.state_mut().open_packet(&file);
    h.run_steps(3);
    assert!(shows(&h, "To Send  (0)"));

    // A reply: to the writer, in the same conference, private as the
    // message was, with its text quoted.
    click(&mut h, "Next Unread");
    click(&mut h, "Reply");
    assert_eq!(input(&h, "To").value().as_deref(), Some("Digital Man"));
    assert_eq!(
        input(&h, "Subject").value().as_deref(),
        Some("Re: Your account")
    );
    let quoted = " -=> Digital Man wrote to Greg <=-\n\n DM> A private word.\n\n";
    assert_eq!(input(&h, "Message").value().as_deref(), Some(quoted));
    assert!(shows(&h, "From GREG"));
    {
        let mail = h.state_mut().windows.mail.as_mut().unwrap();
        mail.draft
            .as_mut()
            .unwrap()
            .reply
            .body
            .push_str("Thanks, got it.\n");
    }
    click(&mut h, "Keep to Send");
    assert_eq!(h.state().status, "1 reply to send, next time you call.");
    assert!(shows(&h, "To Send  (1)"));

    // A new message; one without a subject isn't kept.
    click(&mut h, "General  (2 new of 2)");
    click(&mut h, "New Message");
    assert_eq!(input(&h, "To").value().as_deref(), Some("All"));
    type_into(&mut h, "Message", "Is anybody there?");
    click(&mut h, "Keep to Send");
    assert!(shows(
        &h,
        "A message needs someone to go to, a subject and some text."
    ));
    assert_eq!(waiting(&h).len(), 1);
    let long = "A subject that is much longer than twenty-five characters";
    type_into(&mut h, "Subject", long);
    click(&mut h, "Keep to Send");
    assert!(shows(&h, "To Send  (2)"));
    assert!(
        h.query_by_label("A message needs someone to go to, a subject and some text.")
            .is_none()
    );

    // Change one, write and throw away another.
    click(&mut h, "To Send  (2)");
    click(&mut h, long);
    click(&mut h, "Edit Reply");
    type_into(&mut h, "To", "Somebody");
    click(&mut h, "Keep to Send");
    click(&mut h, "New Message");
    click(&mut h, "Discard");
    let kept = waiting(&h);
    assert_eq!(kept.len(), 2);
    assert_eq!(
        (kept[0].conference, kept[0].reference, kept[0].private),
        (0, 17, true)
    );
    assert_eq!(
        (kept[1].conference, kept[1].to.as_str()),
        (1001, "Somebody")
    );

    // They wait on disk: a new start, a call, and the board asks for a
    // file.
    drop(h);
    let mut h = app(&s.config_path());
    super::keys::open_and_connect(&mut h, "Mail board");
    wait_for(&mut h, 10.0, "the offer", |h| {
        h.query_by_label("Send 2 replies to Vertrauen").is_some()
    });
    assert!(h.state().dialog.is_none(), "no file is asked for");
    click(&mut h, "Send 2 replies to Vertrauen");
    let arrived = |name: &str| {
        // rz may save a name in capitals in lower case.
        [name.to_string(), name.to_lowercase()]
            .iter()
            .find_map(|n| std::fs::read(board_dir.join(n)).ok())
    };
    wait_for(&mut h, 30.0, "the upload", |h| {
        h.state().transfer.is_none() && h.state().status.contains("sent to")
    });
    assert_eq!(h.state().status, "2 replies sent to Vertrauen.");
    let got = replies_in(&arrived("VERT.REP").expect("the board has VERT.REP"));
    assert_eq!(got.len(), 2);
    assert_eq!(
        (
            got[0].to.as_str(),
            got[0].from.as_str(),
            got[0].subject.as_str()
        ),
        ("Digital Man", "GREG", "Re: Your account")
    );
    // In a reply packet the conference is where a message's number is.
    assert_eq!(
        (got[0].number, got[0].private, got[0].reference),
        (0, true, 17)
    );
    assert_eq!(got[0].body, format!("{}Thanks, got it.", quoted));
    assert_eq!(
        (got[1].to.as_str(), got[1].subject.as_str()),
        ("Somebody", long)
    );
    assert_eq!(
        (got[1].number, got[1].body.as_str()),
        (1001, "Is anybody there?")
    );

    // Nothing waits any more, and the packet written for the upload has
    // gone.
    assert!(!s.dir.join("mail/VERT/VERT.REP").exists());
    super::support::press(&mut h, eframe::egui::Modifiers::ALT, eframe::egui::Key::O);
    h.run_steps(3);
    assert!(shows(&h, "To Send  (0)"));
    assert!(shows(&h, "Sent  (2)"));
    click(&mut h, "Sent  (2)");
    click(&mut h, long);
    assert!(shows(&h, "Is anybody there?"));
    assert!(h.query_by_label("Edit Reply").is_none());
}

/// The offer when a board asks for an upload can be turned down for
/// another file; the reply packet can be saved and marked sent by hand;
/// without replies a file is asked for as before.
#[test]
fn the_reply_packet_is_offered_saved_or_marked_sent() {
    use nightcarrier_transfer::zmodem::ZRINIT_SIGNATURE;
    let s = Scratch::new("mail-rep");
    let board = FakeBoard::start(Behaviour::Answer(b"Ready.".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", "ansi")];
    s.save(&config);
    let file = s.dir.join("VERT.QWK");
    std::fs::write(&file, packet()).unwrap();
    let mut h = app(&s.config_path());
    super::keys::call(&mut h, "Test board", "Ready.");
    let dialogs = || script::seen().len();

    // Nothing waiting: the usual file dialog.
    let before = dialogs();
    board.send(ZRINIT_SIGNATURE);
    wait_for(&mut h, 5.0, "the file dialog", |_| dialogs() == before + 1);
    h.run_steps(3);
    assert!(
        h.query_by_label("The board is ready to receive a file.")
            .is_none()
    );

    h.state_mut().open_packet(&file);
    h.run_steps(3);
    click(&mut h, "Next Unread");
    click(&mut h, "Reply");
    click(&mut h, "Keep to Send");
    assert!(shows(&h, "To Send  (1)"));

    // Now the replies are offered first; Cancel asks for nothing.
    let before = dialogs();
    board.send(ZRINIT_SIGNATURE);
    wait_for(&mut h, 5.0, "the offer", |h| {
        h.query_by_label("Send 1 reply to Vertrauen").is_some()
    });
    click(&mut h, "Cancel");
    assert!(h.query_by_label("Send 1 reply to Vertrauen").is_none());
    assert_eq!(dialogs(), before);
    board.send(ZRINIT_SIGNATURE);
    wait_for(&mut h, 5.0, "the offer again", |h| {
        h.query_by_label("Choose a File…").is_some()
    });
    click(&mut h, "Choose a File…");
    assert_eq!(dialogs(), before + 1);
    assert_eq!(waiting(&h).len(), 1, "nothing was sent");

    // A board that skips the file (it has one of that name, say) ends
    // the transfer in order, and has nothing: the reply still waits.
    use nightcarrier_transfer::zmodem::{Header, ZFIN, ZRINIT, ZSKIP, hex_header};
    board.send(ZRINIT_SIGNATURE);
    wait_for(&mut h, 5.0, "the offer once more", |h| {
        h.query_by_label("Send 1 reply to Vertrauen").is_some()
    });
    click(&mut h, "Send 1 reply to Vertrauen");
    assert_eq!(uploading(&h), Some("VERT"));
    board.send(&hex_header(Header::flags(ZRINIT, 0)));
    board.send(&hex_header(Header::pos(ZSKIP, 0)));
    board.send(&hex_header(Header::pos(ZFIN, 0)));
    wait_for(&mut h, 10.0, "the skipped upload to end", |h| {
        h.state().transfer.is_none()
    });
    assert_eq!(
        h.state().status,
        "The board didn't take the reply packet (it skipped the file): your replies are still \
         waiting."
    );
    assert_eq!(waiting(&h).len(), 1);

    // With another protocol the upload starts from the mail window. One
    // that's cancelled, or cut off by the call ending, sends nothing.
    click(&mut h, "To Send  (1)");
    click(&mut h, "Upload to the Board");
    click_item(&mut h, "Kermit");
    assert!(h.state().transfer.is_some());
    assert_eq!(uploading(&h), Some("VERT"));
    assert!(s.dir.join("mail/VERT/VERT.REP").exists());
    h.state_mut().cancel_transfer();
    h.run_steps(3);
    assert_eq!(uploading(&h), None);
    assert_eq!(waiting(&h).len(), 1);
    click(&mut h, "Upload to the Board");
    click_item(&mut h, "Ymodem");
    assert_eq!(uploading(&h), Some("VERT"));
    h.state_mut().hang_up();
    h.run_steps(3);
    assert!(h.state().transfer.is_none());
    assert_eq!(uploading(&h), None);
    assert_eq!(waiting(&h).len(), 1);
    // Off line there's nothing to upload to.
    assert!(
        h.get_by_label("Upload to the Board")
            .accesskit_node()
            .is_disabled()
    );

    // Saved as a file, to upload some other way; then marked sent.
    let out = s.dir.join("out.rep");
    script::answer(vec![out.clone()]);
    click(&mut h, "Save Reply Packet…");
    h.run_steps(3);
    let seen = script::seen();
    assert_eq!(seen.last().unwrap().name.as_deref(), Some("VERT.REP"));
    assert_eq!(
        h.state().status,
        format!("Saved 1 reply as {}", out.display())
    );
    let got = replies_in(&std::fs::read(&out).unwrap());
    assert_eq!(got[0].subject, "Re: Your account");
    assert_eq!(waiting(&h).len(), 1);
    // A message being written stays through all that follows: the
    // replies going, and the same board's packet opened again.
    click(&mut h, "New Message");
    type_into(&mut h, "Subject", "Half written");
    type_into(&mut h, "Message", "Not finished yet");
    click(&mut h, "Mark as Sent");
    assert_eq!(h.state().status, "1 reply sent to Vertrauen.");
    assert!(shows(&h, "To Send  (0)") && shows(&h, "Sent  (1)"));
    assert!(shows(
        &h,
        "Nothing to send. Reply to a message, or write a new one."
    ));
    h.state_mut().open_packet(&file);
    h.run_steps(3);
    assert_eq!(
        input(&h, "Subject").value().as_deref(),
        Some("Half written")
    );
    assert_eq!(
        input(&h, "Message").value().as_deref(),
        Some("Not finished yet")
    );
    click(&mut h, "Keep to Send");
    assert!(shows(&h, "To Send  (1)") && shows(&h, "Sent  (1)"));
    assert_eq!(waiting(&h)[0].subject, "Half written");
}

/// Mail with a reply waiting, from the board `id`, taken in from a file.
fn mail_from(h: &mut egui_kittest::Harness<'static, crate::app::App>, s: &Scratch, id: &str) {
    let (mut bbs, conferences, messages) = sample();
    bbs.id = id.into();
    bbs.name = format!("Board {id}");
    let file = s.dir.join(format!("{id}.QWK"));
    std::fs::write(&file, qwk(&bbs, &conferences, &messages, Extras::None)).unwrap();
    h.state_mut().open_packet(&file);
    h.run_steps(3);
    click(h, "Next Unread");
    click(h, "Reply");
    click(h, "Keep to Send");
}

/// Replies are offered to the board they're for (MAIL-04): learned when
/// they're first sent, or chosen in the mail window, which can call it.
#[test]
fn replies_go_to_their_own_board() {
    use nightcarrier_transfer::zmodem::{
        Header, ZFIN, ZRINIT, ZRINIT_SIGNATURE, ZRPOS, hex_header,
    };
    let s = Scratch::new("mail-lines");
    let one = FakeBoard::start(Behaviour::Answer(b"Board one.".to_vec()));
    let two = FakeBoard::start(Behaviour::Answer(b"Board two.".to_vec()));
    let mut config = s.config();
    config.address_book = vec![
        one.entry("Entry one", "ansi"),
        two.entry("Entry two", "ansi"),
    ];
    // The two are on one computer here: each is its own address.
    config.address_book[1].address = "localhost".into();
    s.save(&config);
    let mut h = app(&s.config_path());
    mail_from(&mut h, &s, "ONE");
    mail_from(&mut h, &s, "TWO");

    // Where they belong isn't known, so there's nothing to call, and both
    // are offered.
    let call = |h: &egui_kittest::Harness<'static, crate::app::App>| {
        h.get_by_label("Call").accesskit_node().is_disabled()
    };
    assert!(shown_board(&h).lines.is_empty() && call(&h));
    super::keys::call(&mut h, "Entry one", "Board one.");
    one.send(ZRINIT_SIGNATURE);
    wait_for(&mut h, 5.0, "the offer", |h| {
        h.query_by_label("Send 1 reply to Board ONE").is_some()
    });
    assert!(shows(&h, "Send 1 reply to Board TWO"));

    // The board takes ONE's: that's where ONE belongs from now on.
    click(&mut h, "Send 1 reply to Board ONE");
    one.send(&hex_header(Header::flags(ZRINIT, 0)));
    one.send(&hex_header(Header::pos(ZRPOS, 0)));
    one.send(&hex_header(Header::flags(ZRINIT, 0)));
    one.send(&hex_header(Header::pos(ZFIN, 0)));
    wait_for(&mut h, 10.0, "the upload to end", |h| {
        h.state().transfer.is_none()
    });
    assert_eq!(h.state().status, "1 reply sent to Board ONE.");
    // With nothing waiting for it, a file is asked for: TWO isn't offered.
    let before = script::seen().len();
    wait_for(&mut h, 10.0, "the end of the transfer's own bytes", |h| {
        h.state()
            .drain_until
            .is_none_or(|t| std::time::Instant::now() > t)
    });
    one.send(ZRINIT_SIGNATURE);
    wait_for(&mut h, 5.0, "the file dialog", |_| {
        script::seen().len() == before + 1
    });
    assert!(h.state().windows.rep_offer.is_none());

    // TWO's entry is chosen by hand, off line, and called from there.
    h.state_mut().hang_up();
    h.run_steps(3);
    assert_eq!(shown_board(&h).id, "TWO");
    h.get_by_role_and_label(
        eframe::egui::accesskit::Role::ComboBox,
        "Address-book entry",
    )
    .click();
    h.run_steps(3);
    click(&mut h, "Entry two");
    assert_eq!(shown_board(&h).lines[0].name, "Entry two");
    assert!(!call(&h));
    click(&mut h, "Call");
    wait_for(&mut h, 5.0, "board two", |h| {
        super::support::screen_text(h.state()).contains("Board two.")
    });
    assert!(call(&h), "one call at a time");
    two.send(ZRINIT_SIGNATURE);
    wait_for(&mut h, 5.0, "TWO's offer", |h| {
        h.query_by_label("Send 1 reply to Board TWO").is_some()
    });
    assert!(h.query_by_label("Send 1 reply to Board ONE").is_none());

    // It's all there next time.
    drop(h);
    let mut h = app(&s.config_path());
    super::support::press(&mut h, eframe::egui::Modifiers::ALT, eframe::egui::Key::O);
    h.run_steps(3);
    assert_eq!(shown_board(&h).lines[0].name, "Entry one");
}

/// A packet named on the command line, as a file manager's Open With does,
/// opens in Offline Mail (MAIL-05); one that isn't there says so.
#[test]
fn a_packet_on_the_command_line_opens_in_offline_mail() {
    let s = Scratch::new("mail-arg");
    s.save(&s.config());
    let file = s.dir.join("My mail.Qwk");
    std::fs::write(&file, packet()).unwrap();
    let h = super::support::app_given(&s.config_path(), file.to_str().unwrap());
    assert_eq!(h.state().status, "5 new messages from Vertrauen");
    assert!(shows_containing(&h, "Offline Mail: Vertrauen"));
    assert!(h.state().replay.is_none() && h.state().session.is_none());
    assert!(shown_board(&h).lines.is_empty(), "no board sent it here");
    assert!(file.exists());
    drop(h);
    let gone = s.dir.join("GONE.QWK");
    let h = super::support::app_given(&s.config_path(), gone.to_str().unwrap());
    assert!(
        h.state().status.starts_with("GONE.QWK: "),
        "{}",
        h.state().status
    );
}

/// Closing the window, or quitting, in the middle of a message: it's still
/// there next time (MAIL-06), and goes once it's kept or discarded.
#[test]
fn a_message_being_written_is_never_lost() {
    let s = Scratch::new("mail-unfinished");
    s.save(&s.config());
    let file = s.dir.join("VERT.QWK");
    std::fs::write(&file, packet()).unwrap();
    let alt_o = |h: &mut egui_kittest::Harness<'static, crate::app::App>| {
        h.state_mut().toggle_mail();
        h.run_steps(3);
    };
    let body = |h: &egui_kittest::Harness<'static, crate::app::App>| {
        let mail = h.state().windows.mail.as_ref().unwrap();
        mail.draft.as_ref().map(|d| d.reply.body.clone())
    };
    let mut h = app(&s.config_path());
    h.state_mut().open_packet(&file);
    h.run_steps(3);
    // Opened and left alone, a reply isn't worth keeping.
    click(&mut h, "Next Unread");
    click(&mut h, "Reply");
    alt_o(&mut h);
    assert!(h.state().windows.mail.is_none());
    alt_o(&mut h);
    assert_eq!(body(&h), None);

    click(&mut h, "New Message");
    type_into(&mut h, "Subject", "Half done");
    type_into(&mut h, "Message", "Dear all,");
    alt_o(&mut h);
    assert!(h.state().windows.mail.is_none());
    alt_o(&mut h);
    h.run_steps(3);
    assert_eq!(body(&h).as_deref(), Some("Dear all,"));
    assert_eq!(
        h.state().status,
        "The message you were writing is back in Offline Mail."
    );
    // While it's open it's saved too, in case the power goes.
    type_into(&mut h, "Message", "Dear all, hello");
    let state = s.dir.join("mail/VERT/state.json");
    wait_for(&mut h, 10.0, "the message on disk", |_| {
        std::fs::read_to_string(&state)
            .unwrap()
            .contains("Dear all, hello")
    });
    // Quit, and start again.
    type_into(&mut h, "Message", "Dear all, goodbye");
    drop(h);
    let mut h = app(&s.config_path());
    alt_o(&mut h);
    h.run_steps(3);
    assert_eq!(body(&h).as_deref(), Some("Dear all, goodbye"));
    click(&mut h, "Keep to Send");
    assert_eq!(waiting(&h).len(), 1);
    assert_eq!(waiting(&h)[0].subject, "Half done");
    // In one write: never both to send and still being written.
    assert!(!std::fs::read_to_string(&state).unwrap().contains("draft"));
    alt_o(&mut h);
    alt_o(&mut h);
    assert_eq!(body(&h), None, "kept: no longer unfinished");

    // A change to a waiting reply is still a change to it.
    click(&mut h, "To Send  (1)");
    h.state_mut().windows.mail.as_mut().unwrap().step(0);
    h.run_steps(3);
    click(&mut h, "Edit Reply");
    type_into(&mut h, "Message", "Second thoughts");
    drop(h);
    let mut h = app(&s.config_path());
    alt_o(&mut h);
    h.run_steps(3);
    click(&mut h, "Keep to Send");
    assert_eq!(waiting(&h).len(), 1);
    assert_eq!(waiting(&h)[0].body, "Second thoughts");

    click(&mut h, "New Message");
    type_into(&mut h, "Message", "Never mind");
    click(&mut h, "Discard");
    alt_o(&mut h);
    alt_o(&mut h);
    assert_eq!(body(&h), None, "discarded");
    assert!(!std::fs::read_to_string(&state).unwrap().contains("draft"));
}

/// A Kermit packet with its one-character check.
fn kermit(seq: u8, kind: u8, data: &[u8]) -> Vec<u8> {
    let mut p = vec![data.len() as u8 + 3 + 32, seq + 32, kind];
    p.extend(data);
    let sum: u32 = p.iter().map(|&b| u32::from(b)).sum();
    p.push(((sum + ((sum & 0xC0) >> 6)) & 0x3F) as u8 + 32);
    p.insert(0, 1);
    p.push(b'\r');
    p
}

/// A board that refuses the reply packet over Kermit has none of the
/// replies: they still wait (XFER-16).
#[test]
fn replies_refused_over_kermit_still_wait() {
    use nightcarrier_transfer::Kind;
    let s = Scratch::new("mail-kermit");
    let board = FakeBoard::start(Behaviour::Answer(b"Ready.".to_vec()));
    let mut config = s.config();
    config.address_book = vec![board.entry("Test board", "ansi")];
    s.save(&config);
    let file = s.dir.join("VERT.QWK");
    std::fs::write(&file, packet()).unwrap();
    let mut h = app(&s.config_path());
    super::keys::call(&mut h, "Test board", "Ready.");
    h.state_mut().open_packet(&file);
    h.run_steps(3);
    click(&mut h, "Next Unread");
    click(&mut h, "Reply");
    click(&mut h, "Keep to Send");
    for refuse in [true, false] {
        board.clear();
        h.state_mut().upload_replies("VERT", Kind::KermitSend);
        // Answer each packet once: Y, and N in it for the file's details.
        let mut answered = 0;
        wait_for(&mut h, 20.0, "the end of the upload", |h| {
            let got = board.received();
            let packets: Vec<&[u8]> = got.split(|&b| b == 1).skip(1).collect();
            if let Some(p) = packets.get(answered)
                && p.last() == Some(&b'\r')
            {
                let (seq, kind) = (p[1] - 32, p[2]);
                let data: &[u8] = match kind {
                    // It takes file details, and nothing else special.
                    b'S' => b"~% @-#N1 (",
                    b'A' if refuse => b"N",
                    _ => b"",
                };
                board.send(&kermit(seq, b'Y', data));
                answered += 1;
            }
            h.state().transfer.is_none()
        });
        h.run_steps(3);
        assert!(answered >= 4, "{answered} packets");
        if refuse {
            assert_eq!(waiting(&h).len(), 1);
            assert!(h.state().status.contains("still waiting"));
        } else {
            assert!(waiting(&h).is_empty());
            assert_eq!(h.state().status, "1 reply sent to Vertrauen.");
        }
    }
}
