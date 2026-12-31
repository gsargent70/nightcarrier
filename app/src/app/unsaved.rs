//! Received files that couldn't be saved (XFER-15): the disk is full, say,
//! or the folder has gone. They're kept until they're saved somewhere or
//! thrown away.

use super::*;

/// How many of them the window names.
const SHOWN: usize = 6;

#[derive(Debug)]
pub(super) struct Unsaved {
    pub name: String,
    data: Vec<u8>,
}

impl App {
    /// `name` couldn't be saved in `dir`: keep it, and say so.
    pub(super) fn keep_unsaved(
        &mut self,
        dir: &std::path::Path,
        name: String,
        data: Vec<u8>,
        why: &std::io::Error,
    ) {
        self.save_error = Some(format!("{}: {why}", dir.join(&name).display()));
        self.unsaved.push(Unsaved { name, data });
    }

    /// Try to save them all in `dir`.
    pub(super) fn save_unsaved(&mut self, dir: &std::path::Path) {
        self.save_error = None;
        let mut saved = 0;
        for f in std::mem::take(&mut self.unsaved) {
            match downloads::save_unique(dir, &f.name, &f.data) {
                Ok(path) => {
                    self.saved_files.push(path);
                    saved += 1;
                }
                Err(e) => self.keep_unsaved(dir, f.name, f.data, &e),
            }
        }
        if saved > 0 && self.transfer.is_none() {
            self.open_with.offer();
        }
        self.status = match &self.save_error {
            Some(why) => format!("Could not save {why}"),
            None => format!(
                "Saved {saved} file{} in {}",
                if saved == 1 { "" } else { "s" },
                dir.display()
            ),
        };
    }

    /// Asks where they should go. Not while more may arrive, and the board
    /// still gets what's typed: a board can wait for an answer now.
    pub(super) fn unsaved_window(&mut self, ctx: &egui::Context) {
        if self.unsaved.is_empty() || self.transfer.is_some() {
            return;
        }
        let (mut again, mut elsewhere, mut discard) = (false, false, false);
        egui::Window::new("Files Not Saved")
            .id(egui::Id::new("unsaved-files"))
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label("These files arrived, but couldn't be saved:");
                for f in self.unsaved.iter().take(SHOWN) {
                    ui.add(
                        egui::Label::new(format!("• {} ({} bytes)", f.name, f.data.len()))
                            .truncate(),
                    );
                }
                if self.unsaved.len() > SHOWN {
                    ui.label(format!("… and {} more", self.unsaved.len() - SHOWN));
                }
                if let Some(why) = &self.save_error {
                    ui.add_space(4.0);
                    ui.weak(why);
                }
                ui.add_space(4.0);
                ui.label("They're kept only until you quit NightCarrier.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(self.dialog.is_none(), |ui| {
                        elsewhere = ui.button("Save In…").clicked();
                        again = ui
                            .button("Try Again")
                            .on_hover_text("In the download folder")
                            .clicked();
                        discard = ui
                            .button("Discard")
                            .on_hover_text("Throw these files away")
                            .clicked();
                    });
                });
            });
        if elsewhere {
            self.dialog = Some(dialogs::pick_folder(
                ctx,
                Purpose::SaveUnsaved,
                "Choose where to save the files",
                None,
            ));
        }
        if again {
            self.save_unsaved(&self.download_dir());
        }
        if discard {
            self.unsaved.clear();
            self.save_error = None;
            self.status = "Discarded the files that weren't saved.".into();
        }
    }
}
