//! Test-only control socket (cargo feature `test-control`).
//!
//! When `NIGHTCARRIER_CONTROL=/path/to/socket` is set, NightCarrier listens
//! on that UNIX socket for one-line commands, so automated tests can drive
//! transfers without synthesising keystrokes on the desktop.
//!
//! Commands (one per connection, reply is one line):
//! - `status`                       → status, counters, transfer state
//! - `screen`                       → viewport as text (rows joined by `|`)
//! - `recv xmodem|punter|multi|ymodem|ymodem-g|zmodem|kermit` → start a receive
//!   (batch protocols save their files to the download folder)
//! - `send xmodem|xmodem1k|punter|zmodem PATH` → start a send
//! - `send-multi PATH|PATH…` / `send-ymodem …` / `send-kermit …` → a
//!   Multi-Punter, YMODEM or Kermit batch; `saved` lists the
//!   files the last batch receive saved
//! - `save PATH`                    → write the last received file
//! - `type HEX…`                    → transmit bytes (as if typed)
//! - `paste TEXT`                   → Paste to BBS (`\n` = line break)
//! - `buffer` / `buffer-load PATH` / `buffer-save PATH`
//! - `book` / `import PATH` (`.ncbook` or `.ccgbbs`) / `export INDEX PATH` /
//!   `export-machine ID PATH` / `export-all PATH` (address book)
//! - `find TEXT` / `find-step older|newer` / `find-close` (the find bar;
//!   `find-step` replies with the selected match's row and column)
//! - `drop PATH` (as if a file were dropped on the window) / `drop-send
//!   xmodem|xmodem1k|punter|zmodem|cancel` (the protocol window's buttons)
//! - `mail PATH` (open a QWK packet in Offline Mail) / `mail-next` (its
//!   Next Unread button; replies with the message's subject) /
//!   `mail-reply [TEXT]` (Reply to the message shown; with TEXT, add it
//!   and Keep to Send) / `mail-view to-send|sent|to-you` (the list at the
//!   left; shows its first message)
//! - `window W H` (resize) / `window` (the size saved in the config) /
//!   `quit` (close the window, as the Quit menu item does)
//! - `log-sessions on|off [DIR]` / `bell [flash|off]`; `status` also
//!   reports bells rung, the session log, the find summary and a dropped
//!   file waiting for a protocol
//! - `show keys` (Help → Keyboard), `show palette` (View → Character
//!   Palette), `show session-text` (View → Session Text)
//! - `show settings` / `close settings`; `settings-machine ID` (pick the
//!   machine Settings shows); `font ID auto|builtin|PATH` (as if
//!   chosen in Settings; replies with the font state)
//! - `machine ID` (any id in `machines::AVAILABLE`: switch profile without connecting) / `feed PATH`
//!   (draw a file's bytes as if received) / `charset ID` (e.g. `pc` for an
//!   Amiga board drawn in CP437, as an address-book entry would set it)
//! - `show book` / `select INDEX` (open the address book, pick an entry)
//! - `book-new` / `book-edit INDEX` / `draft-set FIELD VALUE` / `draft-screen`
//!   / `draft-save` / `draft-cancel` / `draft` (address-book editor)
//! - `book-delete INDEX` / `book-move INDEX up|down` / `confirm delete` /
//!   `close book` (opens the same confirmation prompts the UI shows) /
//!   `answer Delete|Save|Discard|Cancel` (clicks a prompt button)
//! - `select range R0 G0 R1 G1` / `select word ROW COL` / `select screen` /
//!   `select none`; `selection text|petscii` reports what Copy would put on
//!   the clipboard (without touching it); `selection seq PATH` saves it

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui;

pub struct Request {
    pub command: String,
    pub reply: Sender<String>,
}

/// Start the listener if `NIGHTCARRIER_CONTROL` is set.
pub fn start(ctx: &egui::Context) -> Option<Receiver<Request>> {
    let path = std::env::var_os("NIGHTCARRIER_CONTROL")?;
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).ok()?;
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() {
                continue;
            }
            let (reply_tx, reply_rx) = mpsc::channel();
            let req = Request {
                command: line.trim().to_string(),
                reply: reply_tx,
            };
            if tx.send(req).is_err() {
                break;
            }
            ctx.request_repaint();
            let answer = reply_rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|_| "error: no reply".into());
            let mut s = &stream;
            let _ = writeln!(s, "{answer}");
        }
    });
    Some(rx)
}
