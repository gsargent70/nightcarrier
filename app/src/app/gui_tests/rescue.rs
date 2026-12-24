//! Starting with a settings file that can't be read whole (SET-21).

use std::path::PathBuf;

use egui_kittest::kittest::Queryable;
use nightcarrier_book::rescue::Trouble;
use nightcarrier_book::{Config, Entry};
use serde_json::{Value, json};

use super::support::*;

/// Settings with one board of the user's own, changed by `change`.
fn write(s: &Scratch, change: impl Fn(&mut Value)) -> String {
    let config = Config {
        address_book: vec![Entry::new("My Board", "mine.example", 6400)],
        ..s.config()
    };
    let mut v = serde_json::to_value(config).unwrap();
    change(&mut v);
    let text = v.to_string();
    std::fs::write(s.config_path(), &text).unwrap();
    text
}

/// The copies beside the settings file.
fn copies(s: &Scratch) -> Vec<PathBuf> {
    let mut found: Vec<_> = std::fs::read_dir(&s.dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("config-kept-"))
        .collect();
    found.sort();
    found
}

/// One value out of range used to replace the address book with the
/// starter one at the next save.
#[test]
fn a_bad_value_keeps_the_address_book() {
    let s = Scratch::new("rescue");
    let before = write(&s, |v| v["scale"] = json!(999));
    let mut h = app(&s.config_path());
    assert!(shows(&h, "• scale"));
    assert!(h.state().windows.blocks_typing());
    let kept = copies(&s);
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read_to_string(&kept[0]).unwrap(), before);
    h.get_by_label("Close").click();
    h.run_steps(3);
    assert!(h.state().windows.rescue.is_none());

    // Saved, and the next start has nothing to say.
    h.state_mut().config.theme = "light".into();
    h.state_mut().save_config();
    drop(h);
    let saved = Config::load(&s.config_path()).unwrap();
    assert_eq!(saved.address_book.len(), 1);
    assert_eq!(saved.address_book[0].name, "My Board");
    assert_eq!(saved.theme, "light");
    let h = app(&s.config_path());
    assert!(h.state().windows.rescue.is_none());
    assert_eq!(copies(&s), kept);
}

/// A file with a typing mistake starts the app with the starter book, and
/// the file is kept to be put right.
#[test]
fn a_file_with_a_typing_mistake_is_kept() {
    let s = Scratch::new("rescue-json");
    let text = write(&s, |_| {}).replacen(',', "", 1);
    std::fs::write(s.config_path(), &text).unwrap();
    let h = app(&s.config_path());
    let r = h.state().windows.rescue.as_ref().unwrap();
    assert!(matches!(&r.trouble, Trouble::Unreadable(why) if why.starts_with("Line 1, column ")));
    assert!(shows(&h, "Your settings couldn't be read"));
    assert_eq!(std::fs::read_to_string(&copies(&s)[0]).unwrap(), text);
    assert!(Config::load(&s.config_path()).is_ok());
}

/// When the file can't even be copied, nothing is saved over it.
#[test]
fn without_a_copy_nothing_is_saved() {
    let s = Scratch::new("rescue-nocopy");
    // A folder can't be read or copied as a file, on any system or user.
    std::fs::create_dir(s.config_path()).unwrap();
    let mut h = app(&s.config_path());
    assert!(h.state().windows.rescue.as_ref().unwrap().kept.is_err());
    assert!(h.state().config_path.is_none());
    h.state_mut().save_config();
    assert!(s.config_path().is_dir());
    assert!(copies(&s).is_empty());
}

#[test]
fn a_good_or_missing_file_says_nothing() {
    let s = Scratch::new("rescue-good");
    assert!(app(&s.config_path()).state().windows.rescue.is_none());
    write(&s, |_| {});
    assert!(app(&s.config_path()).state().windows.rescue.is_none());
    assert!(copies(&s).is_empty());
}

/// `nightcarrier host:port` for a board that may have been in the part of
/// the address book that was lost: it isn't called as a plain one.
#[test]
fn a_board_that_may_have_been_lost_is_not_called() {
    let s = Scratch::new("rescue-call");
    let board = FakeBoard::start(Behaviour::Answer(b"Ready.".to_vec()));
    let entry = board.entry("Mine", "ansi");
    let target = format!("{}:{}", entry.address, entry.port);
    let with = |tls: Value| {
        write(&s, |v| {
            v["addressBook"] = json!([entry]);
            v["addressBook"][0]["tls"] = tls.clone();
        })
    };
    with(json!("yes"));
    let mut h = app_given(&s.config_path(), &target);
    idle(&mut h, 0.5);
    assert_eq!(board.calls(), 0);
    let status = &h.state().status;
    assert!(
        status.starts_with(&format!("Not calling {target}")),
        "{status}"
    );
    drop(h);

    // With a protocol asked for, or the board still in the book, it is.
    with(json!("yes"));
    let mut h = app_given(&s.config_path(), &format!("telnet://{target}"));
    wait_for(&mut h, 3.0, "the call", |_| board.calls() == 1);
    drop(h);
    write(&s, |v| {
        v["addressBook"] = json!([entry]);
        v["scale"] = json!(999);
    });
    let mut h = app_given(&s.config_path(), &target);
    wait_for(&mut h, 3.0, "the call", |_| board.calls() == 2);
}
