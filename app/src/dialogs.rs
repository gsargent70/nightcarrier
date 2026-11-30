//! Native file dialogs (xdg-desktop-portal via rfd) run on a background
//! thread so the UI — and any transfer in progress — keeps running.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use eframe::egui;
use nightcarrier_transfer::Kind;

/// Why a dialog was opened; decides what happens with the chosen path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Pick a file to upload with this protocol.
    Send(Kind),
    /// Save the last received file.
    SaveReceived,
    /// Load a SEQ (or any) file into the Buffer.
    LoadBuffer,
    /// Save the Buffer to a file.
    SaveBuffer,
    /// Add a `.ccgbbs` entry to the address book.
    ImportEntry,
    /// Read a public BBS list (`syncterm.lst`) to import boards from.
    ImportList,
    /// Write address-book entry `n` as a `.ccgbbs` file.
    ExportEntry(usize),
    /// Save the selected cells as a SEQ file.
    SaveSelection,
    /// Choose a machine's font / character ROM (Settings).
    PickFont(&'static str),
    /// Choose the ZMODEM download folder (Settings).
    PickDownloadDir,
}

/// A file-type filter: label and extensions (without dots).
pub type Filter = (&'static str, &'static [&'static str]);

pub const CCGBBS_FILES: Filter = ("CCGBBS files", &["ccgbbs"]);
pub const BBS_LISTS: Filter = ("SyncTERM BBS lists", &["lst"]);
pub const ROM_FILES: Filter = (
    "ROM and font files",
    &["bin", "rom", "fnt", "psf", "psfu", "gz"],
);

fn dialog(title: &str, filter: Option<Filter>) -> rfd::FileDialog {
    let mut d = rfd::FileDialog::new().set_title(title);
    if let Some((label, exts)) = filter {
        d = d.add_filter(label, exts).add_filter("All files", &["*"]);
    }
    d
}

pub struct Pending {
    pub purpose: Purpose,
    rx: Receiver<Option<PathBuf>>,
}

impl Pending {
    /// `None` while the dialog is open; `Some(None)` if it was cancelled.
    pub fn poll(&self) -> Option<Option<PathBuf>> {
        match self.rx.try_recv() {
            Ok(path) => Some(path),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

fn spawn(
    ctx: &egui::Context,
    purpose: Purpose,
    run: impl FnOnce() -> Option<PathBuf> + Send + 'static,
) -> Pending {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        tx.send(run()).ok();
        ctx.request_repaint();
    });
    Pending { purpose, rx }
}

pub fn open_file(
    ctx: &egui::Context,
    purpose: Purpose,
    title: &str,
    filter: Option<Filter>,
) -> Pending {
    let title = title.to_string();
    spawn(ctx, purpose, move || dialog(&title, filter).pick_file())
}

pub fn pick_folder(
    ctx: &egui::Context,
    purpose: Purpose,
    title: &str,
    start: Option<PathBuf>,
) -> Pending {
    let title = title.to_string();
    spawn(ctx, purpose, move || {
        let mut d = rfd::FileDialog::new().set_title(title);
        if let Some(dir) = start {
            d = d.set_directory(dir);
        }
        d.pick_folder()
    })
}

pub fn save_file(
    ctx: &egui::Context,
    purpose: Purpose,
    title: &str,
    name: &str,
    filter: Option<Filter>,
) -> Pending {
    let (title, name) = (title.to_string(), name.to_string());
    spawn(ctx, purpose, move || {
        dialog(&title, filter).set_file_name(name).save_file()
    })
}
