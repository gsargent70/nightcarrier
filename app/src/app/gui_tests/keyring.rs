//! Auto-login with the desktop keyring, through the real Secret Service.
//!
//! Never against the user's own keyring: these tests run only inside
//! `tools/keyring-test/run.sh`, which starts a private session bus and a
//! throwaway GNOME Keyring in a scratch folder, and sets
//! `NIGHTCARRIER_TEST_PRIVATE_KEYRING`.

use eframe::egui;
use eframe::egui::{Key, Modifiers};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::keys::open_and_connect;
use super::support::{
    Behaviour, FakeBoard, Scratch, app, click, click_button, fill, idle, press, wait_for,
};
use crate::app::App;

/// Only inside the private keyring session.
fn private_keyring() -> bool {
    let private = std::env::var_os("NIGHTCARRIER_TEST_PRIVATE_KEYRING").is_some();
    if !private {
        eprintln!("not in tools/keyring-test/run.sh: skipped (never the real keyring)");
    }
    private
}

/// The text fields of the address book's window, in order.
fn book_inputs<'h>(h: &'h Harness<'static, App>) -> Vec<egui_kittest::Node<'h>> {
    fn walk<'h>(n: egui_kittest::Node<'h>, out: &mut Vec<egui_kittest::Node<'h>>) {
        for c in n.children() {
            let role = c.accesskit_node().role();
            if matches!(role, Role::TextInput | Role::PasswordInput) {
                out.push(c);
            } else {
                walk(c, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(
        h.get_by_role_and_label(Role::Window, "Address Book"),
        &mut out,
    );
    out
}

fn password_field<'h>(h: &'h Harness<'static, App>) -> egui_kittest::Node<'h> {
    book_inputs(h)
        .into_iter()
        .find(|n| n.accesskit_node().role() == Role::PasswordInput)
        .expect("the auto-login password field")
}

/// The auto-login user field: the text field just before the password.
fn user_field<'h>(h: &'h Harness<'static, App>) -> egui_kittest::Node<'h> {
    let inputs = book_inputs(h);
    let i = inputs
        .iter()
        .position(|n| n.accesskit_node().role() == Role::PasswordInput)
        .expect("the password field");
    inputs.into_iter().nth(i - 1).unwrap()
}

/// What the keyring holds for NightCarrier, read with libsecret's own
/// `secret-tool` (an independent client).
fn keyring_passwords() -> Vec<String> {
    let out = std::process::Command::new("secret-tool")
        .args(["search", "--all", "service", "NightCarrier"])
        .output()
        .expect("secret-tool (libsecret) installed?");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .chain(String::from_utf8_lossy(&out.stderr).lines())
        .filter_map(|l| l.strip_prefix("secret = ").map(String::from))
        .collect()
}

/// The board: asks for the name, then the password, and records both.
fn login_board() -> FakeBoard {
    FakeBoard::start(Behaviour::Answer(b"Welcome!\r\nEnter your name: ".to_vec()))
}

fn wait_login(h: &mut Harness<'static, App>, board: &FakeBoard, user: &str, password: &str) {
    let name = format!("{user}\r");
    wait_for(h, 10.0, "the user name at the board", |_| {
        String::from_utf8_lossy(&board.received()).contains(&name)
    });
    board.send(b"\r\nYour password: ");
    let pw = format!("{password}\r");
    wait_for(h, 10.0, "the password at the board", |_| {
        String::from_utf8_lossy(&board.received()).contains(&pw)
    });
}

/// Name and password, kept in the keyring: the call logs in by itself.
/// Renaming the user keeps the password (it moves); deleting the entry
/// removes it from the keyring.
#[test]
fn auto_login_with_the_keyring() {
    if !private_keyring() {
        return;
    }
    let s = Scratch::new("keyring");
    let board = login_board();
    let mut config = s.config();
    config.address_book = vec![board.entry("Login board", "ansi")];
    s.save(&config);
    let mut h = app(&s.config_path());
    press(&mut h, Modifiers::ALT, Key::D);
    click_button(&mut h, "Login board");
    h.get_all_by_label("Edit").last().unwrap().click();
    h.run_steps(3);
    click(&mut h, "Auto-login");
    click(&mut h, "Name and password");
    fill(&mut h, user_field, "NIGHTOWL");
    fill(&mut h, password_field, "s3cret pass");
    click(&mut h, "Keep it in the desktop keyring");
    click(&mut h, "Save");
    wait_for(&mut h, 10.0, "the keyring save", |_| {
        keyring_passwords() == ["s3cret pass"]
    });
    let saved = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    let text = std::fs::read_to_string(s.config_path()).unwrap();
    assert!(
        !text.contains("s3cret"),
        "the password is never in the settings"
    );
    assert!(saved.address_book[0].login_keyring);

    open_and_connect(&mut h, "Login board");
    wait_login(&mut h, &board, "NIGHTOWL", "s3cret pass");
    press(&mut h, Modifiers::ALT, Key::H);
    wait_for(&mut h, 3.0, "the hang-up", |h| h.state().session.is_none());

    // A new user name: the password moves with it.
    board.clear();
    press(&mut h, Modifiers::ALT, Key::D);
    click_button(&mut h, "Login board");
    h.get_all_by_label("Edit").last().unwrap().click();
    h.run_steps(3);
    fill(&mut h, user_field, "DAYOWL");
    click(&mut h, "Save");
    idle(&mut h, 1.0);
    open_and_connect(&mut h, "Login board");
    wait_login(&mut h, &board, "DAYOWL", "s3cret pass");
    press(&mut h, Modifiers::ALT, Key::H);
    wait_for(&mut h, 3.0, "the hang-up", |h| h.state().session.is_none());
    assert_eq!(keyring_passwords(), ["s3cret pass"], "one password, moved");

    // Delete the entry: the password goes too.
    press(&mut h, Modifiers::ALT, Key::D);
    click_button(&mut h, "Login board");
    h.get_all_by_label("Delete").last().unwrap().click();
    h.run_steps(3);
    // The confirmation's Delete button (the window comes last).
    h.get_all_by_label("Delete").last().unwrap().click();
    h.run_steps(3);
    assert!(h.state().config.address_book.is_empty());
    wait_for(&mut h, 10.0, "the keyring delete", |_| {
        keyring_passwords().is_empty()
    });
}

/// One board twice, with one login: deleting or changing one entry leaves
/// the password for the other.
#[test]
fn a_password_another_entry_uses_stays() {
    if !private_keyring() {
        return;
    }
    let s = Scratch::new("keyring-shared");
    let mut e = nightcarrier_book::Entry::new("As a C64", "127.0.0.1", 6400);
    e.login_user = "NIGHTOWL".into();
    e.login_keyring = true;
    let mut twin = e.clone();
    twin.name = "As a PC".into();
    let mut third = e.clone();
    third.name = "Third".into();
    let mut config = s.config();
    config.address_book = vec![e.clone(), twin, third];
    s.save(&config);
    let mut h = app(&s.config_path());
    let done = |h: &mut Harness<'static, App>| {
        wait_for(h, 10.0, "the keyring", |h| {
            h.state().keyring_jobs.is_empty()
        });
    };
    h.state_mut().update_keyring(None, Some(&e), "pw1");
    done(&mut h);
    assert_eq!(keyring_passwords(), ["pw1"]);
    h.state_mut().delete_entry(1);
    done(&mut h);
    assert_eq!(keyring_passwords(), ["pw1"], "the others still use it");

    // A new user name on one: a copy goes with it.
    let old = h.state().config.address_book[1].clone();
    h.state_mut().config.address_book[1].login_user = "DAYOWL".into();
    let new = h.state().config.address_book[1].clone();
    h.state_mut().update_keyring(Some(&old), Some(&new), "");
    done(&mut h);
    assert_eq!(keyring_passwords(), ["pw1", "pw1"]);
    // The last one to use each takes it along.
    h.state_mut().delete_entry(1);
    h.state_mut().delete_entry(0);
    done(&mut h);
    assert!(keyring_passwords().is_empty());
}

/// An entry changed to the user name another entry logs in with takes on
/// that one's password, and never puts its own over it.
#[test]
fn moving_onto_another_entrys_login_keeps_its_password() {
    if !private_keyring() {
        return;
    }
    let s = Scratch::new("keyring-taken");
    let entry = |name: &str, user: &str| {
        let mut e = nightcarrier_book::Entry::new(name, "127.0.0.1", 6400);
        e.login_user = user.into();
        e.login_keyring = true;
        e
    };
    let mut config = s.config();
    config.address_book = vec![entry("One", "NIGHTOWL"), entry("Two", "DAYOWL")];
    s.save(&config);
    let mut h = app(&s.config_path());
    let done = |h: &mut Harness<'static, App>| {
        wait_for(h, 10.0, "the keyring", |h| {
            h.state().keyring_jobs.is_empty()
        });
    };
    for (i, password) in [(0, "night"), (1, "day")] {
        let e = h.state().config.address_book[i].clone();
        h.state_mut().update_keyring(None, Some(&e), password);
    }
    done(&mut h);
    let rename = |h: &mut Harness<'static, App>, i: usize, user: &str| {
        let old = h.state().config.address_book[i].clone();
        h.state_mut().config.address_book[i].login_user = user.into();
        let new = h.state().config.address_book[i].clone();
        h.state_mut().update_keyring(Some(&old), Some(&new), "");
        done(h);
    };
    rename(&mut h, 0, "DAYOWL");
    assert_eq!(keyring_passwords(), ["day"]);
    // Where the other entry has none saved yet, it's still taken along.
    rename(&mut h, 1, "MOTH");
    h.state_mut().config.address_book[1].login_user = "BAT".into();
    let bat = h.state().config.address_book[1].clone();
    assert_eq!(keyring_passwords(), ["day", "day"]);
    rename(&mut h, 0, "BAT");
    assert_eq!(keyring_passwords(), ["day", "day"]);
    h.state_mut().config.address_book.clear();
    let mut moth = bat.clone();
    moth.login_user = "MOTH".into();
    for e in [bat, moth] {
        h.state_mut().update_keyring(Some(&e), None, "");
    }
    done(&mut h);
    assert!(keyring_passwords().is_empty());
}
