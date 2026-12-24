//! Drag a file onto the window to upload it (XFER-12).
//!
//! When the board is already waiting for a ZMODEM upload the file goes
//! straight away; otherwise a small window asks which protocol the board's
//! upload is using. winit 0.30 reports dropped files on Windows, macOS and
//! X11, but not on Wayland.

use super::*;

/// The upload protocols offered for a dropped file, in menu order.
pub(super) fn upload_kinds(punter: bool) -> Vec<Kind> {
    [
        Kind::XmodemSend,
        Kind::Xmodem1kSend,
        Kind::PunterSend,
        Kind::YmodemSend,
        Kind::ZmodemSend,
        Kind::KermitSend,
    ]
    .into_iter()
    .filter(|&k| kind_available(k, punter))
    .collect()
}

impl App {
    /// A file was dropped on the window.
    pub(super) fn file_dropped(&mut self, path: PathBuf) {
        if !self.is_connected() {
            self.status = "Connect to a board to upload a file.".into();
        } else if self.transfer.is_some() {
            self.status = "A transfer is already running.".into();
        } else if path.is_dir() {
            self.status = format!("{} is a folder; drop a file.", path.display());
        } else if std::mem::take(&mut self.zmodem_upload_wanted) {
            self.start_send(Kind::ZmodemSend, &path);
        } else {
            self.windows.dropped_file = Some(path);
        }
    }

    /// Upload the dropped file with `kind` (`None` cancels).
    pub(super) fn send_dropped(&mut self, kind: Option<Kind>) {
        let Some(path) = self.windows.dropped_file.take() else {
            return;
        };
        if let Some(kind) = kind {
            self.start_send(kind, &path);
        }
    }

    /// Files dropped this frame, and whether files are being dragged over
    /// the window.
    pub(super) fn poll_drops(&mut self, ctx: &egui::Context) {
        let (hovering, dropped): (bool, Vec<PathBuf>) = ctx.input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect(),
            )
        });
        self.drag_hover = hovering;
        // One upload at a time: the first file.
        if let Some(path) = dropped.into_iter().next() {
            self.file_dropped(path);
        }
    }

    /// "Upload with which protocol?" for a dropped file.
    pub(super) fn drop_window(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.windows.dropped_file else {
            return;
        };
        let name = path.file_name().map_or(path.display().to_string(), |n| {
            n.to_string_lossy().into_owned()
        });
        let kinds = upload_kinds(self.machine.punter_transfers());
        let mut answer = None;
        egui::Window::new("Upload file")
            .id(egui::Id::new("drop-upload"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!("Upload \"{name}\" with:"));
                ui.label(
                    egui::RichText::new(
                        "Start the upload on the board first, with the same protocol.",
                    )
                    .weak(),
                );
                ui.horizontal(|ui| {
                    for &k in &kinds {
                        if ui.button(protocol_name(k)).clicked() {
                            answer = Some(Some(k));
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        answer = Some(None);
                    }
                });
            });
        if let Some(kind) = answer {
            self.send_dropped(kind);
        }
    }
}

/// The protocol's name on its button.
pub(super) fn protocol_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Xmodem1kSend => "Xmodem-1k",
        Kind::PunterSend => "Punter",
        Kind::YmodemSend => "Ymodem",
        Kind::ZmodemSend => "Zmodem",
        Kind::KermitSend => "Kermit",
        _ => "Xmodem",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punter_only_for_machines_that_have_it() {
        assert_eq!(
            upload_kinds(true),
            [
                Kind::XmodemSend,
                Kind::Xmodem1kSend,
                Kind::PunterSend,
                Kind::YmodemSend,
                Kind::ZmodemSend,
                Kind::KermitSend
            ]
        );
        assert!(!upload_kinds(false).contains(&Kind::PunterSend));
    }
}
