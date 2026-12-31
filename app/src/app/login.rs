//! Auto-login (CONN-05) with the password from the keyring (CONN-08),
//! macros on Alt+1 … Alt+0, and notification words (TERM-20).

use std::sync::mpsc::{Receiver, TryRecvError};

use nightcarrier_book::LoginStep;

use super::*;
use crate::{notify, secrets, watch};

/// Auto-login gives up when a prompt hasn't appeared after this long.
const LOGIN_PATIENCE: Duration = Duration::from_secs(120);
/// The same notification word notifies at most this often.
const WORD_QUIET: Duration = Duration::from_secs(30);
/// How many macros there are (Alt+1 … Alt+9, Alt+0).
pub(super) const MACROS: usize = 10;

enum Password {
    /// No step sends `{password}`.
    NotNeeded,
    Waiting(Receiver<secrets::Answer>),
    Ready(String),
    Failed,
}

/// A running auto-login.
pub(super) struct AutoLogin {
    steps: Vec<(Vec<u8>, String)>,
    /// The next step to do.
    next: usize,
    /// The next step's prompt has appeared.
    matched: bool,
    user: String,
    password: Password,
    since: Instant,
}

impl AutoLogin {
    /// The auto-login for `entry`, if it has steps.
    pub fn for_entry(entry: &Entry, ctx: &egui::Context) -> Option<AutoLogin> {
        if entry.login_steps.is_empty() {
            return None;
        }
        let needs_password = entry
            .login_steps
            .iter()
            .any(|s| s.send.contains("{password}"));
        let password = if !needs_password {
            Password::NotNeeded
        } else if entry.login_keyring {
            Password::Waiting(secrets::get(ctx, entry.keyring_account()))
        } else {
            Password::Failed
        };
        Some(AutoLogin {
            steps: entry
                .login_steps
                .iter()
                .map(|s| (watch::normalise(&s.wait), s.send.clone()))
                .collect(),
            next: 0,
            matched: false,
            user: entry.login_user.trim().to_string(),
            password,
            since: Instant::now(),
        })
    }

    fn done(&self) -> bool {
        self.next >= self.steps.len()
    }
}

/// `send` with `{user}` and `{password}` filled in; `None` when it needs a
/// password there isn't.
pub(super) fn expand(send: &str, user: &str, password: Option<&str>) -> Option<String> {
    if send.contains("{password}") && password.is_none() {
        return None;
    }
    Some(
        send.replace("{user}", user)
            .replace("{password}", password.unwrap_or("")),
    )
}

/// Steps typed as `wait => send` lines (for the control socket).
#[cfg(feature = "test-control")]
pub(super) fn parse_steps(text: &str) -> Vec<LoginStep> {
    text.split(";;")
        .filter_map(|s| s.split_once("=>"))
        .map(|(w, s)| LoginStep::new(w.trim(), &s.trim().replace("\\n", "\n")))
        .collect()
}

impl App {
    /// Text arrived from the board: check auto-login prompts and
    /// notification words.
    pub(super) fn watch_output(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let added = self.watcher.feed(bytes);
        let words: Vec<String> = self
            .config
            .notify_words
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect();
        for word in words {
            if self.watcher.found(&watch::normalise(&word), added) {
                self.word_seen(&word);
            }
        }
        // Last: a matched prompt clears the text so far.
        if let Some(login) = &mut self.login
            && !login.matched
            && let Some((wait, _)) = login.steps.get(login.next)
            && self.watcher.found(wait, added)
        {
            login.matched = true;
            self.watcher.clear();
        }
    }

    /// A notification word arrived.
    fn word_seen(&mut self, word: &str) {
        let now = Instant::now();
        if self
            .word_times
            .get(word)
            .is_some_and(|t| now.duration_since(*t) < WORD_QUIET)
        {
            return;
        }
        self.word_times.insert(word.to_string(), now);
        self.words_seen += 1;
        let board = self
            .session
            .as_ref()
            .map_or(String::new(), |s| s.name.clone());
        self.notify(
            format!("\"{word}\" on {board}"),
            format!("{board} sent \"{word}\"."),
        );
    }

    /// Notify, if NightCarrier is in the background.
    pub(super) fn notify(&mut self, summary: String, body: String) {
        self.notifications += 1;
        // Scripted test runs count notifications without showing them.
        if cfg!(feature = "test-control") && std::env::var_os("NIGHTCARRIER_CONTROL").is_some() {
            return;
        }
        if !self.ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            notify::show(summary, body);
        }
    }

    /// Do the auto-login's next step when its prompt has appeared (and
    /// the password, if it needs one, has come from the keyring). Called
    /// every frame.
    pub(super) fn step_login(&mut self) {
        let Some(login) = &mut self.login else { return };
        if let Password::Waiting(rx) = &login.password {
            match rx.try_recv() {
                Ok(Ok(p)) => login.password = Password::Ready(p),
                Ok(Err(e)) => {
                    self.status = format!("Auto-login: couldn't read the password ({e})");
                    login.password = Password::Failed;
                }
                Err(TryRecvError::Disconnected) => login.password = Password::Failed,
                Err(TryRecvError::Empty) => {}
            }
        }
        loop {
            let Some(login) = &mut self.login else { return };
            let Some((wait, send)) = login.steps.get(login.next) else {
                self.login = None;
                return;
            };
            if !(wait.is_empty() || login.matched) {
                break;
            }
            let needs_password = send.contains("{password}");
            let text = match &login.password {
                Password::Waiting(_) if needs_password => break,
                Password::Ready(p) => expand(send, &login.user, Some(p)),
                _ => expand(send, &login.user, None),
            };
            let Some(text) = text else {
                self.status =
                    "Auto-login stopped: no password saved for this entry (Edit > Auto-login)"
                        .into();
                self.login = None;
                return;
            };
            login.next += 1;
            login.matched = false;
            login.since = Instant::now();
            let last = login.done();
            let (bytes, _) = self.machine.encode_paste(&text);
            self.send(&bytes);
            if last {
                self.status = "Auto-login done.".into();
                self.login = None;
                return;
            }
        }
        let Some(login) = &self.login else { return };
        if login.since.elapsed() > LOGIN_PATIENCE {
            let wait = login.steps.get(login.next).map_or(String::new(), |(w, _)| {
                String::from_utf8_lossy(w).into_owned()
            });
            self.status = format!("Auto-login stopped: \"{wait}\" didn't appear");
            self.login = None;
        } else {
            self.ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// Type macro `n` (0 = Alt+1 … 9 = Alt+0).
    pub(super) fn run_macro(&mut self, n: usize) {
        let text = self.config.macros.get(n).cloned().unwrap_or_default();
        if text.is_empty() {
            self.status = format!(
                "Macro {} is empty (Terminal > Settings > Macros).",
                macro_key(n)
            );
        } else if self.can_paste() {
            self.start_paste(&text);
        }
    }

    /// Finished keyring saves and deletes: report failures.
    pub(super) fn poll_keyring(&mut self) {
        self.keyring_jobs.retain(|rx| match rx.try_recv() {
            Ok(Err(e)) => {
                self.status = format!("Keyring: {e}");
                false
            }
            Ok(Ok(_)) | Err(TryRecvError::Disconnected) => false,
            Err(TryRecvError::Empty) => true,
        });
    }

    /// Keep the keyring in step with an entry that was saved (`old` is the
    /// entry before, if it existed) or deleted (`new` is `None`). Called
    /// with the address book as it is after that: a password another entry
    /// still logs in with stays.
    pub(super) fn update_keyring(
        &mut self,
        old: Option<&Entry>,
        new: Option<&Entry>,
        password: &str,
    ) {
        let ctx = self.ctx.clone();
        let old_account = old.filter(|e| e.login_keyring).map(Entry::keyring_account);
        let new_account = new.filter(|e| e.login_keyring).map(Entry::keyring_account);
        let users = |account: &String| {
            let book = self.config.address_book.iter();
            book.filter(|e| e.login_keyring && e.keyring_account() == *account)
                .count()
        };
        let shared = old_account.as_ref().is_some_and(|a| users(a) > 0);
        // (The entry itself is one of them.)
        let taken = new_account.as_ref().is_some_and(|a| users(a) > 1);
        if let Some(to) = &new_account {
            if !password.is_empty() {
                self.keyring_jobs
                    .push(secrets::set(&ctx, to.clone(), password.to_string()));
            } else if let Some(from) = old_account.as_ref().filter(|f| *f != to) {
                self.keyring_jobs.push(if shared {
                    secrets::copy(&ctx, from.clone(), to.clone(), taken)
                } else {
                    secrets::rename(&ctx, from.clone(), to.clone(), taken)
                });
                return;
            }
        }
        if let Some(from) = old_account
            && !shared
            && new_account.as_ref() != Some(&from)
            && (new_account.is_none() || !password.is_empty())
        {
            self.keyring_jobs.push(secrets::delete(&ctx, from));
        }
    }
}

/// The key that types macro `n`: "Alt+1" … "Alt+0".
pub(super) fn macro_key(n: usize) -> String {
    format!("Alt+{}", (n + 1) % 10)
}

/// The macro a key stands for: 1 → 0 … 9 → 8, 0 → 9.
pub(super) fn macro_for_key(key: egui::Key) -> Option<usize> {
    use egui::Key::*;
    let keys = [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9, Num0];
    keys.iter().position(|k| *k == key)
}

/// The auto-login section of the entry editor. `password` is what was
/// typed in the password field (kept only until Save).
pub(super) fn login_editor(ui: &mut egui::Ui, entry: &mut Entry, password: &mut String) {
    egui::CollapsingHeader::new("Auto-login")
        .id_salt("entry-login")
        .default_open(!entry.login_steps.is_empty())
        .show(ui, |ui| {
            ui.weak(
                "Waits for each prompt and sends the reply. {user} and {password} are \
                 filled in; a line break is RETURN.",
            );
            egui::Grid::new("login-form")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("User");
                    crate::theme::named(
                        ui.add(
                            egui::TextEdit::singleline(&mut entry.login_user).desired_width(200.0),
                        ),
                        "Auto-login user",
                    );
                    ui.end_row();
                    ui.label("Password");
                    ui.vertical(|ui| {
                        crate::theme::named(
                            ui.add(
                                egui::TextEdit::singleline(password)
                                    .password(true)
                                    .hint_text(if entry.login_keyring {
                                        "saved; type to change"
                                    } else {
                                        ""
                                    })
                                    .desired_width(200.0),
                            ),
                            "Auto-login password",
                        );
                        ui.checkbox(&mut entry.login_keyring, "Keep it in the desktop keyring")
                            .on_hover_text(
                                "The password goes in the system keyring, never in \
                                 NightCarrier's settings or exported files",
                            );
                    });
                    ui.end_row();
                });
            let mut remove = None;
            egui::Grid::new("login-steps")
                .num_columns(3)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    if !entry.login_steps.is_empty() {
                        ui.strong("Wait for");
                        ui.strong("Then send");
                        ui.end_row();
                    }
                    for (i, step) in entry.login_steps.iter_mut().enumerate() {
                        crate::theme::named(
                            ui.add(
                                egui::TextEdit::singleline(&mut step.wait)
                                    .hint_text("(nothing: at once)")
                                    .desired_width(130.0),
                            ),
                            &format!("Step {}: wait for", i + 1),
                        );
                        crate::theme::named(
                            ui.add(
                                egui::TextEdit::multiline(&mut step.send)
                                    .desired_rows(1)
                                    .desired_width(150.0),
                            ),
                            &format!("Step {}: then send", i + 1),
                        );
                        if ui.button("Remove").clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if let Some(i) = remove {
                entry.login_steps.remove(i);
            }
            ui.horizontal(|ui| {
                if ui.button("Add step").clicked() {
                    entry.login_steps.push(LoginStep::default());
                }
                if entry.login_steps.is_empty()
                    && ui
                        .button("Name and password")
                        .on_hover_text("Wait for \"name\", send the user; wait for \"password\", send the password")
                        .clicked()
                {
                    entry.login_steps = LoginStep::defaults();
                }
            });
        });
}

/// The Macros section of Settings. Returns whether anything changed.
pub(super) fn macro_settings(ui: &mut egui::Ui, macros: &mut Vec<String>) -> bool {
    macros.resize(MACROS, String::new());
    let mut changed = false;
    for (n, text) in macros.iter_mut().enumerate() {
        ui.label(macro_key(n));
        let field = ui.add(
            egui::TextEdit::multiline(text)
                .desired_rows(1)
                .desired_width(280.0)
                .hint_text("text to type; a line break is RETURN"),
        );
        changed |= crate::theme::named(field, &format!("Macro {}", macro_key(n))).changed();
        ui.end_row();
    }
    // Don't keep ten empty strings in the settings file.
    if macros.iter().all(String::is_empty) {
        macros.clear();
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanding_replies() {
        assert_eq!(expand("{user}\n", "GREG", None).unwrap(), "GREG\n");
        assert_eq!(expand("{password}\n", "u", None), None);
        assert_eq!(expand("{password}\n", "u", Some("pw")).unwrap(), "pw\n");
        assert_eq!(expand("y", "u", None).unwrap(), "y");
    }

    #[test]
    fn macro_keys() {
        assert_eq!(macro_key(0), "Alt+1");
        assert_eq!(macro_key(9), "Alt+0");
        assert_eq!(macro_for_key(egui::Key::Num1), Some(0));
        assert_eq!(macro_for_key(egui::Key::Num0), Some(9));
        assert_eq!(macro_for_key(egui::Key::A), None);
    }
}
