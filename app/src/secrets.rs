//! Auto-login passwords in the desktop's keyring (CONN-08): the Secret
//! Service (GNOME Keyring, KWallet, KeePassXC) on Linux, the Credential
//! Manager on Windows. Every call runs on its own thread, because the
//! desktop may ask the user to unlock the keyring first; the answer comes
//! back on a channel.

use std::sync::mpsc::{self, Receiver};

/// The keyring service name NightCarrier's passwords are kept under.
const SERVICE: &str = "NightCarrier";

/// What a finished keyring job says: the password read, or why it failed.
pub type Answer = Result<String, String>;

fn entry(account: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, account).map_err(|e| describe(&e))
}

fn describe(e: &keyring::Error) -> String {
    match e {
        keyring::Error::NoEntry => "no password is saved for it".into(),
        keyring::Error::NoDefaultStore | keyring::Error::NoStorageAccess(_) => {
            "the desktop keyring isn't available".into()
        }
        other => other.to_string(),
    }
}

fn spawn(
    ctx: &eframe::egui::Context,
    job: impl FnOnce() -> Answer + Send + 'static,
) -> Receiver<Answer> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        tx.send(job()).ok();
        ctx.request_repaint();
    });
    rx
}

/// Read the password for `account`.
pub fn get(ctx: &eframe::egui::Context, account: String) -> Receiver<Answer> {
    spawn(ctx, move || {
        entry(&account)?.get_password().map_err(|e| describe(&e))
    })
}

/// Save `password` for `account`.
pub fn set(ctx: &eframe::egui::Context, account: String, password: String) -> Receiver<Answer> {
    spawn(ctx, move || {
        entry(&account)?
            .set_password(&password)
            .map(|()| String::new())
            .map_err(|e| describe(&e))
    })
}

/// Forget the password for `account` (none saved is fine).
pub fn delete(ctx: &eframe::egui::Context, account: String) -> Receiver<Answer> {
    spawn(ctx, move || match entry(&account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(String::new()),
        Err(e) => Err(describe(&e)),
    })
}

/// Move a saved password from `from` to `to` (the entry's address or user
/// name changed).
///
/// With `keep`, another entry already logs in as `to`: a password it has
/// there stays.
pub fn rename(
    ctx: &eframe::egui::Context,
    from: String,
    to: String,
    keep: bool,
) -> Receiver<Answer> {
    spawn(ctx, move || {
        if copy_now(&from, &to, keep)? {
            let _ = entry(&from)?.delete_credential();
        }
        Ok(String::new())
    })
}

/// The same, leaving the one at `from` for another entry that uses it.
pub fn copy(ctx: &eframe::egui::Context, from: String, to: String, keep: bool) -> Receiver<Answer> {
    spawn(ctx, move || {
        copy_now(&from, &to, keep).map(|_| String::new())
    })
}

/// `false`: there's none at `from`.
fn copy_now(from: &str, to: &str, keep: bool) -> Result<bool, String> {
    if keep {
        match entry(to)?.get_password() {
            Ok(_) => return Ok(true),
            Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(describe(&e)),
        }
    }
    let password = match entry(from)?.get_password() {
        Ok(p) => p,
        Err(keyring::Error::NoEntry) => return Ok(false),
        Err(e) => return Err(describe(&e)),
    };
    entry(to)?
        .set_password(&password)
        .map_err(|e| describe(&e))?;
    Ok(true)
}
