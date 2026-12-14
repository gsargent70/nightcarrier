//! The questions a connection asks: trust the board's SSH host key or TLS
//! certificate (CONN-12), and the SSH login (CONN-06).

use super::*;
use crate::net::Question;
use tokio::sync::oneshot;

/// A question waiting for the user, with what they've typed so far.
pub(super) enum Prompt {
    HostKey {
        /// An SSH host key or a TLS certificate.
        kind: KeyKind,
        /// `host:port`, as the key is stored.
        board: String,
        key: String,
        /// The key trusted before, when it has changed.
        old: Option<String>,
        reply: oneshot::Sender<bool>,
    },
    Login {
        user: String,
        password: String,
        failed: bool,
        reply: oneshot::Sender<Option<(String, String)>>,
        /// The cursor has been put in the first empty field.
        focused: bool,
    },
}

/// What identifies the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyKind {
    Ssh,
    /// A TLS certificate no authority vouches for.
    Tls,
}

impl KeyKind {
    /// Where trusted keys of this kind are kept.
    fn trusted(self, config: &Config) -> &std::collections::BTreeMap<String, String> {
        match self {
            KeyKind::Ssh => &config.ssh_host_keys,
            KeyKind::Tls => &config.tls_certs,
        }
    }
}

/// What the host-key check decides without asking.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum KeyCheck {
    /// The trusted key: connect.
    Known,
    /// First connection: ask.
    New,
    /// Different from the trusted key: warn.
    Changed(String),
}

pub(super) fn check_key(config: &Config, kind: KeyKind, board: &str, key: &str) -> KeyCheck {
    match kind.trusted(config).get(board) {
        Some(k) if k == key => KeyCheck::Known,
        Some(k) => KeyCheck::Changed(k.clone()),
        None => KeyCheck::New,
    }
}

impl App {
    /// A question from the connection: answer it straight away when the
    /// answer is already known, else show it.
    pub(super) fn ask(&mut self, question: Question) {
        let board = self.session.as_ref().map_or(String::new(), |s| {
            nightcarrier_book::board_key(&s.address, s.port)
        });
        match question {
            Question::HostKey { key, reply } => self.ask_key(KeyKind::Ssh, board, key, reply),
            Question::Certificate { fingerprint, reply } => {
                self.ask_key(KeyKind::Tls, board, fingerprint, reply)
            }
            Question::Login {
                user,
                failed,
                reply,
            } => {
                self.windows.prompt = Some(Prompt::Login {
                    user,
                    password: String::new(),
                    failed,
                    reply,
                    focused: false,
                });
            }
        }
    }

    /// Connect when `key` is the one trusted for `board`, else ask.
    fn ask_key(&mut self, kind: KeyKind, board: String, key: String, reply: oneshot::Sender<bool>) {
        let old = match check_key(&self.config, kind, &board, &key) {
            KeyCheck::Known => {
                let _ = reply.send(true);
                return;
            }
            KeyCheck::New => None,
            KeyCheck::Changed(old) => Some(old),
        };
        self.windows.prompt = Some(Prompt::HostKey {
            kind,
            board,
            key,
            old,
            reply,
        });
    }

    /// Answer the host-key question; trusting remembers the key.
    pub(super) fn answer_host_key(&mut self, trust: bool) -> Result<(), String> {
        match self.windows.prompt.take() {
            Some(Prompt::HostKey {
                kind,
                board,
                key,
                reply,
                ..
            }) => {
                if trust {
                    match kind {
                        KeyKind::Ssh => self.config.ssh_host_keys.insert(board, key),
                        KeyKind::Tls => self.config.tls_certs.insert(board, key),
                    };
                    self.save_config();
                }
                let _ = reply.send(trust);
                if !trust {
                    // The user said no: hang up here, so the refusal isn't
                    // reported as a failed call.
                    self.disconnect(match kind {
                        KeyKind::Ssh => "Not connected: host key not trusted",
                        KeyKind::Tls => "Not connected: certificate not trusted",
                    });
                }
                Ok(())
            }
            other => {
                self.windows.prompt = other;
                Err("no host-key question".into())
            }
        }
    }

    /// Answer the login question (`None` cancels).
    pub(super) fn answer_login(&mut self, login: Option<(String, String)>) -> Result<(), String> {
        match self.windows.prompt.take() {
            Some(Prompt::Login { reply, .. }) => {
                let cancelled = login.is_none();
                let _ = reply.send(login);
                if cancelled {
                    // As for the host key: a cancel isn't a failed call.
                    self.disconnect("Login cancelled.");
                }
                Ok(())
            }
            other => {
                self.windows.prompt = other;
                Err("no login question".into())
            }
        }
    }

    pub(super) fn prompt_window(&mut self, ctx: &egui::Context) {
        let name = self
            .session
            .as_ref()
            .map_or(String::new(), |s| s.name.clone());
        let mut host_key_answer = None;
        let mut login_answer = None;
        let Some(prompt) = &mut self.windows.prompt else {
            return;
        };
        let title = match prompt {
            Prompt::HostKey {
                kind: KeyKind::Ssh,
                old: None,
                ..
            } => "New SSH host key",
            Prompt::HostKey {
                kind: KeyKind::Ssh, ..
            } => "SSH host key changed",
            Prompt::HostKey { old: None, .. } => "New TLS certificate",
            Prompt::HostKey { .. } => "TLS certificate changed",
            Prompt::Login { .. } => "SSH login",
        };
        egui::Window::new(title)
            .id(egui::Id::new("ssh-prompt"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                match prompt {
                    Prompt::HostKey {
                        kind,
                        board,
                        key,
                        old,
                        ..
                    } => {
                        match (&*old, *kind) {
                            (None, KeyKind::Ssh) => {
                                ui.label(format!(
                                    "This is the first SSH connection to {board}. \
                                     The board identifies itself with this key:"
                                ));
                            }
                            (None, KeyKind::Tls) => {
                                ui.label(format!(
                                    "{board} encrypts the line with a certificate no \
                                     authority vouches for. Most boards make their own, \
                                     so this is usual. It identifies itself with:"
                                ));
                            }
                            (Some(old), _) => {
                                let what = match kind {
                                    KeyKind::Ssh => "SSH key",
                                    KeyKind::Tls => "TLS certificate",
                                };
                                ui.colored_label(
                                    crate::theme::bad(ui.visuals()),
                                    format!(
                                        "The {what} of {board} has changed since you \
                                         trusted it. The board may have been reinstalled, \
                                         or someone may be intercepting the connection."
                                    ),
                                );
                                ui.label("Trusted before:");
                                ui.monospace(old.as_str());
                                ui.label("Now:");
                            }
                        }
                        ui.monospace(key.as_str());
                        ui.horizontal(|ui| {
                            if old.is_none() {
                                if ui.button("Trust and connect").clicked() {
                                    host_key_answer = Some(true);
                                }
                                if ui.button("Cancel").clicked() {
                                    host_key_answer = Some(false);
                                }
                            } else {
                                if ui.button("Don't connect").clicked() {
                                    host_key_answer = Some(false);
                                }
                                let label = match kind {
                                    KeyKind::Ssh => "Trust the new key",
                                    KeyKind::Tls => "Trust the new certificate",
                                };
                                if ui.button(label).clicked() {
                                    host_key_answer = Some(true);
                                }
                            }
                        });
                    }
                    Prompt::Login {
                        user,
                        password,
                        failed,
                        focused,
                        ..
                    } => {
                        ui.label(format!("Log in to {name} over SSH."));
                        if *failed {
                            ui.colored_label(
                                crate::theme::bad(ui.visuals()),
                                "That user name or password was refused.",
                            );
                        }
                        let mut submit = false;
                        egui::Grid::new("ssh-login").num_columns(2).show(ui, |ui| {
                            ui.label("User");
                            let user_field = crate::theme::named(
                                ui.add(egui::TextEdit::singleline(user).desired_width(220.0)),
                                "User",
                            );
                            ui.end_row();
                            ui.label("Password");
                            let pw = crate::theme::named(
                                ui.add(
                                    egui::TextEdit::singleline(password)
                                        .password(true)
                                        .desired_width(220.0),
                                ),
                                "Password",
                            );
                            submit =
                                pw.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            ui.end_row();
                            if !*focused {
                                *focused = true;
                                if user.is_empty() {
                                    user_field.request_focus();
                                } else {
                                    pw.request_focus();
                                }
                            }
                        });
                        ui.weak("The password is only used to log in; it isn't saved.");
                        ui.horizontal(|ui| {
                            if ui.button("Log in").clicked() || submit {
                                login_answer =
                                    Some(Some((user.trim().to_string(), std::mem::take(password))));
                            }
                            if ui.button("Cancel").clicked() {
                                login_answer = Some(None);
                            }
                        });
                    }
                }
            });
        if let Some(trust) = host_key_answer {
            let _ = self.answer_host_key(trust);
        }
        if let Some(login) = login_answer {
            let _ = self.answer_login(login);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_keys_are_checked_per_board() {
        let mut c = Config::default();
        let check_key = |c: &Config, b: &str, k: &str| check_key(c, KeyKind::Ssh, b, k);
        assert_eq!(check_key(&c, "h:22", "ssh-ed25519 SHA256:a"), KeyCheck::New);
        c.ssh_host_keys
            .insert("h:22".into(), "ssh-ed25519 SHA256:a".into());
        assert_eq!(
            check_key(&c, "h:22", "ssh-ed25519 SHA256:a"),
            KeyCheck::Known
        );
        assert_eq!(
            check_key(&c, "h:22", "ssh-rsa SHA256:b"),
            KeyCheck::Changed("ssh-ed25519 SHA256:a".into())
        );
        assert_eq!(
            check_key(&c, "h:2222", "ssh-ed25519 SHA256:a"),
            KeyCheck::New
        );
    }

    #[test]
    fn certificates_are_kept_apart_from_host_keys() {
        let mut c = Config::default();
        c.ssh_host_keys.insert("h:992".into(), "SHA256:a".into());
        assert_eq!(
            check_key(&c, KeyKind::Tls, "h:992", "SHA256:a"),
            KeyCheck::New
        );
        c.tls_certs.insert("h:992".into(), "SHA256:a".into());
        assert_eq!(
            check_key(&c, KeyKind::Tls, "h:992", "SHA256:a"),
            KeyCheck::Known
        );
        assert_eq!(
            check_key(&c, KeyKind::Tls, "h:992", "SHA256:b"),
            KeyCheck::Changed("SHA256:a".into())
        );
    }
}
