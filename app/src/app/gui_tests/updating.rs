//! The update checker (SET-15) through the whole app, against a fake
//! GitHub and itch.io: the first-run question, Check Now, and the
//! automatic check, none of which may interrupt a call.

use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::keys::open_and_connect;
use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, idle, press, shows, shows_containing, wait_for,
};
use crate::app::App;
use crate::update::tests::fake_release;

/// Point the app at a fake release and start the update checker as a real
/// start-up would (tests skip it otherwise).
fn start(h: &mut Harness<'static, App>, github: Option<&str>, itch: Option<&str>) {
    let (gh, it) = fake_release(github, itch);
    h.state_mut().updates.github_url = gh;
    h.state_mut().updates.itch_url = it;
    let ctx = h.ctx.clone();
    h.state_mut().start_updates(&ctx);
    h.run_steps(2);
}

/// Settings where the first-run question was answered "Don't check" long
/// ago, so the last check is 0.
fn answered(name: &str) -> Scratch {
    let s = Scratch::new(name);
    let mut config = s.config();
    config.update_asked = true;
    s.save(&config);
    s
}

fn saved(s: &Scratch) -> nightcarrier_book::Config {
    nightcarrier_book::Config::load(&s.config_path()).unwrap()
}

/// The first run asks once, and the answer is kept: the question doesn't
/// come back, and it waited while a call was on.
#[test]
fn the_first_run_asks_once_but_never_during_a_call() {
    let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
    let s = Scratch::new("updask");
    let mut config = s.config();
    config.address_book = vec![board.entry("Board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    open_and_connect(&mut h, "Board");
    wait_for(&mut h, 5.0, "the call", |h| h.state().session.is_some());
    start(&mut h, None, None);
    idle(&mut h, 0.5);
    assert!(!shows(&h, "Check weekly"), "asked during a call");
    press(&mut h, Modifiers::ALT, Key::H);
    wait_for(&mut h, 5.0, "the hang-up", |h| h.state().session.is_none());
    h.run_steps(2);
    assert!(shows(&h, "Check weekly"), "asked after the call");
    click(&mut h, "Check weekly");
    h.run_steps(2);
    assert!(!shows(&h, "Check weekly"));
    let c = saved(&s);
    assert_eq!((c.update_cadence, c.update_asked), (3, true));
    // The week starts now, so nothing is checked yet.
    assert!(c.update_last_check > 0);
    assert!(!h.state().updates.checking());

    let mut h = app(&s.config_path());
    start(&mut h, None, None);
    assert!(!shows(&h, "Check weekly"), "asked again");
    assert!(!h.state().updates.checking(), "a week hasn't passed");

    // "Don't check" is kept too.
    let s = Scratch::new("updask2");
    let mut h = app(&s.config_path());
    start(&mut h, None, None);
    click(&mut h, "Don't check");
    let c = saved(&s);
    assert_eq!((c.update_cadence, c.update_asked), (0, true));
}

/// Help → Check for Updates… asks at once and says what it found: a new
/// version with its notes and the way to get it, or that this is the
/// newest. Skip This Version is saved.
#[test]
fn check_now_shows_a_new_version_or_says_none() {
    let s = answered("updnow");
    let mut h = app(&s.config_path());
    start(&mut h, Some("v99.0.0"), Some("98.0.0"));
    click(&mut h, "Help");
    click(&mut h, "Check for Updates…");
    wait_for(&mut h, 10.0, "the answer", |h| {
        !h.state().updates.checking() && h.state().updates.found.is_some()
    });
    h.run_steps(2);
    assert!(shows(&h, "NightCarrier 99.0.0 is out."));
    assert!(shows_containing(&h, "• Faster calls"), "the notes, as text");
    assert!(shows(&h, "Open Download Page"));
    assert!(saved(&s).update_last_check > 0);
    click(&mut h, "Skip This Version");
    assert_eq!(saved(&s).update_skip, "99.0.0");
    assert!(!h.state().updates.show, "Skip closes the window");

    // The newest already.
    let s = answered("updnow2");
    let mut h = app(&s.config_path());
    let this = format!("v{}", crate::update::VERSION);
    start(&mut h, Some(&this), None);
    click(&mut h, "Help");
    click(&mut h, "Check for Updates…");
    wait_for(&mut h, 10.0, "the answer", |h| {
        h.state().updates.found.is_some()
    });
    h.run_steps(2);
    assert!(shows(
        &h,
        &format!("You have the newest version ({}).", crate::update::VERSION)
    ));

    // Nothing answers.
    let s = answered("updnow3");
    let mut h = app(&s.config_path());
    start(&mut h, None, None);
    click(&mut h, "Help");
    click(&mut h, "Check for Updates…");
    wait_for(&mut h, 10.0, "the answer", |h| {
        h.state().updates.found.is_some()
    });
    h.run_steps(2);
    assert!(shows_containing(&h, "The check didn't work"));
    assert_eq!(
        saved(&s).update_last_check,
        0,
        "a failed check isn't counted"
    );
}

/// An automatic check opens the window only for a version that's newer
/// and not skipped, and only once no call is on.
#[test]
fn an_automatic_check_speaks_only_for_news_and_not_mid_call() {
    let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
    for (skip, offered) in [("", true), ("99.0.0", false)] {
        let s = Scratch::new("updauto");
        let mut config = s.config();
        config.update_asked = true;
        config.update_cadence = crate::update::Cadence::AtStart.code();
        config.update_skip = skip.into();
        config.address_book = vec![board.entry("Board", "ansi")];
        s.save(&config);
        let mut h = app(&s.config_path());
        open_and_connect(&mut h, "Board");
        wait_for(&mut h, 5.0, "the call", |h| h.state().session.is_some());
        start(&mut h, Some("v99.0.0"), None);
        assert!(!shows(&h, "Check weekly"), "asked though answered");
        wait_for(&mut h, 10.0, "the check", |h| !h.state().updates.checking());
        idle(&mut h, 0.3);
        assert!(!h.state().updates.show, "opened during the call");
        assert!(saved(&s).update_last_check > 0, "the check is counted");
        press(&mut h, Modifiers::ALT, Key::H);
        wait_for(&mut h, 5.0, "the hang-up", |h| h.state().session.is_none());
        h.run_steps(2);
        assert_eq!(h.state().updates.show, offered, "skip {skip:?}");
        assert_eq!(shows(&h, "NightCarrier 99.0.0 is out."), offered);
    }

    // Nothing newer: quiet.
    let s = Scratch::new("updauto2");
    let mut config = s.config();
    config.update_asked = true;
    config.update_cadence = crate::update::Cadence::AtStart.code();
    s.save(&config);
    let mut h = app(&s.config_path());
    let this = format!("v{}", crate::update::VERSION);
    start(&mut h, Some(&this), Some(crate::update::VERSION));
    wait_for(&mut h, 10.0, "the check", |h| !h.state().updates.checking());
    idle(&mut h, 0.3);
    assert!(!h.state().updates.show);
    assert!(h.state().updates.found.is_none(), "nothing to say");
}

/// Download and Install (SET-16) on a copy that can replace itself: off
/// during a call; then it downloads, checks the signature and stages the
/// files without touching the copy, and Restart Now asks to quit. A
/// release signed with another key is refused.
#[test]
fn download_and_install_stages_and_waits_for_the_call() {
    use crate::update::install::{self, Platform, tests as it};
    let (pk, sk) = it::test_key();
    let (_, other) = it::test_key();
    let board = FakeBoard::start(Behaviour::Answer(b"HELLO".to_vec()));
    for (signer, ok) in [(&sk, true), (&other, false)] {
        let name = Platform::Linux.asset("99.0.0");
        let pkg = it::linux_package("99.0.0", b"new program");
        let sig = it::sign(signer, &pkg, &format!("nightcarrier v99.0.0 {name}"));
        let base = crate::update::tests::serve_with(|base| {
            let files = [name.as_str(), &format!("{name}.minisig")];
            let json = crate::update::tests::github_json(base, "v99.0.0", &files);
            crate::update::tests::Routes::from([
                ("/latest".to_string(), (200, json.into_bytes())),
                (format!("/dl/{name}"), (200, pkg.clone())),
                (format!("/dl/{name}.minisig"), (200, sig.into_bytes())),
            ])
        });
        let root = it::installed_linux("guiinstall");
        let s = answered("updinst");
        let mut config = saved(&s);
        config.address_book = vec![board.entry("Board", "ansi")];
        s.save(&config);
        let mut h = app(&s.config_path());
        {
            let u = &mut h.state_mut().updates;
            u.github_url = format!("{base}/latest");
            u.itch_url = format!("{base}/none?c=");
            u.key = pk.clone();
            u.kind = crate::update::InstallKind::Package(install::Target {
                platform: Platform::Linux,
                path: root.clone(),
            });
        }
        open_and_connect(&mut h, "Board");
        wait_for(&mut h, 5.0, "the call", |h| h.state().session.is_some());
        click(&mut h, "Help");
        click(&mut h, "Check for Updates…");
        wait_for(&mut h, 10.0, "the answer", |h| {
            h.state().updates.found.is_some()
        });
        h.run_steps(2);
        assert!(shows(&h, "NightCarrier 99.0.0 is out."));
        // Not during the call.
        h.get_by_label("Download and Install").click();
        h.run_steps(2);
        assert!(!h.state().updates.downloading(), "downloading mid-call");
        assert!(h.state().updates.staged.is_none());
        press(&mut h, Modifiers::ALT, Key::H);
        wait_for(&mut h, 5.0, "the hang-up", |h| h.state().session.is_none());
        click(&mut h, "Download and Install");
        wait_for(&mut h, 10.0, "the download", |h| {
            h.state().updates.staged.is_some()
        });
        h.run_steps(2);
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        assert_eq!(read("bin/nightcarrier"), "old program", "swapped too soon");
        let staged = match h.state().updates.staged.clone().unwrap() {
            Ok(staged) => staged,
            Err(why) => {
                assert!(!ok, "{why}");
                assert!(shows_containing(&h, "The update didn't download"));
                assert!(shows_containing(&h, "signature doesn't match"));
                assert!(!root.join(".nightcarrier-update-new").exists());
                continue;
            }
        };
        assert!(ok, "a release signed with another key was staged");
        assert!(shows_containing(&h, "NightCarrier 99.0.0 is ready."));
        click(&mut h, "Restart Now");
        assert!(h.state().updates.restart);
        // What main() does once the window has closed.
        install::swap(&staged, &|a, b| std::fs::rename(a, b)).unwrap();
        assert_eq!(read("bin/nightcarrier"), "new program");
        assert_eq!(read("my-notes.txt"), "mine");
    }
}
