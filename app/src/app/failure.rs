//! When a call doesn't get through: a notice that says why in plain
//! words, with Try again, the address book, or Close.

use super::*;

/// A connection that failed before it was made.
pub(super) struct Failure {
    pub entry: Entry,
    /// The connection's own reason, e.g. "Connection failed (refused)".
    pub why: String,
}

/// What went wrong and what to try, for someone who doesn't know what
/// "refused" means. `why` is the connection's message.
pub(super) fn explain(why: &str, host: &str, port: u16) -> String {
    let reason = why
        .strip_prefix("Connection failed (")
        .and_then(|r| r.strip_suffix(')'))
        .unwrap_or(why);
    match reason {
        "host name" => format!(
            "NightCarrier couldn't find {host}. Check the address for typing \
             mistakes, and that this computer is online."
        ),
        "refused" => format!(
            "{host} answered, but nothing is taking calls on port {port}. The \
             board may be down for now, or its port may have changed: check \
             the board's listing."
        ),
        "timeout" => format!(
            "{host} didn't answer. The board may be down, or a firewall may be \
             in the way. Try again later."
        ),
        "unreachable" => {
            format!("This computer couldn't reach {host}. Check your network connection.")
        }
        other => format!("The call to {host} didn't get through: {other}."),
    }
}

impl App {
    /// The notice, while there is one.
    pub(super) fn failure_window(&mut self, ctx: &egui::Context) {
        let Some(f) = &self.windows.failure else {
            return;
        };
        let (name, host, port) = (f.entry.name.clone(), f.entry.host(), f.entry.dial_port());
        let text = explain(&f.why, &host, port);
        let detail = format!("{} · {}", f.entry.target(), f.why);
        let mut action = None;
        let mut keep_trying = false;
        let mut open = true;
        egui::Window::new("Couldn't connect")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .max_width(420.0)
            .show(ctx, |ui| {
                ui.label(crate::theme::heading(format!("Couldn't connect to {name}")));
                ui.add_space(4.0);
                ui.label(text);
                ui.add_space(2.0);
                ui.weak(detail);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if crate::theme::primary(ui, true, "Try again").clicked() {
                        action = Some(true);
                    }
                    if ui
                        .button("Keep trying")
                        .on_hover_text("Call again and again until it answers (a dial queue)")
                        .clicked()
                    {
                        keep_trying = true;
                    }
                    if ui.button("Address Book…").clicked() {
                        action = Some(false);
                    }
                    if ui.button("Close").clicked() {
                        self.windows.failure = None;
                    }
                });
            });
        if !open {
            self.windows.failure = None;
        }
        if keep_trying && let Some(f) = self.windows.failure.take() {
            self.start_dial(ctx, vec![f.entry]);
        }
        match action {
            Some(true) => {
                if let Some(f) = self.windows.failure.take() {
                    self.connect(ctx, f.entry);
                }
            }
            Some(false) => {
                self.windows.failure = None;
                self.windows.show_book = true;
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::explain;

    #[test]
    fn failures_are_explained_in_plain_words() {
        let e = |why| explain(why, "bbs.example.org", 6400);
        assert!(e("Connection failed (host name)").contains("couldn't find bbs.example.org"));
        assert!(e("Connection failed (refused)").contains("port 6400"));
        assert!(e("Connection failed (timeout)").contains("didn't answer"));
        assert!(e("Connection failed (unreachable)").contains("network connection"));
        // SSH and anything else: the reason as given.
        assert_eq!(
            e("Connection failed (no matching key exchange)"),
            "The call to bbs.example.org didn't get through: no matching key exchange."
        );
        assert!(e("Host key rejected").ends_with("Host key rejected."));
    }
}
