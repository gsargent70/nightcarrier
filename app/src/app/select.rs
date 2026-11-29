//! Mouse selection: copy as text / PETSCII, save as SEQ.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use nightcarrier_core::{NativeFormat, Selection};

use super::*;

/// What the user picked from the selection menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SelAction {
    CopyText,
    CopyPetscii,
    SaveSeq,
    SelectScreen,
    Clear,
}

impl App {
    /// The current non-empty selection.
    fn active_selection(&self) -> Option<Selection> {
        self.selection.filter(|s| !s.is_empty())
    }

    /// Selected text (UTF-8, machine's text export).
    pub(super) fn selection_text(&self) -> Option<String> {
        let rows = self.active_selection()?.extract(&self.screen);
        let text = self.machine.export(&rows, ExportFormat::Text);
        Some(
            String::from_utf8_lossy(&text)
                .trim_end_matches('\n')
                .to_string(),
        )
    }

    /// Selected cells as the machine's native byte stream (PETSCII).
    pub(super) fn selection_native(&self) -> Option<Vec<u8>> {
        let rows = self.active_selection()?.extract(&self.screen);
        Some(self.machine.export(&rows, ExportFormat::Native))
    }

    pub(super) fn selection_action(&mut self, ctx: &egui::Context, action: SelAction) {
        match action {
            SelAction::CopyText => match self.selection_text() {
                Some(text) => {
                    self.status = format!("Copied {} characters as text.", text.chars().count());
                    ctx.copy_text(text);
                }
                None => self.status = "Nothing selected.".into(),
            },
            SelAction::CopyPetscii => match self.selection_native() {
                Some(bytes) => {
                    self.status = format!(
                        "Copied {} {} bytes (base64).",
                        bytes.len(),
                        self.machine.native_format().name
                    );
                    ctx.copy_text(B64.encode(bytes));
                }
                None => self.status = "Nothing selected.".into(),
            },
            SelAction::SaveSeq => match self.selection_native() {
                Some(bytes) if self.dialog.is_none() => {
                    self.selection_seq = bytes;
                    let f = self.machine.native_format();
                    let filter: dialogs::Filter = (f.file_kind, f.extensions);
                    self.dialog = Some(dialogs::save_file(
                        ctx,
                        Purpose::SaveSelection,
                        &format!("Save selection as {}", f.file_kind),
                        &format!("selection.{}", f.extensions[0]),
                        Some(filter),
                    ));
                }
                Some(_) => {}
                None => self.status = "Nothing selected.".into(),
            },
            SelAction::SelectScreen => self.selection = Some(Selection::viewport(&self.screen)),
            SelAction::Clear => self.selection = None,
        }
    }

    pub(super) fn save_selection(&mut self, path: &std::path::Path) {
        self.status = match std::fs::write(path, &self.selection_seq) {
            Ok(()) => format!(
                "Saved {} bytes of selection to {}",
                self.selection_seq.len(),
                path.display()
            ),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }
}

/// Selection entries for the Edit menu and the terminal's context menu;
/// returns the chosen action.
pub(super) fn menu_items(
    ui: &mut egui::Ui,
    has: bool,
    dialog_free: bool,
    native: NativeFormat,
) -> Option<SelAction> {
    let mut action = None;
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, keys: &str, a| {
        if ui
            .add_enabled(enabled, egui::Button::new(label).shortcut_text(keys))
            .clicked()
        {
            action = Some(a);
            ui.close();
        }
    };
    item(ui, has, "Copy as text", "Alt+C", SelAction::CopyText);
    item(
        ui,
        has,
        &format!("Copy as {} (base64)", native.name),
        "",
        SelAction::CopyPetscii,
    );
    item(
        ui,
        has && dialog_free,
        &format!("Save selection as {}…", native.file_kind),
        "",
        SelAction::SaveSeq,
    );
    ui.separator();
    item(ui, true, "Select screen", "Alt+A", SelAction::SelectScreen);
    item(ui, has, "Clear selection", "", SelAction::Clear);
    action
}
