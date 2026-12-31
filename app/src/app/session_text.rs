//! View → Session Text (TERM-09): the whole session, scrollback and
//! screen, as plain text in a window of its own beside the live screen,
//! to select, copy or save. The same text as Copy as text gives.
//!
//! Rows above the screen never change once they've scrolled off, so each
//! is turned into text once; only the screen's own rows are read again.
//! The window builds only the rows in view (a text box laid out all
//! 100,000 rows of a full scrollback on every frame, 140 ms each), and the
//! whole text is put together only to copy or save it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::*;
use nightcarrier_core::Row;

/// How often the text follows the board, at most: rebuilding a long
/// session's text on every byte would be wasted work.
const REFRESH: Duration = Duration::from_millis(250);

/// The open window and the text it shows.
pub(super) struct SessionText {
    /// Rows above the screen, as text lines; `history[0]` is the row
    /// `first` rows from the start of the session.
    history: VecDeque<String>,
    first: u64,
    /// Machine, character set and screen the lines were made with.
    made_for: String,
    /// The screen's rows, as text lines, without its empty bottom rows.
    screen: Vec<String>,
    refreshed: Option<Instant>,
}

impl SessionText {
    fn new() -> Self {
        SessionText {
            history: VecDeque::new(),
            first: 0,
            made_for: String::new(),
            screen: Vec::new(),
            refreshed: None,
        }
    }

    /// Bring the text up to date with `screen`.
    fn refresh(&mut self, screen: &Screen, machine: &dyn Machine, made_for: &str) {
        let line = |row: &Row| {
            let bytes = machine.export(std::slice::from_ref(row), ExportFormat::Text);
            let text = String::from_utf8_lossy(&bytes).into_owned();
            text.trim_end_matches('\n').to_string()
        };
        let dropped = screen.dropped();
        let top = screen.top();
        let screen_start = dropped + top as u64;
        // A new machine, or a screen that was reset or redrawn from the
        // start: begin again.
        if made_for != self.made_for || self.first + self.history.len() as u64 > screen_start {
            self.history.clear();
            self.first = dropped;
            self.made_for = made_for.to_string();
        }
        // Rows the scrollback let go of.
        while self.first < dropped && self.history.pop_front().is_some() {
            self.first += 1;
        }
        if self.history.is_empty() {
            self.first = dropped;
        }
        // Rows that scrolled off since last time.
        let have = self.first + self.history.len() as u64;
        for abs in have..screen_start {
            if let Some(row) = screen.row((abs - dropped) as usize) {
                self.history.push_back(line(row));
            }
        }
        self.screen = (top..screen.total_rows())
            .filter_map(|r| screen.row(r).map(line))
            .collect();
        while self.screen.last().is_some_and(|l| l.trim().is_empty()) {
            self.screen.pop();
        }
        self.refreshed = Some(Instant::now());
    }

    pub(super) fn len(&self) -> usize {
        self.history.len() + self.screen.len()
    }

    /// Line `i`, counting from the oldest.
    fn line(&self, i: usize) -> &str {
        match self.history.get(i) {
            Some(l) => l,
            None => &self.screen[i - self.history.len()],
        }
    }

    /// The whole text, a line ending after every line.
    pub(super) fn text(&self) -> String {
        let mut text = String::new();
        for l in self.history.iter().chain(&self.screen) {
            text.push_str(l);
            text.push('\n');
        }
        text
    }
}

impl App {
    /// What the text was made from: another machine, character set or
    /// screen means starting again.
    fn session_text_key(&self) -> String {
        format!("{}|{}|{}", self.machine_id, self.charset, self.screens)
    }

    pub(super) fn toggle_session_text(&mut self) {
        self.windows.session_text = match self.windows.session_text {
            Some(_) => None,
            None => Some(SessionText::new()),
        };
    }

    /// Save the session's text (from the window's Save button).
    pub(super) fn save_session_text(&mut self, path: &std::path::Path) {
        let made_for = self.session_text_key();
        let mut st = SessionText::new();
        st.refresh(&self.screen, self.machine.as_ref(), &made_for);
        let lines = st.len();
        self.status = match std::fs::write(path, st.text()) {
            Ok(()) => format!("Saved {lines} lines of session text to {}", path.display()),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    /// The Session Text window: its own window on the desktop where the
    /// system allows one, else a window inside NightCarrier's.
    pub(super) fn session_text_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.windows.session_text.take() else {
            return;
        };
        if st.refreshed.is_none_or(|t| t.elapsed() >= REFRESH) {
            let made_for = self.session_text_key();
            st.refresh(&self.screen, self.machine.as_ref(), &made_for);
        }
        ctx.request_repaint_after(REFRESH);
        let title = match &self.session {
            Some(s) => format!("Session Text: {}", s.name),
            None => "Session Text".to_string(),
        };
        let mut open = true;
        let mut save = false;
        let mut copy = false;
        let lines = st.len();
        let body = |ui: &mut egui::Ui, save: &mut bool, copy: &mut bool| {
            ui.horizontal(|ui| {
                if ui.button("Copy all").clicked() {
                    *copy = true;
                }
                if ui
                    .add_enabled(self.dialog.is_none(), egui::Button::new("Save as text…"))
                    .clicked()
                {
                    *save = true;
                }
                ui.weak(format!("{lines} lines"));
            });
            ui.separator();
            let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
            // No gap between rows: `show_rows` places them by this spacing.
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::both()
                .stick_to_bottom(true)
                .auto_shrink(false)
                .show_rows(ui, row_height, lines, |ui, rows| {
                    for i in rows {
                        ui.add(
                            egui::Label::new(egui::RichText::new(st.line(i)).monospace())
                                .extend()
                                .selectable(true),
                        );
                    }
                });
        };
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("session-text"),
            egui::ViewportBuilder::default()
                .with_title(format!("{title} – NightCarrier"))
                .with_app_id("nightcarrier")
                .with_inner_size([700.0, 600.0]),
            |ctx, class| {
                if class == egui::ViewportClass::Embedded {
                    egui::Window::new(&title)
                        .id(egui::Id::new("session-text-window"))
                        .open(&mut open)
                        .default_size([640.0, 480.0])
                        .show(ctx, |ui| body(ui, &mut save, &mut copy));
                } else {
                    egui::CentralPanel::default().show(ctx, |ui| body(ui, &mut save, &mut copy));
                    if ctx.input(|i| i.viewport().close_requested()) {
                        open = false;
                    }
                }
            },
        );
        if copy {
            ctx.copy_text(st.text());
            self.status = format!("Copied {lines} lines of session text.");
        }
        if open {
            self.windows.session_text = Some(st);
        }
        if save {
            self.open_dialog(ctx, Purpose::SaveSessionText);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(machine: &mut dyn Machine, screen: &mut Screen, from: usize, to: usize) {
        let text: String = (from..=to).map(|i| format!("Line {i}\r\n")).collect();
        machine.feed(text.as_bytes(), screen);
    }

    fn expect(from: usize, to: usize) -> String {
        (from..=to).map(|i| format!("Line {i}\n")).collect()
    }

    #[test]
    fn follows_resets_and_machine_changes() {
        let mut m = machines::new_machine("ansi");
        let mut screen = m.new_screen(false);
        let mut st = SessionText::new();
        feed(m.as_mut(), &mut screen, 1, 40);
        st.refresh(&screen, m.as_ref(), "ansi|");
        assert_eq!(st.text(), expect(1, 40));
        feed(m.as_mut(), &mut screen, 41, 45);
        st.refresh(&screen, m.as_ref(), "ansi|");
        assert_eq!(st.text(), expect(1, 45));
        // The screen begun again (a new call, or art opened): only what's
        // on it now.
        let mut screen = m.new_screen(false);
        feed(m.as_mut(), &mut screen, 100, 102);
        st.refresh(&screen, m.as_ref(), "ansi|");
        assert_eq!(st.text(), expect(100, 102));
        // Another machine: its rows made again with it.
        st.refresh(&screen, m.as_ref(), "ansi|cp850");
        assert_eq!(st.made_for, "ansi|cp850");
        assert_eq!(st.text(), expect(100, 102));
    }

    /// A cleared screen's empty rows aren't lines of the session.
    #[test]
    fn empty_rows_below_the_text_are_left_off() {
        let mut m = machines::new_machine("ansi");
        let mut screen = m.new_screen(false);
        let mut st = SessionText::new();
        feed(m.as_mut(), &mut screen, 1, 3);
        m.feed(b"\x1b[2J\x1b[HMain menu\r\n\x1b[10;1H", &mut screen);
        st.refresh(&screen, m.as_ref(), "ansi|");
        let text = st.text();
        assert!(text.ends_with("Main menu\n"), "{text:?}");
        assert!(text.starts_with("Line 1\n"), "{text:?}");
        // A Viewdata page is always 24 rows.
        let mut m = machines::new_machine("viewdata");
        let mut screen = m.new_screen(false);
        m.feed(b"\x0cWelcome\r\n", &mut screen);
        assert_eq!(screen.total_rows() - screen.top(), 24);
        let mut st = SessionText::new();
        st.refresh(&screen, m.as_ref(), "viewdata|");
        // (Its clear pushed the empty first page into the scrollback,
        // which keeps it as blank lines, as the terminal's history does.)
        assert!(st.text().ends_with("\nWelcome\n"), "{:?}", st.text());
    }

    /// At the scrollback's limit the oldest lines go, as they do from the
    /// scrollback; and a long session stays quick to follow.
    #[test]
    fn the_oldest_lines_go_at_the_limit() {
        let max = Screen::MAX_HISTORY;
        let mut m = machines::new_machine("ansi");
        let mut screen = m.new_screen(false);
        let mut st = SessionText::new();
        feed(m.as_mut(), &mut screen, 1, max);
        screen.end_batch();
        let t = Instant::now();
        st.refresh(&screen, m.as_ref(), "ansi|");
        let first = t.elapsed();
        // Past a drop step, so the scrollback lets go of its oldest rows
        // between two looks.
        let more = Screen::DROP_STEP + 500;
        feed(m.as_mut(), &mut screen, max + 1, max + more);
        screen.end_batch();
        assert!(screen.dropped() > 0, "nothing was dropped");
        let t = Instant::now();
        st.refresh(&screen, m.as_ref(), "ansi|");
        let next = t.elapsed();
        let kept = screen.total_rows();
        let last = max + more;
        let text = st.text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.last(), Some(&format!("Line {last}").as_str()));
        // Every row the scrollback still holds, oldest first, and no more
        // (the screen's empty bottom row is left off).
        assert_eq!(lines.len(), kept - 1, "rows kept {kept}");
        assert_eq!(lines[0], format!("Line {}", last - (kept - 2)));
        eprintln!(
            "first refresh {first:?}, next {next:?}, {} lines",
            lines.len()
        );
        assert!(next < Duration::from_millis(250), "{next:?}");
    }
}
