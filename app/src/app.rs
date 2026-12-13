//! Main window: session handling, menus, address book and terminal view.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Sense, TextureHandle, Vec2, vec2};
use nightcarrier_book::{Config, Entry, Protocol};
use nightcarrier_core::{ExportFormat, Key, KeyEvent, Machine, Mods, Screen};
use nightcarrier_transfer::{Kind, Status, Transfer, multi, punter};

use crate::dialogs::{self, ExportScope, Pending, Purpose};
use crate::downloads::{self, Autostart, Detector};
use crate::keys;
use crate::machines;
use crate::net::{Connection, NetEvent};
use crate::paste::Paste;
use crate::probe::Probe;
use crate::render::{self, Renderer};
use crate::session_log::SessionLog;
use crate::watch::Watcher;
use failure::Failure;

mod book;
mod control;
mod dial;
mod drop;
mod failure;
mod files;
mod find;
#[cfg(test)]
mod gui_tests;
mod import;
mod login;
mod menus;
mod notes;
mod select;
mod settings;
mod ssh_prompt;
mod transfer;
mod updates;
use book::{Confirm, EditState, Preview};
use nightcarrier_core::{Point, Selection};
use select::SelAction;

/// After a cancelled or failed transfer (and after any Punter transfer),
/// discard input this long so leftover protocol bytes don't spill onto the
/// terminal as garbage.
const DRAIN_AFTER_ABORT: Duration = Duration::from_secs(2);

/// Replay speed: about 2400 baud.
const REPLAY_CPS: f64 = 240.0;

struct Session {
    conn: Connection,
    name: String,
    /// The board's address and port, to note when it was last called.
    address: String,
    port: u16,
    /// An SSH session (Telnet is never layered on SSH).
    ssh: bool,
    echo: bool,
    connected: bool,
    /// Telnet codec when the entry asks for Telnet; `None` = raw bytes.
    telnet: Option<nightcarrier_telnet::Telnet>,
}

impl Session {
    /// Send application data: Telnet-escaped when Telnet is on.
    fn wire(&mut self, data: &[u8]) -> std::io::Result<()> {
        match &self.telnet {
            Some(t) => self.conn.send(&t.encode(data)),
            None => self.conn.send(data),
        }
    }

    /// Short description of the line for the status bar.
    fn line_mode(&self) -> String {
        match &self.telnet {
            None if self.ssh => "ssh".into(),
            None => "raw".into(),
            Some(t) => format!(
                "telnet{}",
                if t.server_binary() && t.client_binary() {
                    " 8-bit"
                } else {
                    ""
                }
            ),
        }
    }
}

struct Replay {
    data: Vec<u8>,
    pos: usize,
    started: Instant,
}

pub struct App {
    config: Config,
    config_path: Option<PathBuf>,
    machine_id: String,
    /// The current machine's character set ("" = its default).
    charset: String,
    machine: Box<dyn Machine>,
    font_info: machines::FontInfo,
    textures: HashMap<String, TextureHandle>,
    screen: Screen,
    /// Every byte received this session ("Active").
    active: Vec<u8>,
    /// Secondary capture ("Buffer").
    buffer: Vec<u8>,
    session: Option<Session>,
    replay: Option<Replay>,
    status: String,
    /// File transfer in progress; while set, socket input goes to it.
    transfer: Option<Transfer>,
    /// Last received file, kept until saved.
    received: Option<Vec<u8>>,
    /// Suggested name for saving it (extension from the Punter file type).
    received_name: &'static str,
    /// Spots a BBS starting a ZMODEM transfer.
    zmodem_detect: Detector,
    /// Spots a Multi-Punter header in screen output.
    punter_spot: multi::HeaderParser,
    /// The BBS is waiting for a ZMODEM upload: ask for a file.
    zmodem_upload_wanted: bool,
    /// ZMODEM downloads saved during the current transfer, and the last
    /// save error.
    saved_files: Vec<PathBuf>,
    save_error: Option<String>,
    dialog: Option<Pending>,
    #[cfg(feature = "test-control")]
    control: Option<std::sync::mpsc::Receiver<crate::control::Request>>,
    /// Discard socket input until this instant (see [`DRAIN_AFTER_ABORT`]).
    drain_until: Option<Instant>,
    rx: u64,
    tx: u64,
    prev_mods: egui::Modifiers,
    /// Calls started (for the whole-app tests).
    #[cfg(test)]
    calls_made: u32,
    // address-book window
    show_book: bool,
    /// Which address-book boards answer (BOOK-12).
    probe: Probe,
    /// For repaints requested from background threads.
    ctx: egui::Context,
    selected: usize,
    manual_host: String,
    manual_port: String,
    manual_protocol: Protocol,
    /// SSH user name for quick connect (empty: ask).
    manual_user: String,
    /// A question from an SSH connection, waiting for the user.
    prompt: Option<ssh_prompt::Prompt>,
    manual_machine: String,
    manual_charset: String,
    /// Address-book list filter.
    book_filter: String,
    preview: Option<Preview>,
    /// Address-book entry being edited.
    edit: Option<EditState>,
    /// A BBS list being imported (BOOK-13).
    import: Option<import::ImportList>,
    /// Pending yes/no question in the address book.
    confirm: Option<Confirm>,
    /// Mouse selection over the terminal (absolute rows).
    selection: Option<Selection>,
    /// `screen.dropped()` when last checked, to move the selection with the
    /// rows when old history is dropped.
    screen_dropped: u64,
    /// Bytes waiting for the "Save selection as SEQ" dialog.
    selection_seq: Vec<u8>,
    show_about: bool,
    /// The update checker (SET-15).
    updates: updates::Updates,
    show_settings: bool,
    /// The machine Settings shows, if one other than the current was picked.
    settings_machine: Option<&'static str>,
    show_keys: bool,
    /// The theme last applied, to apply changes only once.
    applied_theme: Option<egui::Theme>,
    /// The text size last applied (with the brand colours).
    applied_text_size: Option<u16>,
    /// The last connection that failed before it was made, to explain
    /// and offer another try.
    failure: Option<Failure>,
    /// The entry of the latest connection, for Try again.
    last_entry: Option<Entry>,
    /// Boards being called in turn until one answers.
    dial: Option<dial::DialQueue>,
    /// The dial queue's setup window, while open.
    dial_setup: Option<dial::DialSetup>,
    /// The board-notes window is open, and its notes have unsaved changes.
    show_notes: bool,
    notes_dirty: bool,
    /// Show "F11 leaves full screen" until then.
    fullscreen_hint: Option<Instant>,
    /// Why the last font file chosen in Settings was refused, per machine.
    font_errors: HashMap<String, String>,
    /// Fonts of machines that aren't loaded, for the Settings window.
    font_cache: HashMap<String, machines::FontInfo>,
    /// Text being pasted to the BBS.
    paste: Option<Paste>,
    /// Set when we asked egui for the clipboard; the `Event::Paste` that
    /// answers it is a paste, while one from Ctrl+V is the C=+V key.
    paste_requested: Option<Instant>,
    /// When the window's size or maximised state last changed; saved once
    /// it has settled (TERM-13).
    window_changed: Option<Instant>,
    /// Last typing or screen output; the cursor blinks from here, starting
    /// visible (TERM-11).
    cursor_activity: Instant,
    /// Whether the last frame drew the cursor (for the whole-app tests).
    #[cfg(test)]
    cursor_drawn: bool,
    /// The screen flashes for the bell until then (TERM-12).
    bell_flash_until: Option<Instant>,
    /// Bells rung this run (for the control socket).
    bells: u64,
    /// The find bar, when open (EDIT-09).
    find: Option<find::Find>,
    /// Scroll the terminal to show this absolute row on the next frame.
    scroll_to_row: Option<usize>,
    /// A file dropped on the window, waiting for a protocol (XFER-12).
    dropped_file: Option<PathBuf>,
    /// Files are being dragged over the window.
    drag_hover: bool,
    /// This session's log, when logging is on (EDIT-08).
    log: Option<SessionLog>,
    /// The art file shown and its SAUCE details (EDIT-11).
    art_info: Option<(String, crate::art::Sauce)>,
    /// Received text waiting to be shown at the modem speed (TERM-17).
    display_queue: std::collections::VecDeque<u8>,
    /// When the queue last released text, and the fraction of a byte owed.
    display_last: Instant,
    display_credit: f64,
    /// This session's auto-login, while it runs (CONN-05).
    login: Option<login::AutoLogin>,
    /// Recent board output, for prompts and notification words.
    watcher: Watcher,
    /// When each notification word last notified.
    word_times: HashMap<String, Instant>,
    /// Notification words seen, and notifications made (control socket).
    words_seen: u64,
    notifications: u64,
    /// Keyring saves and deletes still running (CONN-08).
    keyring_jobs: Vec<std::sync::mpsc::Receiver<crate::secrets::Answer>>,
}

/// How long the cursor stays on, then off, while blinking.
const CURSOR_BLINK: Duration = Duration::from_millis(400);
/// How long the screen flashes for the bell.
const BELL_FLASH: Duration = Duration::from_millis(150);
/// The window size is saved once it has been still this long.
const WINDOW_SETTLE: Duration = Duration::from_secs(1);
/// How long the "F11 leaves full screen" reminder stays up.
const FULLSCREEN_HINT: Duration = Duration::from_secs(4);

const BANNER: &[u8] = b"\x0e\x9b\x12                                        \x92\
\x05  nIGHTcARRIER\x9b  -  \x9frETRO\x9b bbs TERMINAL\r\
\x12\x9b                                        \x92\r\
\x9e  aLT+d\x05   aDDRESS bOOK: PICK A BOARD\r\
\x9e  aLT+h\x05   hANG UP\r\
\x9e  hELP\x05    kEYS AND THE MANUAL\r\r\
  \x90\x12  \x05  \x1c  \x9f  \x9c  \x1e  \x1f  \x9e  \x81  \x95  \x96  \x97  \x98  \x99  \x9a  \x9b  \x92\r\r";

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, replay: Option<PathBuf>) -> Self {
        Self::with_config_path(cc, replay, Config::default_path())
    }

    /// [`App::new`] with the settings file at `config_path` (tests use a
    /// scratch folder, never the user's own settings).
    pub fn with_config_path(
        cc: &eframe::CreationContext<'_>,
        replay: Option<PathBuf>,
        config_path: Option<PathBuf>,
    ) -> Self {
        setup_context(&cc.egui_ctx);
        let config = config_path
            .as_deref()
            .and_then(|p| Config::load(p).ok())
            .unwrap_or_default();
        let machine_id = "c64".to_string();
        let (mut machine, font_info) =
            machines::create(&machine_id, config.font_choice(&machine_id));
        if let Some(&k) = config.keymaps.get(&machine_id) {
            machine.set_keymap(k);
        }
        let mut screen = machine.new_screen(config.fixed_screen);
        machine.feed(BANNER, &mut screen);
        let mut app = App {
            config,
            config_path,
            machine_id,
            charset: String::new(),
            machine,
            font_info,
            textures: HashMap::new(),
            screen,
            active: BANNER.to_vec(),
            buffer: Vec::new(),
            session: None,
            replay: None,
            status: "Ready.".into(),
            transfer: None,
            received: None,
            received_name: "download.prg",
            zmodem_detect: Detector::default(),
            punter_spot: multi::HeaderParser::default(),
            zmodem_upload_wanted: false,
            saved_files: Vec::new(),
            save_error: None,
            dialog: None,
            #[cfg(feature = "test-control")]
            control: crate::control::start(&cc.egui_ctx),
            drain_until: None,
            rx: 0,
            tx: 0,
            prev_mods: egui::Modifiers::NONE,
            #[cfg(test)]
            calls_made: 0,
            show_book: false,
            probe: Probe::default(),
            ctx: cc.egui_ctx.clone(),
            selected: 0,
            manual_host: String::new(),
            manual_port: "6400".into(),
            manual_protocol: Protocol::Raw,
            manual_user: String::new(),
            prompt: None,
            manual_machine: "c64".into(),
            manual_charset: String::new(),
            book_filter: String::new(),
            preview: None,
            edit: None,
            import: None,
            confirm: None,
            selection: None,
            screen_dropped: 0,
            selection_seq: Vec::new(),
            show_about: false,
            updates: updates::Updates::new(),
            show_settings: false,
            settings_machine: None,
            show_keys: false,
            applied_theme: None,
            applied_text_size: None,
            failure: None,
            last_entry: None,
            dial: None,
            dial_setup: None,
            show_notes: false,
            notes_dirty: false,
            fullscreen_hint: None,
            font_errors: HashMap::new(),
            font_cache: HashMap::new(),
            paste: None,
            paste_requested: None,
            window_changed: None,
            cursor_activity: Instant::now(),
            #[cfg(test)]
            cursor_drawn: false,
            bell_flash_until: None,
            bells: 0,
            find: None,
            scroll_to_row: None,
            dropped_file: None,
            drag_hover: false,
            log: None,
            art_info: None,
            display_queue: std::collections::VecDeque::new(),
            display_last: Instant::now(),
            display_credit: 0.0,
            login: None,
            watcher: Watcher::default(),
            word_times: HashMap::new(),
            words_seen: 0,
            notifications: 0,
            keyring_jobs: Vec::new(),
        };
        if let Some(path) = replay {
            // `host:port` that isn't an existing file → quick connect.
            let arg = path.to_string_lossy().into_owned();
            if !path.exists()
                && let Some(Target {
                    protocol,
                    user,
                    host,
                    port,
                }) = parse_target(&arg)
            {
                let host = host.as_str();
                // An address-book entry for the same board brings its
                // machine, Telnet and colour settings.
                let mut entry = app
                    .config
                    .address_book
                    .iter()
                    .find(|e| e.address.eq_ignore_ascii_case(host) && e.port == port)
                    .cloned()
                    .unwrap_or_else(|| Entry::new(host, host, port));
                if let Some(p) = protocol {
                    entry.set_protocol(p);
                }
                if !user.is_empty() {
                    entry.ssh_user = user;
                }
                app.connect(&cc.egui_ctx, entry);
                return app;
            }
            // Art the extension names a machine for opens with it.
            if crate::art::machine_for(&path).is_some() {
                app.open_art(&path);
                return app;
            }
            match std::fs::read(&path) {
                Ok(data) => {
                    app.buffer = data;
                    app.start_replay();
                    app.status = format!("Loaded {}", path.display());
                }
                Err(e) => app.status = format!("{}: {e}", path.display()),
            }
        }
        // Tests and test-control runs never ask about updates or check.
        if !cfg!(test) && std::env::var_os("NIGHTCARRIER_CONTROL").is_none() {
            app.start_updates(&cc.egui_ctx);
        }
        app
    }

    fn save_config(&mut self) {
        if let Some(p) = &self.config_path
            && let Err(e) = self.config.save(p)
        {
            self.status = format!("Failed to save config: {e}");
        }
    }

    fn reset_screen(&mut self) {
        self.selection = None;
        self.display_queue.clear();
        self.screen = self.machine.new_screen(self.config.fixed_screen);
        self.machine.reset();
    }

    // ------------------------------------------------------------ session

    /// How long to wait for a board to answer (CONN-11), kept in range
    /// whatever the settings file says.
    pub(super) fn connect_timeout(&self) -> Duration {
        let r = nightcarrier_book::CONNECT_TIMEOUT_RANGE;
        Duration::from_secs(
            self.config
                .connect_timeout
                .clamp(*r.start(), *r.end())
                .into(),
        )
    }

    fn connect(&mut self, ctx: &egui::Context, entry: Entry) {
        // Calling a board by hand ends a dial queue (the queue's own calls
        // put it back).
        self.dial = None;
        #[cfg(test)]
        {
            self.calls_made += 1;
        }
        self.disconnect("");
        self.replay = None;
        self.failure = None;
        self.last_entry = Some(entry.clone());
        self.switch_machine(&entry.machine);
        self.apply_charset(&entry.charset);
        self.machine.set_default_background(entry.background);
        self.machine.set_default_foreground(entry.foreground);
        self.reset_screen();
        self.screen.set_background(entry.background);
        self.active.clear();
        self.rx = 0;
        self.tx = 0;
        let ctx2 = ctx.clone();
        let wake = move || ctx2.request_repaint();
        let g = self.machine.geometry();
        let timeout = self.connect_timeout();
        let conn = if entry.ssh {
            let params = crate::ssh::SshParams {
                user: entry.ssh_user.trim().to_string(),
                term: self.machine.telnet_terminal_type().to_string(),
                cols: g.cols as u32,
                rows: g.rows as u32,
            };
            Connection::open_ssh(entry.address.clone(), entry.port, params, timeout, wake)
        } else {
            Connection::open(entry.address.clone(), entry.port, timeout, wake)
        };
        self.status = format!(
            "Connecting to {}:{}… (Alt+H to cancel)",
            entry.address, entry.port
        );
        self.watcher = Watcher::default();
        self.login = login::AutoLogin::for_entry(&entry, ctx);
        let telnet = (entry.telnet && !entry.ssh).then(|| {
            nightcarrier_telnet::Telnet::new(
                self.machine.telnet_terminal_type(),
                g.cols as u16,
                g.rows as u16,
            )
        });
        self.session = Some(Session {
            conn,
            name: entry.name,
            address: entry.address,
            port: entry.port,
            ssh: entry.ssh,
            echo: entry.echo,
            connected: false,
            telnet,
        });
    }

    /// Load profile `id` (unknown ids become the C64) with its font and the
    /// keyboard map chosen for it. Does nothing if it's already loaded.
    fn switch_machine(&mut self, id: &str) {
        let id = machines::resolve(id);
        if id == self.machine_id {
            return;
        }
        let (mut m, info) = machines::create(id, self.config.font_choice(id));
        if let Some(&k) = self.config.keymaps.get(id) {
            m.set_keymap(k);
        }
        self.machine = m;
        self.font_info = info;
        self.machine_id = id.to_string();
        self.charset.clear();
        self.selection = None;
    }

    /// Switch the machine's character set, loading the font it borrows
    /// (e.g. the PC font for an Amiga board drawn in CP437).
    fn apply_charset(&mut self, id: &str) {
        if self.machine.charsets().len() < 2 || id == self.charset {
            return;
        }
        let font = self
            .machine
            .charset_font_source(id)
            .and_then(|src| machines::load_font(src, self.config.font_choice(src)).font);
        self.machine.set_charset(id, font);
        self.charset = id.to_string();
    }

    fn disconnect(&mut self, why: &str) {
        self.save_zmodem_files();
        self.save_punter_files();
        self.dropped_file = None;
        self.transfer = None;
        self.zmodem_detect.reset();
        self.paste = None;
        // Dropping an open question answers "no".
        self.prompt = None;
        self.login = None;
        if let Some(mut s) = self.session.take() {
            s.conn.close();
            if !why.is_empty() {
                self.status = why.to_string();
            }
        }
        self.end_log();
    }

    /// Close the log; the status bar says where it went.
    fn end_log(&mut self) {
        if let Some(log) = self.log.take() {
            let note = format!(
                "Log saved ({} bytes): {}",
                log.bytes(),
                log.path().display()
            );
            self.status = if self.status.is_empty() {
                note
            } else {
                format!("{} — {note}", self.status)
            };
        }
    }

    /// Where session logs go.
    fn log_dir(&self) -> PathBuf {
        log_dir(&self.config)
    }

    fn is_connected(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.connected)
    }

    fn poll_network(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        let mut ended = None;
        let mut failed = false;
        let mut called = None;
        let mut log_error = None;
        // What reached the screen, for prompts and notification words.
        let mut seen = Vec::new();
        let mut questions = Vec::new();
        let mut outgoing = Vec::new();
        // A ZMODEM transfer the BBS started, and the data from its header on.
        let mut autostart: Option<(Autostart, Vec<u8>)> = None;
        for ev in session.conn.poll() {
            match ev {
                NetEvent::Connected => {
                    session.connected = true;
                    called = Some((session.address.clone(), session.port));
                    // Start the log now: data may follow in this same poll.
                    if self.config.log_sessions {
                        let dir = log_dir(&self.config);
                        let ext = self.machine.native_format().extensions[0];
                        match SessionLog::start(&dir, &session.name, ext, unix_now()) {
                            Ok(log) => self.log = Some(log),
                            Err(e) => {
                                log_error = Some(format!(
                                    "Can't start the session log in {}: {e}",
                                    dir.display()
                                ))
                            }
                        }
                    }
                    if let Some(t) = &mut session.telnet {
                        let hello = t.start();
                        if let Err(e) = session.conn.send(&hello) {
                            ended = Some(format!("Send failed: {e}"));
                        }
                    }
                    self.status =
                        format!("Connected to {} ({}).", session.name, session.line_mode());
                }
                NetEvent::Data(wire) => {
                    self.rx += wire.len() as u64;
                    // Telnet: strip commands, answer negotiation directly.
                    let bytes = match &mut session.telnet {
                        Some(t) => {
                            let d = t.decode(&wire);
                            if !d.reply.is_empty()
                                && let Err(e) = session.conn.send(&d.reply)
                            {
                                ended = Some(format!("Send failed: {e}"));
                            }
                            d.data
                        }
                        None => wire,
                    };
                    // During a transfer the protocol owns the line.
                    let now = Instant::now();
                    if let Some(t) = &mut self.transfer {
                        outgoing.extend(t.on_bytes(&bytes, now));
                    } else if let Some((_, rest)) = &mut autostart {
                        rest.extend_from_slice(&bytes);
                    } else if self.drain_until.is_some_and(|until| now < until) {
                        // leftover protocol traffic after an abort
                    } else {
                        let found = if self.config.zmodem_auto {
                            self.zmodem_detect.scan(&bytes)
                        } else {
                            None
                        };
                        let mut shown = found.map_or(bytes.len(), |(_, at)| at);
                        // A Multi-Punter header: the board is offering a
                        // batch (C64 boards; XFER-10).
                        let mut batch = None;
                        if found.is_none()
                            && self.config.multi_punter_auto
                            && self.machine.punter_transfers()
                            && let Some((header, at)) = multi::spot(&mut self.punter_spot, &bytes)
                        {
                            shown = at;
                            batch = Some(header);
                        }
                        self.active.extend_from_slice(&bytes[..shown]);
                        if let Some(log) = &mut self.log
                            && let Err(e) = log.write(&bytes[..shown])
                        {
                            self.status = format!("Session log stopped: {e}");
                            self.log = None;
                        }
                        if self.config.baud > 0 || !self.display_queue.is_empty() {
                            // Shown at the modem speed by show_queued().
                            if self.display_queue.is_empty() {
                                self.display_last = now;
                            }
                            self.display_queue.extend(&bytes[..shown]);
                        } else {
                            self.machine.feed(&bytes[..shown], &mut self.screen);
                            // e.g. ANSI cursor-position reports.
                            outgoing.extend(self.machine.take_reply());
                        }
                        seen.extend_from_slice(&bytes[..shown]);
                        self.cursor_activity = now;
                        if let Some((what, at)) = found {
                            autostart = Some((what, bytes[at..].to_vec()));
                        }
                        if let Some(header) = batch {
                            let (mut t, out) = Transfer::multi_punter_from_header(header, now);
                            outgoing.extend(out);
                            outgoing.extend(t.on_bytes(&bytes[shown..], now));
                            self.status = t.progress_text();
                            self.saved_files.clear();
                            self.save_error = None;
                            self.transfer = Some(t);
                        }
                    }
                }
                NetEvent::Closed(why) => ended = Some(why),
                NetEvent::Failed(why) => {
                    failed = true;
                    ended = Some(why);
                }
                NetEvent::Ask(q) => questions.push(q),
            }
        }
        self.send_raw(&outgoing);
        self.watch_output(&seen);
        if let Some(e) = log_error {
            self.status = e;
        }
        for q in questions {
            self.ask(q);
        }
        if let Some((address, port)) = called {
            self.config.record_call(&address, port, unix_now());
            self.save_config();
        }
        if let Some((what, rest)) = autostart {
            self.zmodem_autostart(what, &rest);
        }
        if let Some(why) = ended {
            // A board often hangs up the moment a transfer ends.
            if let Some(t) = &mut self.transfer {
                t.on_hangup();
            }
            self.save_zmodem_files();
            self.save_punter_files();
            if let Some(t) = self.transfer.take_if(|t| t.status() == &Status::Complete) {
                self.finish_transfer(t);
                let done = std::mem::take(&mut self.status);
                self.status = format!("{done} — {why}");
            }
            let aborted = self.transfer.take().is_some();
            // Never got through: explain, and offer another try.
            if failed
                && !self.session.as_ref().is_some_and(|s| s.connected)
                && let Some(entry) = self.last_entry.clone()
            {
                self.failure = Some(Failure {
                    entry,
                    why: why.clone(),
                });
            }
            self.session = None;
            self.prompt = None;
            self.login = None;
            self.dropped_file = None;
            if aborted {
                self.status = format!("{why} — transfer aborted");
            } else if !self.status.ends_with(&why) {
                self.status = why;
            }
            self.end_log();
        }
    }

    /// Transmit without local echo (protocol traffic).
    fn send_raw(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        match session.wire(bytes) {
            Ok(()) => self.tx += bytes.len() as u64,
            Err(e) => self.status = format!("Send failed: {e}"),
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        let Some(session) = &mut self.session else {
            return;
        };
        if !session.connected {
            return;
        }
        if let Err(e) = session.wire(bytes) {
            self.status = format!("Send failed: {e}");
            return;
        }
        self.tx += bytes.len() as u64;
        self.cursor_activity = Instant::now();
        if session.echo {
            self.machine.feed(bytes, &mut self.screen);
            // What's shown is what's logged.
            if let Some(log) = &mut self.log {
                let _ = log.write(bytes);
            }
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let (events, mods) = ctx.input(|i| (i.events.clone(), i.modifiers));
        // egui reports no key events for modifiers alone; synthesise the
        // SHIFT+C= chord when Shift and Ctrl become held together.
        let both = |m: egui::Modifiers| m.shift && m.ctrl;
        if both(mods) && !both(self.prev_mods) {
            let ev = KeyEvent::down(
                Key::ShiftLeft,
                Mods {
                    shift: true,
                    ctrl: true,
                    alt: false,
                },
            );
            self.machine.key(&ev, &mut self.screen);
        }
        self.prev_mods = mods;

        for ev in events {
            // egui turns Ctrl+V/C/X into clipboard events and drops the key
            // press. Ctrl is the C= key, so give those back to the machine
            // (unless the paste is the one we asked for).
            let clipboard_key = match &ev {
                egui::Event::Paste(text) => {
                    if self.paste_requested.take().is_some() {
                        self.start_paste(text);
                        continue;
                    }
                    Some(b'V')
                }
                egui::Event::Copy => Some(b'C'),
                egui::Event::Cut => Some(b'X'),
                _ => None,
            };
            if let Some(letter) = clipboard_key {
                if self.transfer.is_none() && self.paste.is_none() && !mods.alt {
                    let kev = KeyEvent::down(
                        Key::Letter(letter),
                        Mods {
                            shift: mods.shift,
                            ctrl: true,
                            alt: false,
                        },
                    );
                    if let Some(bytes) = self.machine.key(&kev, &mut self.screen) {
                        self.send(&bytes);
                    }
                }
                continue;
            }
            if let egui::Event::Text(text) = &ev {
                if self.transfer.is_some() || self.paste.is_some() || mods.alt {
                    continue;
                }
                for ch in text.chars() {
                    if let Some(bytes) = self.machine.text_input(ch, &mut self.screen) {
                        self.send(&bytes);
                    }
                }
                continue;
            }
            if let egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = ev
            {
                if modifiers.alt {
                    if pressed && !repeat {
                        self.shortcut(ctx, key);
                    }
                    continue;
                }
                if self.transfer.is_some() {
                    // The line belongs to the transfer; Esc (RUN/STOP) cancels.
                    if pressed && key == egui::Key::Escape {
                        self.cancel_transfer();
                    }
                    continue;
                }
                if self.paste.is_some() {
                    // Typing would interleave with the paste; Esc stops it.
                    if pressed && key == egui::Key::Escape {
                        self.stop_paste();
                    }
                    continue;
                }
                let kev = KeyEvent {
                    key: keys::map(physical_key.unwrap_or(key)),
                    logical: keys::map(key),
                    pressed,
                    repeat,
                    mods: Mods {
                        shift: modifiers.shift,
                        ctrl: modifiers.ctrl,
                        alt: false,
                    },
                };
                if let Some(bytes) = self.machine.key(&kev, &mut self.screen) {
                    self.send(&bytes);
                }
            }
        }
    }

    // ---------------------------------------------------------- transfers

    /// Alt+key application shortcuts.
    fn shortcut(&mut self, ctx: &egui::Context, key: egui::Key) {
        match key {
            egui::Key::R => self.start_receive(Kind::XmodemReceive),
            egui::Key::S => self.choose_send_file(ctx, Kind::XmodemSend),
            egui::Key::K => self.choose_send_file(ctx, Kind::Xmodem1kSend),
            egui::Key::P => self.start_receive(Kind::PunterReceive),
            egui::Key::U => self.choose_send_file(ctx, Kind::PunterSend),
            egui::Key::M => self.start_receive(Kind::MultiPunterReceive),
            egui::Key::B => self.start_receive(Kind::YmodemReceive),
            egui::Key::T => self.choose_send_file(ctx, Kind::YmodemSend),
            egui::Key::N => self.choose_send_file(ctx, Kind::MultiPunterSend),
            egui::Key::Z => self.start_receive(Kind::ZmodemReceive),
            egui::Key::Y => self.choose_send_file(ctx, Kind::ZmodemSend),
            egui::Key::X => self.cancel_transfer(),
            egui::Key::W => self.choose_save_received(ctx),
            egui::Key::C => self.selection_action(ctx, SelAction::CopyText),
            egui::Key::A => self.selection_action(ctx, SelAction::SelectScreen),
            egui::Key::V => self.request_paste(ctx),
            egui::Key::F => self.open_find(),
            // The dialing-directory and hang-up keys of DOS terminals.
            egui::Key::D => {
                self.failure = None;
                self.show_book = true;
            }
            egui::Key::H => self.hang_up(),
            k => {
                if let Some(n) = login::macro_for_key(k) {
                    self.run_macro(n);
                }
            }
        }
    }

    /// Alt+H: hang up, and stop a dial queue.
    fn hang_up(&mut self) {
        let queue = self.stop_dial();
        if self.session.is_some() {
            self.disconnect(if queue {
                "Disconnected by user; dial queue stopped"
            } else {
                "Disconnected by user"
            });
        } else if queue {
            self.status = "Dial queue stopped.".into();
        }
    }

    /// F11: full screen on or off. The menu and status bars hide while
    /// it's on.
    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let full = is_fullscreen(ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        self.fullscreen_hint = (!full).then(|| Instant::now() + FULLSCREEN_HINT);
    }

    /// A reminder of how to leave full screen, for a moment after entering.
    fn fullscreen_hint(&mut self, ctx: &egui::Context) {
        let Some(until) = self.fullscreen_hint else {
            return;
        };
        let now = Instant::now();
        // The window manager takes a moment to report full screen.
        let shown_for = FULLSCREEN_HINT.saturating_sub(until.saturating_duration_since(now));
        let left = !is_fullscreen(ctx) && shown_for > Duration::from_secs(1);
        if now >= until || left {
            self.fullscreen_hint = None;
            return;
        }
        egui::Area::new(egui::Id::new("fullscreen-hint"))
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 16.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label("Full screen: F11 leaves it. Alt+D opens the address book.");
                });
            });
        ctx.request_repaint_after(until - now);
    }

    // -------------------------------------------------------------- paste

    fn can_paste(&self) -> bool {
        self.is_connected() && self.transfer.is_none() && self.paste.is_none()
    }

    /// Ask egui for the clipboard; it arrives as `Event::Paste`.
    fn request_paste(&mut self, ctx: &egui::Context) {
        if !self.is_connected() {
            self.status = "Not connected.".into();
            return;
        }
        if !self.can_paste() {
            return;
        }
        self.paste_requested = Some(Instant::now());
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }

    fn start_paste(&mut self, text: &str) {
        if !self.can_paste() {
            return;
        }
        let (bytes, skipped) = self.machine.encode_paste(text);
        if bytes.is_empty() {
            self.status = "Nothing to paste.".into();
            return;
        }
        let ms = |v: u32| Duration::from_millis(v.into());
        self.paste = Some(Paste::new(
            bytes,
            skipped,
            ms(self.config.paste_char_delay_ms),
            ms(self.config.paste_line_delay_ms),
            Instant::now(),
        ));
    }

    fn stop_paste(&mut self) {
        if let Some(p) = self.paste.take() {
            self.status = format!(
                "Paste stopped after {} of {} characters.",
                p.sent(),
                p.len()
            );
        }
    }

    fn step_paste(&mut self, ctx: &egui::Context) {
        // The clipboard answer comes within a frame or two; if it never
        // does (empty clipboard), say so.
        if self
            .paste_requested
            .is_some_and(|t| t.elapsed() > Duration::from_secs(1))
        {
            self.paste_requested = None;
            self.status = "Clipboard is empty.".into();
        }
        let Some(p) = &mut self.paste else { return };
        let now = Instant::now();
        let bytes = p.due(now).to_vec();
        let (sent, len, skipped) = (p.sent(), p.len(), p.skipped);
        let next = p.next_at();
        let finished = p.is_finished();
        self.send(&bytes);
        let note = match skipped {
            0 => String::new(),
            1 => " (1 character has no equivalent and was left out)".into(),
            n => format!(" ({n} characters have no equivalent and were left out)"),
        };
        if finished {
            self.paste = None;
            self.status = format!("Pasted {len} characters{note}.");
        } else {
            self.status = format!("Pasting {sent}/{len}{note} — Esc to stop");
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
    }

    // ------------------------------------------------------------- replay

    fn start_replay(&mut self) {
        self.disconnect("");
        self.reset_screen();
        self.replay = Some(Replay {
            data: self.buffer.clone(),
            pos: 0,
            started: Instant::now(),
        });
    }

    fn step_replay(&mut self, ctx: &egui::Context) {
        let Some(r) = &mut self.replay else { return };
        let target = ((r.started.elapsed().as_secs_f64() * REPLAY_CPS) as usize).min(r.data.len());
        if target > r.pos {
            self.machine.feed(&r.data[r.pos..target], &mut self.screen);
            r.pos = target;
        }
        if r.pos >= r.data.len() {
            self.replay = None;
            self.status = "Replay finished.".into();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    /// Rebuild the screen from the Active capture (after a mode change).
    fn rerender_active(&mut self) {
        self.reset_screen();
        let data = std::mem::take(&mut self.active);
        self.machine.feed(&data, &mut self.screen);
        self.active = data;
    }

    // ----------------------------------------------------------------- UI

    fn texture(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        let font = self.machine.font()?;
        Some(
            self.textures
                .entry(format!("{}|{}", self.machine_id, self.charset))
                .or_insert_with(|| render::font_texture(ctx, &self.machine_id, font))
                .clone(),
        )
    }

    /// Show queued text at the modem speed (TERM-17): `baud / 10` bytes a
    /// second (8 data bits, a start and a stop bit).
    fn show_queued(&mut self, ctx: &egui::Context) {
        if self.display_queue.is_empty() {
            return;
        }
        let now = Instant::now();
        let n = if self.config.baud == 0 {
            self.display_queue.len() // turned off: show the rest
        } else {
            let cps = f64::from(self.config.baud) / 10.0;
            self.display_credit += now.duration_since(self.display_last).as_secs_f64() * cps;
            let n = self.display_credit.floor() as usize;
            self.display_credit -= n as f64;
            n.min(self.display_queue.len())
        };
        self.display_last = now;
        if n > 0 {
            let bytes: Vec<u8> = self.display_queue.drain(..n).collect();
            self.machine.feed(&bytes, &mut self.screen);
            let reply = self.machine.take_reply();
            self.send_raw(&reply);
            self.cursor_activity = now;
        }
        if !self.display_queue.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            self.display_credit = 0.0;
        }
    }

    /// The board rang the bell: flash the screen, and ask for attention
    /// when the window is in the background (TERM-12). A burst of bells
    /// gives one flash.
    fn ring_bell(&mut self, ctx: &egui::Context) {
        self.bells += 1;
        if self.config.bell == "off" {
            return;
        }
        let now = Instant::now();
        if self.bell_flash_until.is_some_and(|t| now < t + BELL_FLASH) {
            return;
        }
        self.bell_flash_until = Some(now + BELL_FLASH);
        ctx.request_repaint_after(BELL_FLASH);
        if !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }

    /// Remember the window's size and maximised state (TERM-13): saved
    /// once it has settled, and when the window closes.
    fn track_window(&mut self, ctx: &egui::Context) {
        // The viewport's size, not `inner_rect`: Wayland doesn't report a
        // window position, and egui gives no `inner_rect` without one.
        let (size, maximized, closing) = ctx.input(|i| {
            let v = i.viewport();
            (
                i.viewport_rect().size(),
                // Only Windows reports this reliably: Hyprland, for one,
                // calls a floating window maximised. Elsewhere the size
                // itself is remembered.
                cfg!(windows) && v.maximized.unwrap_or(false),
                v.close_requested(),
            )
        });
        if size.x < 1.0 || size.y < 1.0 {
            return;
        }
        let size = [size.x.round(), size.y.round()];
        // While maximised or full screen, keep the size to come back to.
        let changed = if is_fullscreen(ctx) {
            false
        } else if maximized {
            !self.config.window_maximized
        } else {
            self.config.window_maximized || self.config.window_size != Some(size)
        };
        if changed {
            self.config.window_maximized = maximized;
            if !maximized {
                self.config.window_size = Some(size);
            }
            self.window_changed = Some(Instant::now());
        }
        match self.window_changed {
            Some(t) if closing || t.elapsed() >= WINDOW_SETTLE => {
                self.window_changed = None;
                self.save_config();
            }
            Some(_) => ctx.request_repaint_after(WINDOW_SETTLE),
            None => {}
        }
    }

    /// Does any cell in the viewport blink?
    fn screen_has_blink(&self) -> bool {
        self.screen.viewport().any(|r| {
            self.screen.row(r).is_some_and(|row| {
                row.cells
                    .iter()
                    .any(|c| c.attrs.contains(nightcarrier_core::Attrs::BLINK))
            })
        })
    }

    fn terminal(&mut self, ctx: &egui::Context, texture: Option<&TextureHandle>) {
        let scale = self.config.scale_for(&self.machine_id) as f32;
        let (gw, gh) = render::glyph_size(self.machine.as_ref());
        let cell = vec2(gw * scale, gh * scale);
        // Blink at about 1.5 Hz while anything on screen blinks.
        let blink_on = ctx.input(|i| ((i.time * 3.0) as u64).is_multiple_of(2));
        if self.screen_has_blink() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        // The cursor blinks from the last typing or output, starting on.
        let cursor_on = !self.config.cursor_blink || {
            let since = self.cursor_activity.elapsed();
            let phase = since.as_millis() / CURSOR_BLINK.as_millis();
            let left = CURSOR_BLINK.as_millis() - since.as_millis() % CURSOR_BLINK.as_millis();
            ctx.request_repaint_after(Duration::from_millis(left as u64));
            phase.is_multiple_of(2)
        };
        let flash = self.bell_flash_until.is_some_and(|t| Instant::now() < t);
        let scroll_to = self.scroll_to_row.take();
        let drop_note = self.drag_hover.then(|| match &self.session {
            Some(s) if self.is_connected() => format!("Drop the file to upload it to {}", s.name),
            _ => "Connect to a board to upload a file".to_string(),
        });
        let renderer = Renderer {
            machine: self.machine.as_ref(),
            texture,
            cell,
            cols: self.screen.cols(),
            blink_on,
            glow: self.config.crt_glow,
        };
        let crt = (self.config.crt_scanlines, self.config.crt_vignette);
        let pixel = scale;
        let bg = renderer.colour(self.screen.background());
        let screen = &self.screen;
        let selection = &mut self.selection;
        let dialog_free = self.dialog.is_none();
        let native = self.machine.native_format();
        let mut action = None;
        let mut cursor_drawn = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let total = screen.total_rows();
                let cols = screen.cols();
                // Both ways: 80 columns can be wider than the window.
                let mut area = egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true);
                if let Some(row) = scroll_to {
                    // Put the row a third of the way down the view.
                    let y = row as f32 * cell.y - ui.available_height() / 3.0;
                    area = area.vertical_scroll_offset(y.max(0.0));
                }
                // A screen narrower than the window sits in the middle.
                let mut pad = 0.0;
                area.show_rows(ui, cell.y, total, |ui, range| {
                    let size = vec2(cell.x * cols as f32, cell.y * range.len() as f32);
                    pad = ((ui.available_width() - size.x) / 2.0).floor().max(0.0);
                    let (rect, resp) = ui
                        .horizontal(|ui| {
                            ui.add_space(pad);
                            ui.allocate_exact_size(size, Sense::click_and_drag())
                        })
                        .inner;
                    let painter = ui.painter_at(rect);
                    let to_point = |p: egui::Pos2| {
                        Point::from_pixels(
                            p.x - rect.min.x,
                            p.y - rect.min.y,
                            range.start,
                            cell.x,
                            cell.y,
                            cols,
                        )
                    };
                    // Mouse: drag selects, double-click selects a word,
                    // a plain click clears.
                    if resp.drag_started_by(egui::PointerButton::Primary)
                        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                    {
                        let p = to_point(origin);
                        *selection = Some(Selection::new(p, p));
                    } else if resp.dragged_by(egui::PointerButton::Primary)
                        && let (Some(sel), Some(pos)) =
                            (selection.as_mut(), resp.interact_pointer_pos())
                    {
                        sel.head = to_point(pos);
                    }
                    if resp.double_clicked()
                        && let Some(pos) = resp.interact_pointer_pos()
                    {
                        let p = to_point(pos);
                        let col = ((pos.x - rect.min.x) / cell.x).floor().max(0.0) as usize;
                        *selection = Selection::word_at(screen, p.row, col);
                    } else if resp.clicked() {
                        *selection = None;
                    }
                    let (crow, ccol) = screen.cursor();
                    let highlight = Color32::from_rgba_unmultiplied(0xBB, 0x99, 0xFF, 110);
                    for (i, r) in range.clone().enumerate() {
                        let origin = rect.min + vec2(0.0, i as f32 * cell.y);
                        if let Some(row) = screen.row(r) {
                            renderer.draw_row(&painter, origin, row, bg);
                        }
                        if r == crow && cursor_on {
                            cursor_drawn = true;
                            let under = screen.row(r).and_then(|row| row.cells.get(ccol));
                            renderer.draw_cursor(
                                &painter,
                                origin + vec2(ccol as f32 * cell.x, 0.0),
                                under,
                                bg,
                            );
                        }
                        if let Some((a, b)) = selection.and_then(|s| s.span(r, cols)) {
                            let sel_rect = egui::Rect::from_min_size(
                                origin + vec2(a as f32 * cell.x, 0.0),
                                vec2((b - a) as f32 * cell.x, cell.y),
                            );
                            painter.rect_filled(sel_rect, 0.0, highlight);
                        }
                    }
                    let has = selection.is_some_and(|s| !s.is_empty());
                    resp.context_menu(|ui| {
                        if let Some(a) = select::menu_items(ui, has, dialog_free, native) {
                            action = Some(a);
                        }
                    });
                });
                let whole = ui.max_rect();
                // The CRT effects cover the machine's screen, not the window.
                let tube = egui::Rect::from_min_size(
                    whole.min + vec2(pad, 0.0),
                    vec2(
                        cell.x * screen.cols() as f32,
                        cell.y * screen.height() as f32,
                    ),
                )
                .intersect(whole);
                if crt.0 {
                    render::draw_scanlines(ui.painter(), tube, pixel);
                }
                if crt.1 {
                    render::draw_vignette(ui.painter(), tube);
                }
                if flash {
                    ui.painter()
                        .rect_filled(whole, 0.0, Color32::from_white_alpha(70));
                }
                if let Some(note) = &drop_note {
                    ui.painter()
                        .rect_filled(whole, 0.0, Color32::from_black_alpha(170));
                    ui.painter().text(
                        whole.center(),
                        egui::Align2::CENTER_CENTER,
                        note,
                        egui::FontId::proportional(20.0),
                        Color32::WHITE,
                    );
                }
            });
        #[cfg(test)]
        {
            self.cursor_drawn = cursor_drawn;
        }
        #[cfg(not(test))]
        let _ = cursor_drawn;
        if let Some(a) = action {
            self.selection_action(ctx, a);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Old scrollback was dropped: keep the selection on the same text.
        let dropped = self.screen.dropped();
        if dropped > self.screen_dropped {
            let rows = (dropped - self.screen_dropped) as usize;
            self.selection = self.selection.and_then(|s| s.shifted_up(rows));
            if let Some(f) = &mut self.find {
                f.shift_up(rows);
            }
            self.scroll_to_row = self.scroll_to_row.and_then(|r| r.checked_sub(rows));
        }
        self.screen_dropped = dropped;
        // egui's own Light / Dark looks; anything else (e.g. an older
        // "system" value) means Dark.
        let theme = if self.config.theme == "light" {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        };
        if self.applied_theme != Some(theme) {
            ctx.set_theme(egui::ThemePreference::from(theme));
            self.applied_theme = Some(theme);
        }
        if self.applied_text_size != Some(self.config.text_size) {
            crate::theme::apply(ctx, self.config.text_size);
            self.applied_text_size = Some(self.config.text_size);
        }
        self.poll_network();
        self.step_dial(ctx);
        self.probe.poll();
        #[cfg(feature = "test-control")]
        self.poll_control();
        self.poll_dialog();
        self.step_transfer(ctx);
        self.step_paste(ctx);
        self.step_replay(ctx);
        self.poll_updates();
        self.show_queued(ctx);
        if self.machine.take_bell() {
            self.ring_bell(ctx);
        }
        self.track_window(ctx);
        self.poll_drops(ctx);
        self.poll_keyring();
        if self.is_connected() {
            self.step_login();
        }
        let modal = self.show_book
            || self.show_about
            || self.show_settings
            || self.import.is_some()
            || self.prompt.is_some()
            || self.dropped_file.is_some()
            || self.failure.is_some()
            || self.dial_setup.is_some();
        // Full screen works everywhere; no machine uses F11.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            self.toggle_fullscreen(ctx);
        }
        // Esc closes the find bar, and goes no further: egui takes the
        // focus off the find field on Esc before the bar sees the key, so
        // the terminal would otherwise send it to the board.
        if self.find.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_find();
        }
        if self.show_keys {
            self.keys_window(ctx);
        }
        if !modal && !ctx.wants_keyboard_input() {
            self.handle_keys(ctx);
        }
        let texture = self.texture(ctx);
        // Full screen hides the bars, except the status bar while a
        // transfer or dial queue has news.
        let full = is_fullscreen(ctx);
        if !full {
            self.menu_bar(ctx);
        }
        if !full || self.transfer.is_some() || self.dial.is_some() {
            self.status_bar(ctx);
        }
        if self.show_book {
            self.address_book(ctx, texture.as_ref());
        }
        self.find_bar(ctx);
        self.art_window(ctx);
        self.import_window(ctx);
        self.prompt_window(ctx);
        self.drop_window(ctx);
        self.failure_window(ctx);
        self.dial_window(ctx);
        self.notes_window(ctx);
        self.fullscreen_hint(ctx);
        self.update_question(ctx);
        self.update_window(ctx);
        if self.show_about {
            self.about(ctx);
        }
        if self.show_settings {
            self.settings(ctx);
        }
        self.terminal(ctx, texture.as_ref());
    }
}

/// Is the window full screen (F11)?
fn is_fullscreen(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

/// egui options that a terminal needs.
fn setup_context(ctx: &egui::Context) {
    // egui zooms everything on Ctrl+Plus / Minus / 0, but those keys go
    // to the board (Ctrl+0 is the C64's RVS OFF, for one).
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

/// Whether a transfer kind is offered for a machine (Punter is C64-only).
/// A board named on the command line.
#[derive(Debug, PartialEq, Eq)]
struct Target {
    /// From a `telnet://` or `ssh://` prefix; `None` for plain `host:port`.
    protocol: Option<Protocol>,
    user: String,
    host: String,
    port: u16,
}

/// `host:port`, `telnet://host[:port]` or `ssh://[user@]host[:port]`.
fn parse_target(arg: &str) -> Option<Target> {
    let (protocol, rest) = if let Some(r) = arg.strip_prefix("telnet://") {
        (Some(Protocol::Telnet), r)
    } else if let Some(r) = arg.strip_prefix("ssh://") {
        (Some(Protocol::Ssh), r)
    } else {
        (None, arg)
    };
    let rest = rest.trim_end_matches('/');
    let (user, rest) = match rest.rsplit_once('@') {
        Some((u, r)) if protocol == Some(Protocol::Ssh) => (u.to_string(), r),
        _ => (String::new(), rest),
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (
            rest,
            match protocol? {
                Protocol::Ssh => 22,
                _ => 23,
            },
        ),
    };
    (!host.is_empty() && !host.contains(char::is_whitespace)).then(|| Target {
        protocol,
        user,
        host: host.to_string(),
        port,
    })
}

/// Seconds since 1970 (UTC).
/// Where session logs go: the chosen folder, else `logs` in the data
/// folder.
fn log_dir(config: &Config) -> PathBuf {
    config.log_dir.clone().unwrap_or_else(|| {
        nightcarrier_core::paths::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("logs")
    })
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn kind_available(kind: Kind, punter: bool) -> bool {
    punter || !kind.is_punter()
}

/// Punter file type for an upload: SEQ for `.seq` files, otherwise PRG.
fn punter_file_type(path: &std::path::Path) -> u8 {
    let seq = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("seq"));
    if seq {
        punter::FILE_TYPE_SEQ
    } else {
        punter::FILE_TYPE_PRG
    }
}

/// A filesystem-friendly file name from an entry name.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim_matches('_');
    if stem.is_empty() {
        "entry".into()
    } else {
        stem.into()
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Protocol, Target, file_stem, kind_available, parse_target, setup_context};
    use eframe::egui;

    /// Ctrl+Minus / Plus / 0 are the board's keys: they don't zoom the
    /// window as well, as egui does by default.
    #[test]
    fn ctrl_keys_dont_zoom_the_window() {
        let zoom_after = |setup: bool| {
            let ctx = egui::Context::default();
            if setup {
                setup_context(&ctx);
            }
            for key in [egui::Key::Minus, egui::Key::Minus] {
                let mut input = egui::RawInput::default();
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    // Ctrl on Linux and Windows, as eframe reports it.
                    modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
                });
                let _ = ctx.run(input, |_| {});
            }
            ctx.zoom_factor()
        };
        // egui's default shrinks everything (this is what happened)...
        assert!(zoom_after(false) < 1.0);
        // ...ours leaves the window alone.
        assert_eq!(zoom_after(true), 1.0);
    }

    #[test]
    fn command_line_targets() {
        let t = |protocol, user: &str, host: &str, port| {
            Some(Target {
                protocol,
                user: user.into(),
                host: host.into(),
                port,
            })
        };
        assert_eq!(
            parse_target("bbs.example.org:6400"),
            t(None, "", "bbs.example.org", 6400)
        );
        assert_eq!(parse_target("bbs.example.org"), None, "a port is needed");
        assert_eq!(
            parse_target("telnet://bbs.example.org/"),
            t(Some(Protocol::Telnet), "", "bbs.example.org", 23)
        );
        assert_eq!(
            parse_target("ssh://guest@bbs.example.org:2222"),
            t(Some(Protocol::Ssh), "guest", "bbs.example.org", 2222)
        );
        assert_eq!(
            parse_target("ssh://bbs.example.org"),
            t(Some(Protocol::Ssh), "", "bbs.example.org", 22)
        );
        assert_eq!(parse_target("ssh://h:notaport"), None);
        assert_eq!(parse_target("my file.seq"), None);
    }

    #[test]
    fn punter_only_where_the_machine_offers_it() {
        assert!(kind_available(Kind::PunterReceive, true));
        assert!(!kind_available(Kind::PunterReceive, false));
        assert!(!kind_available(Kind::PunterSend, false));
        assert!(kind_available(Kind::XmodemReceive, false));
        assert!(kind_available(Kind::Xmodem1kSend, false));
    }

    #[test]
    fn export_file_names() {
        assert_eq!(file_stem("Boar's Head Tavern"), "Boar_s_Head_Tavern");
        assert_eq!(file_stem("The-Hidden"), "The-Hidden");
        assert_eq!(file_stem("///"), "entry");
    }
}
