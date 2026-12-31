//! Board notes during a call: the address-book entry's own notes, to read
//! and add to while connected (Terminal → Board notes…).

use super::*;

impl App {
    /// The address-book entry of the current (or last) call.
    pub(super) fn call_entry_index(&self) -> Option<usize> {
        self.entry_index(self.last_entry.as_ref()?)
    }

    /// Where the entry a call was made from is now: by its address and
    /// port, since it may have been renamed or moved meanwhile. Of several
    /// for one board, the one most like it.
    pub(super) fn entry_index(&self, call: &Entry) -> Option<usize> {
        let unlike = |e: &Entry| {
            2 * usize::from(e.name != call.name) + usize::from(e.machine != call.machine)
        };
        self.config
            .address_book
            .iter()
            .enumerate()
            .filter(|(_, e)| e.address.eq_ignore_ascii_case(&call.address) && e.port == call.port)
            .min_by_key(|(_, e)| unlike(e))
            .map(|(i, _)| i)
    }

    /// The notes window, while open. Not modal, so the terminal keeps
    /// working beside it.
    pub(super) fn notes_window(&mut self, ctx: &egui::Context) {
        if !self.windows.show_notes {
            return;
        }
        let index = self.call_entry_index();
        let title = index.map_or("Board notes".to_string(), |i| {
            format!("Notes: {}", self.config.address_book[i].name)
        });
        let mut open = true;
        let mut lost_focus = false;
        egui::Window::new(title)
            .id(egui::Id::new("notes-window"))
            .open(&mut open)
            .collapsible(false)
            .default_width(360.0)
            .show(ctx, |ui| match index {
                Some(i) => {
                    let resp = crate::theme::named(
                        ui.add(
                            egui::TextEdit::multiline(&mut self.config.address_book[i].notes)
                                .hint_text("Your handle, login hints, doors worth trying…")
                                .desired_rows(8)
                                .desired_width(f32::INFINITY),
                        ),
                        "My notes",
                    );
                    if resp.changed() {
                        self.notes_dirty = true;
                    }
                    lost_focus = resp.lost_focus();
                    ui.weak("Kept with the board's address-book entry.");
                }
                None => {
                    ui.label(
                        "This board isn't in the address book. Add it there \
                         (Address Book > New) to keep notes on it.",
                    );
                }
            });
        let quitting = ctx.input(|i| i.viewport().close_requested());
        if !open {
            self.windows.show_notes = false;
        }
        if self.notes_dirty && (lost_focus || !open || quitting) {
            self.notes_dirty = false;
            self.save_config();
        }
    }
}
