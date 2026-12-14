//! Offer the screen you hung up on as the board's preview (BOOK-19): once
//! per board, for an address-book entry with no preview yet, after a call
//! you ended yourself.

use super::*;

/// The shortest call worth offering a preview for: anything shorter is
/// a wrong number or a busy board.
pub(super) const MIN_CALL: Duration = Duration::from_secs(10);

/// The screen captured as the call ended, waiting for an answer.
pub(super) struct PreviewOffer {
    /// The board, by [`nightcarrier_book::board_key`]: found again by
    /// address and port, so editing or moving entries meanwhile is safe.
    pub key: String,
    pub name: String,
    /// The screen in the machine's own format, as Use screen stores it.
    pub native: Vec<u8>,
}

impl App {
    /// Called as you hang up: offer the screen if this call earns it.
    pub(super) fn offer_preview(&mut self) {
        let Some(s) = &self.session else { return };
        if s.since.is_none_or(|t| t.elapsed() < MIN_CALL) {
            return;
        }
        let Some(i) = self.call_entry_index() else {
            return;
        };
        let e = &self.config.address_book[i];
        let key = nightcarrier_book::board_key(&e.address, e.port);
        if !e.screenshot.is_empty()
            || e.machine != self.machine_id
            || self.config.preview_asked.contains(&key)
        {
            return;
        }
        let rows = self.screen.viewport_rows();
        let native = self.machine.export(&rows, ExportFormat::Native);
        if native.is_empty() {
            return;
        }
        self.windows.preview_offer = Some(PreviewOffer {
            key,
            name: e.name.clone(),
            native,
        });
    }

    /// Answer the offer: `use_it` stores the screen as the entry's
    /// preview. Either way the board isn't asked again.
    pub(super) fn answer_preview(&mut self, use_it: bool) {
        let Some(offer) = self.windows.preview_offer.take() else {
            return;
        };
        self.config.preview_asked.insert(offer.key.clone());
        let entry = self
            .config
            .address_book
            .iter_mut()
            .find(|e| nightcarrier_book::board_key(&e.address, e.port) == offer.key);
        if use_it && let Some(e) = entry {
            e.set_screenshot(&offer.native);
            self.preview = None;
            self.status = format!("Saved the screen as {}'s preview.", offer.name);
        }
        self.save_config();
    }

    pub(super) fn preview_offer_window(&mut self, ctx: &egui::Context) {
        let Some(offer) = &self.windows.preview_offer else {
            return;
        };
        let name = offer.name.clone();
        let mut answer = None;
        let mut open = true;
        egui::Window::new("Board preview")
            .id(egui::Id::new("preview-offer"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            // In a corner, clear of the screen it's asking about.
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-12.0, -40.0))
            .max_width(340.0)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Use this screen as {name}'s preview in the address book?"
                ));
                ui.weak("Asked once per board. Edit the entry to change it later.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if crate::theme::primary(ui, true, "Use it").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("No thanks").clicked() {
                        answer = Some(false);
                    }
                });
            });
        if let Some(a) = answer {
            self.answer_preview(a);
        } else if !open {
            self.answer_preview(false);
        }
    }
}
