//! Starting with a settings file that has something wrong in it (SET-21):
//! what could be read is used, the file is kept beside it, and a window
//! says so.

use nightcarrier_book::rescue::{Trouble, keep_copy};

use super::*;

/// How many of the lost settings the window names.
const SHOWN: usize = 8;

/// What to tell the user about their settings file.
#[derive(Debug)]
pub(super) struct Rescue {
    pub trouble: Trouble,
    /// The settings file itself.
    path: PathBuf,
    /// Where the copy is, or why there is none.
    pub kept: Result<PathBuf, String>,
}

/// The settings at `path`, where to save them, and what was wrong. Without
/// a copy of a file that couldn't be read whole, there is nowhere to save:
/// the user's file is left alone.
pub(super) fn open(path: Option<PathBuf>) -> (Config, Option<PathBuf>, Option<Rescue>) {
    let Some(path) = path else {
        return (Config::default(), None, None);
    };
    let (config, trouble) = Config::open(&path);
    let Some(trouble) = trouble else {
        return (config, Some(path), None);
    };
    let kept = keep_copy(&path, unix_now()).map_err(|e| e.to_string());
    // Saved at once, so the next start has nothing to say.
    let save_to = kept.is_ok().then(|| path.clone());
    if let Some(p) = &save_to {
        // A failure shows at the next save, as any does.
        let _ = config.save(p);
    }
    let rescue = Rescue {
        trouble,
        path,
        kept,
    };
    (config, save_to, Some(rescue))
}

impl App {
    /// The notice, until it's closed.
    pub(super) fn rescue_window(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.windows.rescue else {
            return;
        };
        let file = r.path.file_name().unwrap_or_default().to_string_lossy();
        let mut open = true;
        let mut close = false;
        let mut folder = false;
        egui::Window::new("Settings file")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .max_width(460.0)
            .show(ctx, |ui| {
                match &r.trouble {
                    Trouble::Lost(names) => {
                        ui.label(crate::theme::heading("Some settings couldn't be read"));
                        ui.add_space(4.0);
                        ui.label(
                            "NightCarrier left these out, or put them back to normal. \
                             The rest of your settings and address book are as they were.",
                        );
                        ui.add_space(4.0);
                        // One line each; a cut one shows whole on hover.
                        for name in names.iter().take(SHOWN) {
                            ui.add(egui::Label::new(format!("• {name}")).truncate());
                        }
                        if names.len() > SHOWN {
                            ui.label(format!("… and {} more", names.len() - SHOWN));
                        }
                    }
                    Trouble::Unreadable(why) => {
                        ui.label(crate::theme::heading("Your settings couldn't be read"));
                        ui.add_space(4.0);
                        ui.label(
                            "NightCarrier started with its normal settings and the \
                             address book it comes with.",
                        );
                        ui.add_space(4.0);
                        ui.label(why);
                    }
                }
                ui.add_space(6.0);
                match &r.kept {
                    Ok(copy) => {
                        let copy = copy.file_name().unwrap_or_default().to_string_lossy();
                        ui.label(format!(
                            "Nothing is lost: your file was kept as {copy}. To use it \
                             again, close NightCarrier, put right what's wrong in it, \
                             and rename it to {file}."
                        ));
                    }
                    Err(why) => {
                        ui.label(format!(
                            "Your file couldn't be copied ({why}), so NightCarrier \
                             leaves it alone: changes you make now won't be saved."
                        ));
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    close = crate::theme::primary(ui, true, "Close").clicked();
                    folder = ui.button("Open Folder").clicked();
                });
            });
        if folder && let Some(dir) = r.path.parent().map(PathBuf::from) {
            self.open_folder(&dir);
        }
        if close || !open {
            self.windows.rescue = None;
        }
    }
}
