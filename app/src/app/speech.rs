//! The screen reader (TERM-26). The terminal is drawn as pictures, so a
//! screen reader can't see its text by itself. Two AccessKit nodes give it
//! one:
//!
//! * **Terminal** (role Terminal): the screen's text as its value, for
//!   reading the whole screen with the screen reader's own keys.
//! * **Board says** (role Status, a polite live region): what's new on the
//!   screen. When the board stops sending for a moment, the rows that
//!   changed since the last time are put here, and AccessKit announces a
//!   live region whenever its name changes. **View → Read Screen Aloud**
//!   (Alt+L) puts the whole screen there.
//!
//! None of this runs unless a screen reader (or a test) has turned
//! AccessKit on.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, accesskit};
use nightcarrier_core::ExportFormat;

use super::App;

/// How long the board must be quiet before new text is read out, so a
/// screen arriving in pieces is read once.
const QUIET: Duration = Duration::from_millis(300);
/// The most read out at once; a flood keeps its newest lines.
const MAX_SPEECH: usize = 4000;

/// What the screen reader has been told.
#[derive(Default)]
pub(super) struct Speech {
    /// Each row's text when last looked at, by absolute row (rows dropped
    /// from the history plus the row's index).
    seen: HashMap<usize, String>,
    /// The absolute rows `seen` covers.
    seen_rows: std::ops::Range<usize>,
    /// The screen's text last frame, and when it last changed.
    last_text: String,
    changed_at: Option<Instant>,
    /// What the live node says now.
    pub(super) said: String,
}

/// The node ids (stable across frames).
fn terminal_id() -> egui::Id {
    egui::Id::new("nightcarrier-terminal-text")
}

fn speech_id() -> egui::Id {
    egui::Id::new("nightcarrier-board-says")
}

impl App {
    /// One row's text, without trailing spaces.
    fn row_text(&self, index: usize) -> String {
        let Some(row) = self.screen.row(index) else {
            return String::new();
        };
        let bytes = self
            .machine
            .export(std::slice::from_ref(row), ExportFormat::Text);
        String::from_utf8_lossy(&bytes).trim_end().to_string()
    }

    /// The screen's text, rows joined by newlines, blank rows at the end
    /// left out.
    pub(super) fn screen_text(&self) -> String {
        let rows: Vec<String> = self.screen.viewport().map(|r| self.row_text(r)).collect();
        let end = rows
            .iter()
            .rposition(|r| !r.is_empty())
            .map_or(0, |i| i + 1);
        rows[..end].join("\n")
    }

    /// Say `text` through the live node. The same words again get a
    /// different invisible ending, so they're still announced.
    fn say(&mut self, text: String) {
        let mut text = text;
        if text.chars().count() > MAX_SPEECH {
            let skip = text.chars().count() - MAX_SPEECH;
            text = text.chars().skip(skip).collect();
            // Start at a whole line.
            if let Some(nl) = text.find('\n') {
                text = text[nl + 1..].to_string();
            }
        }
        if text.trim_end_matches('\u{200B}') == self.speech.said.trim_end_matches('\u{200B}')
            && !self.speech.said.ends_with('\u{200B}')
        {
            text.push('\u{200B}');
        }
        self.speech.said = text;
    }

    /// View → Read Screen Aloud (Alt+L).
    pub(super) fn read_screen_aloud(&mut self) {
        let text = self.screen_text();
        self.say(if text.is_empty() {
            "The screen is empty.".to_string()
        } else {
            text
        });
    }

    /// The rows that changed since the last look (scrolled-off ones
    /// included), and remember the screen as it is now.
    fn new_text(&mut self) -> String {
        let dropped = self.screen.dropped() as usize;
        let view = self.screen.viewport();
        let first = dropped + view.start;
        let end = dropped + view.end;
        // A new screen (a call, a reset) starts counting again.
        if first < self.speech.seen_rows.start {
            self.speech.seen.clear();
            self.speech.seen_rows = first..first;
        }
        let mut lines = Vec::new();
        // The first look (a screen reader just started) reads at most the
        // screen, not the whole scrollback.
        let from = if self.speech.seen.is_empty() {
            first
        } else {
            self.speech.seen_rows.start.max(dropped)
        };
        for abs in from..end {
            let text = self.row_text(abs - dropped);
            if !text.is_empty() && self.speech.seen.get(&abs) != Some(&text) {
                lines.push(text);
            }
        }
        self.speech.seen = (first..end)
            .map(|abs| (abs, self.row_text(abs - dropped)))
            .collect();
        self.speech.seen_rows = first..end;
        lines.join("\n")
    }

    /// Every frame: the two nodes, and new text once the screen has been
    /// still for a moment (whatever changed it: the board, a file, a
    /// replay).
    pub(super) fn accessibility(&mut self, ctx: &egui::Context) {
        if ctx.accesskit_node_builder(terminal_id(), |_| ()).is_none() {
            return; // no screen reader
        }
        let value = self.screen_text();
        if value != self.speech.last_text {
            self.speech.last_text.clone_from(&value);
            self.speech.changed_at = Some(Instant::now());
        }
        if let Some(at) = self.speech.changed_at {
            let still = at.elapsed();
            if still >= QUIET && self.display_queue.is_empty() {
                self.speech.changed_at = None;
                let text = self.new_text();
                if !text.is_empty() {
                    self.say(text);
                }
            } else {
                ctx.request_repaint_after(QUIET.saturating_sub(still));
            }
        }
        let label = match &self.session {
            Some(s) => format!("Terminal, {} ({})", s.name, self.machine.name()),
            None => format!("Terminal ({})", self.machine.name()),
        };
        // The text as rows a screen reader can move through (AccessKit
        // text runs, the way egui gives its own labels), laid over the
        // drawn screen.
        let galley = ctx
            .layer_painter(egui::LayerId::background())
            .layout_no_wrap(
                value.clone(),
                egui::FontId::monospace(self.terminal_cell.y.max(1.0) * 0.8),
                egui::Color32::WHITE,
            );
        let row_height = galley
            .rows
            .first()
            .map_or(1.0, |r| r.rect().height().max(1.0));
        let over_screen = egui::emath::TSTransform::new(
            self.terminal_origin.to_vec2(),
            self.terminal_cell.y.max(1.0) / row_height,
        );
        egui::text_selection::accesskit_text::update_accesskit_for_text_widget(
            ctx,
            terminal_id(),
            None,
            accesskit::Role::Terminal,
            over_screen,
            &galley,
        );
        let said = self.speech.said.clone();
        ctx.accesskit_node_builder(terminal_id(), |node| {
            node.set_label(label);
            node.set_value(value);
            node.set_read_only();
        });
        ctx.accesskit_node_builder(speech_id(), |node| {
            node.set_role(accesskit::Role::Status);
            node.set_live(accesskit::Live::Polite);
            node.set_label(said);
        });
    }
}
