//! Native file dialogs (xdg-desktop-portal via rfd) run on a background
//! thread so the UI — and any transfer in progress — keeps running.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
#[cfg(not(test))]
use std::thread;

use eframe::egui;
use nightcarrier_transfer::Kind;

/// Why a dialog was opened; decides what happens with the chosen path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Pick a file to upload with this protocol.
    Send(Kind),
    /// Pick the files for a batch upload (Multi-Punter or YMODEM).
    SendBatch(Kind),
    /// Save the last received file.
    SaveReceived,
    /// Load a SEQ (or any) file into the Buffer.
    LoadBuffer,
    /// Save the Buffer to a file.
    SaveBuffer,
    /// Add the entries in an address-book file (`.ncbook` or `.ccgbbs`).
    ImportEntry,
    /// Read a public BBS list (`syncterm.lst`) to import boards from.
    ImportList,
    /// Write address-book entries to a file.
    Export(ExportScope),
    /// Save the selected cells as a SEQ file.
    SaveSelection,
    /// Save the session as plain text (TERM-09).
    SaveSessionText,
    /// Save the screen as a PNG (EDIT-10).
    SavePng,
    /// Open a BBS art file (EDIT-11).
    OpenArt,
    /// Add a QWK mail packet to Offline Mail (MAIL-02).
    OpenPacket,
    /// Save the mail replies as a `.REP` file (MAIL-03).
    SaveRep,
    /// Choose a machine's font / character ROM (Settings).
    PickFont(&'static str),
    /// Choose the ZMODEM download folder (Settings).
    PickDownloadDir,
    /// Choose the session-log folder (Settings).
    PickLogDir,
    /// Choose where to save files the download folder couldn't take.
    SaveUnsaved,
    /// Choose the program a kind of download opens in (Settings).
    PickProgram(&'static str),
}

/// Which address-book entries an export writes (BOOK-10 / BOOK-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportScope {
    /// Entry `n`.
    Entry(usize),
    /// Every entry for this machine profile.
    Machine(&'static str),
    /// The whole address book.
    All,
}

/// A file-type filter: label and extensions (without dots).
pub type Filter = (&'static str, &'static [&'static str]);

pub const PNG_FILES: Filter = ("PNG images", &["png"]);
pub const QWK_FILES: Filter = ("QWK mail packets", &["qwk", "QWK"]);
pub const TEXT_FILES: Filter = ("Text files", &["txt"]);
pub const CCGBBS_FILES: Filter = ("CCGBBS files", &["ccgbbs"]);
pub const NCBOOK_FILES: Filter = ("NightCarrier address books", &["ncbook"]);
pub const BOOK_FILES: Filter = ("Address books and entries", &["ncbook", "ccgbbs"]);
pub const BBS_LISTS: Filter = ("SyncTERM BBS lists", &["lst"]);
pub const ROM_FILES: Filter = (
    "ROM and font files",
    &["bin", "rom", "img", "fnt", "psf", "psfu", "gz"],
);

fn dialog(title: &str, filters: &[Filter]) -> rfd::FileDialog {
    let mut d = rfd::FileDialog::new().set_title(title);
    for (label, exts) in filters {
        d = d.add_filter(*label, exts);
    }
    if !filters.is_empty() {
        d = d.add_filter("All files", &["*"]);
    }
    d
}

pub struct Pending {
    pub purpose: Purpose,
    rx: Receiver<Vec<PathBuf>>,
}

impl Pending {
    /// `None` while the dialog is open; then the chosen paths, empty if
    /// it was cancelled.
    pub fn poll(&self) -> Option<Vec<PathBuf>> {
        match self.rx.try_recv() {
            Ok(paths) => Some(paths),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Vec::new()),
        }
    }
}

fn spawn(
    ctx: &egui::Context,
    purpose: Purpose,
    run: impl FnOnce() -> Vec<PathBuf> + Send + 'static,
) -> Pending {
    let (tx, rx) = mpsc::channel();
    #[cfg(test)]
    {
        let _ = (run, ctx);
        tx.send(script::next()).ok();
    }
    #[cfg(not(test))]
    {
        let ctx = ctx.clone();
        thread::spawn(move || {
            tx.send(run()).ok();
            ctx.request_repaint();
        });
    }
    Pending { purpose, rx }
}

pub fn open_file(
    ctx: &egui::Context,
    purpose: Purpose,
    title: &str,
    filters: &[Filter],
) -> Pending {
    #[cfg(test)]
    script::record(title, None, filters);
    let (title, filters) = (title.to_string(), filters.to_vec());
    spawn(ctx, purpose, move || {
        dialog(&title, &filters).pick_file().into_iter().collect()
    })
}

pub fn open_files(ctx: &egui::Context, purpose: Purpose, title: &str) -> Pending {
    #[cfg(test)]
    script::record(title, None, &[]);
    let title = title.to_string();
    spawn(ctx, purpose, move || {
        dialog(&title, &[]).pick_files().unwrap_or_default()
    })
}

pub fn pick_folder(
    ctx: &egui::Context,
    purpose: Purpose,
    title: &str,
    start: Option<PathBuf>,
) -> Pending {
    #[cfg(test)]
    script::record(title, None, &[]);
    let title = title.to_string();
    spawn(ctx, purpose, move || {
        let mut d = rfd::FileDialog::new().set_title(title);
        if let Some(dir) = start {
            d = d.set_directory(dir);
        }
        d.pick_folder().into_iter().collect()
    })
}

pub fn save_file(
    ctx: &egui::Context,
    purpose: Purpose,
    title: &str,
    name: &str,
    filters: &[Filter],
) -> Pending {
    #[cfg(test)]
    script::record(title, Some(name), filters);
    let (title, name, filters) = (title.to_string(), name.to_string(), filters.to_vec());
    spawn(ctx, purpose, move || {
        dialog(&title, &filters)
            .set_file_name(name)
            .save_file()
            .into_iter()
            .collect()
    })
}

/// Tests answer the file dialogs themselves: no window opens, the answer
/// comes from [`script::answer`], and what the dialog would have shown is
/// kept for [`script::seen`].
#[cfg(test)]
pub mod script {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::PathBuf;

    /// What a dialog would have shown.
    #[derive(Clone, Debug)]
    pub struct Seen {
        pub title: String,
        /// The suggested file name, for a save dialog.
        pub name: Option<String>,
        /// The file-type filters' extensions, first filter first.
        pub extensions: Vec<Vec<String>>,
    }

    thread_local! {
        static ANSWERS: RefCell<VecDeque<Vec<PathBuf>>> = const { RefCell::new(VecDeque::new()) };
        static SEEN: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
    }

    /// The paths the next dialog picks (none: cancelled).
    pub fn answer(paths: Vec<PathBuf>) {
        ANSWERS.with(|a| a.borrow_mut().push_back(paths));
    }

    /// The dialogs opened so far on this thread.
    pub fn seen() -> Vec<Seen> {
        SEEN.with(|s| s.borrow().clone())
    }

    pub(super) fn record(title: &str, name: Option<&str>, filters: &[super::Filter]) {
        let extensions = filters
            .iter()
            .map(|(_, exts)| exts.iter().map(|e| e.to_string()).collect())
            .collect();
        SEEN.with(|s| {
            s.borrow_mut().push(Seen {
                title: title.into(),
                name: name.map(String::from),
                extensions,
            })
        });
    }

    pub(super) fn next() -> Vec<PathBuf> {
        ANSWERS
            .with(|a| a.borrow_mut().pop_front())
            .unwrap_or_default()
    }
}
