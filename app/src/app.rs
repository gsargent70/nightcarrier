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

mod book;
mod drop;
mod find;
mod import;
mod login;
mod select;
mod settings;
mod ssh_prompt;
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
    show_settings: bool,
    /// The machine Settings shows, if one other than the current was picked.
    settings_machine: Option<&'static str>,
    show_keys: bool,
    /// The theme last applied, to apply changes only once.
    applied_theme: Option<egui::Theme>,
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

const BANNER: &[u8] = b"\x93\x0e\x9b\x12                                        \x92\
\x05  nIGHTcARRIER\x9b  -  \x9frETRO\x9b bbs TERMINAL\r\
\x12\x9b                                        \x92\r\
\x05  tERMINAL \x9e>\x05 aDDRESS bOOK...\x9b TO CONNECT.\r\r\
  \x90\x12  \x05  \x1c  \x9f  \x9c  \x1e  \x1f  \x9e  \x81  \x95  \x96  \x97  \x98  \x99  \x9a  \x9b  \x92\r\r";

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, replay: Option<PathBuf>) -> Self {
        let config_path = Config::default_path();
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
            show_settings: false,
            settings_machine: None,
            show_keys: false,
            applied_theme: None,
            font_errors: HashMap::new(),
            font_cache: HashMap::new(),
            paste: None,
            paste_requested: None,
            window_changed: None,
            cursor_activity: Instant::now(),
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

    fn connect(&mut self, ctx: &egui::Context, entry: Entry) {
        self.disconnect("");
        self.replay = None;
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
        let conn = if entry.ssh {
            let params = crate::ssh::SshParams {
                user: entry.ssh_user.trim().to_string(),
                term: self.machine.telnet_terminal_type().to_string(),
                cols: g.cols as u32,
                rows: g.rows as u32,
            };
            Connection::open_ssh(entry.address.clone(), entry.port, params, wake)
        } else {
            Connection::open(entry.address.clone(), entry.port, wake)
        };
        self.status = format!("Connecting to {}:{}", entry.address, entry.port);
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
                NetEvent::Closed(why) | NetEvent::Failed(why) => ended = Some(why),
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
            k => {
                if let Some(n) = login::macro_for_key(k) {
                    self.run_macro(n);
                }
            }
        }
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

    fn can_start_transfer(&mut self) -> bool {
        if !self.is_connected() {
            self.status = "Not connected.".into();
            return false;
        }
        self.transfer.is_none() && self.dialog.is_none() && self.paste.is_none()
    }

    /// Punter is a Commodore protocol; other machines don't offer it.
    fn protocol_available(&mut self, kind: Kind) -> bool {
        if kind_available(kind, self.machine.punter_transfers()) {
            return true;
        }
        self.status = format!(
            "{} isn't available for the {}.",
            kind.protocol(),
            self.machine.name()
        );
        false
    }

    fn start_receive(&mut self, kind: Kind) {
        if !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        let (t, out) = match kind {
            Kind::PunterReceive => Transfer::punter_receive(Instant::now()),
            Kind::MultiPunterReceive => {
                (Transfer::multi_punter_receive(Instant::now()), Vec::new())
            }
            Kind::ZmodemReceive => Transfer::zmodem_receive(Instant::now()),
            Kind::YmodemReceive => Transfer::ymodem_receive(false, Instant::now()),
            Kind::YmodemGReceive => Transfer::ymodem_receive(true, Instant::now()),
            _ => Transfer::xmodem_receive(Instant::now()),
        };
        self.status = t.progress_text();
        self.transfer = Some(t);
        self.saved_files.clear();
        self.save_error = None;
        self.send_raw(&out);
    }

    /// The BBS started a ZMODEM transfer (see [`Detector`]).
    fn zmodem_autostart(&mut self, what: Autostart, rest: &[u8]) {
        self.zmodem_detect.reset();
        match what {
            Autostart::Download => {
                self.start_receive(Kind::ZmodemReceive);
                if let Some(t) = &mut self.transfer {
                    let out = t.on_bytes(rest, Instant::now());
                    self.send_raw(&out);
                }
            }
            // Needs the egui context for the file dialog; done in update().
            Autostart::Upload => self.zmodem_upload_wanted = true,
        }
    }

    /// Where ZMODEM downloads are saved.
    fn download_dir(&self) -> PathBuf {
        self.config
            .download_dir
            .clone()
            .unwrap_or_else(downloads::default_dir)
    }

    /// Save the ZMODEM files that have finished arriving.
    fn save_zmodem_files(&mut self) {
        let Some(t) = &mut self.transfer else { return };
        let files = t.take_files();
        if files.is_empty() {
            return;
        }
        let dir = self.download_dir();
        for f in files {
            match downloads::save_unique(&dir, &f.name, &f.data) {
                Ok(path) => self.saved_files.push(path),
                Err(e) => self.save_error = Some(format!("{}: {e}", dir.join(&f.name).display())),
            }
        }
    }

    /// Save the Multi-Punter files that have finished arriving.
    fn save_punter_files(&mut self) {
        let Some(t) = &mut self.transfer else { return };
        let files = t.take_punter_files();
        let dir = self.download_dir();
        for f in files {
            let name = downloads::petscii_file_name(&f.name, f.kind);
            match downloads::save_unique(&dir, &name, &f.data) {
                Ok(path) => self.saved_files.push(path),
                Err(e) => self.save_error = Some(format!("{}: {e}", dir.join(&name).display())),
            }
        }
    }

    fn choose_send_file(&mut self, ctx: &egui::Context, kind: Kind) {
        if !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        self.dialog = Some(
            if matches!(kind, Kind::MultiPunterSend | Kind::YmodemSend) {
                dialogs::open_files(
                    ctx,
                    Purpose::SendBatch(kind),
                    &format!("{}: choose the files to send", kind.protocol()),
                )
            } else {
                dialogs::open_file(ctx, Purpose::Send(kind), kind.label(), &[])
            },
        );
    }

    /// Send `paths` as one batch: Multi-Punter or YMODEM.
    pub(super) fn start_batch_send(&mut self, kind: Kind, paths: &[PathBuf]) {
        if paths.is_empty() || !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        let mut files = Vec::new();
        for path in paths {
            match std::fs::read(path) {
                Ok(data) => files.push((path.as_path(), data)),
                Err(e) => {
                    self.status = format!("{}: {e}", path.display());
                    return;
                }
            }
        }
        let now = Instant::now();
        let (t, out) = if kind == Kind::YmodemSend {
            let files = files
                .into_iter()
                .map(|(path, data)| nightcarrier_transfer::ymodem::OutgoingFile {
                    name: path
                        .file_name()
                        .map_or("file".into(), |n| n.to_string_lossy().into_owned()),
                    data,
                })
                .collect();
            (Transfer::ymodem_send(files, now), Vec::new())
        } else {
            let files = files
                .into_iter()
                .map(|(path, data)| {
                    let (name, kind) = downloads::punter_name(path);
                    multi::OutgoingFile { name, kind, data }
                })
                .collect();
            Transfer::multi_punter_send(files, now)
        };
        self.status = t.progress_text();
        self.transfer = Some(t);
        self.send_raw(&out);
    }

    fn choose_save_received(&mut self, ctx: &egui::Context) {
        if self.received.is_none() || self.dialog.is_some() {
            return;
        }
        self.dialog = Some(dialogs::save_file(
            ctx,
            Purpose::SaveReceived,
            "Save Received As",
            self.received_name,
            &[],
        ));
    }

    fn cancel_transfer(&mut self) {
        self.save_zmodem_files();
        self.save_punter_files();
        if let Some(mut t) = self.transfer.take() {
            let out = t.cancel();
            self.status = t.progress_text();
            self.send_raw(&out);
            self.drain_until = Some(Instant::now() + DRAIN_AFTER_ABORT);
        }
    }

    fn poll_dialog(&mut self) {
        let Some(result) = self.dialog.as_ref().and_then(|d| d.poll()) else {
            return;
        };
        let purpose = self.dialog.take().expect("dialog").purpose;
        if let Purpose::SendBatch(kind) = purpose {
            return self.start_batch_send(kind, &result);
        }
        let Some(path) = result.into_iter().next() else {
            return; // cancelled
        };
        match purpose {
            Purpose::Send(kind) => self.start_send(kind, &path),
            Purpose::SendBatch(_) => {}
            Purpose::SaveReceived => self.save_received(&path),
            Purpose::LoadBuffer => self.load_buffer(&path),
            Purpose::SaveBuffer => self.save_buffer(&path),
            Purpose::SaveSelection => self.save_selection(&path),
            Purpose::SavePng => self.save_png(&path),
            Purpose::OpenArt => self.open_art(&path),
            Purpose::ImportEntry => self.import_entry(&path),
            Purpose::ImportList => self.open_list(&path),
            Purpose::Export(scope) => self.export_entries(scope, &path),
            Purpose::PickFont(m) => self.choose_font(m, &path),
            Purpose::PickDownloadDir => self.choose_download_dir(&path),
            Purpose::PickLogDir => self.choose_log_dir(&path),
        }
    }

    /// Open a file dialog unless one is already showing.
    fn open_dialog(&mut self, ctx: &egui::Context, purpose: Purpose) {
        if self.dialog.is_some() {
            return;
        }
        use dialogs::CCGBBS_FILES;
        self.dialog = Some(match purpose {
            Purpose::LoadBuffer => {
                let f = self.machine.native_format();
                dialogs::open_file(
                    ctx,
                    purpose,
                    &format!("Load a {} into the buffer", f.file_kind),
                    &[(f.file_kind, f.extensions)],
                )
            }
            Purpose::SaveBuffer => {
                let f = self.machine.native_format();
                dialogs::save_file(
                    ctx,
                    purpose,
                    "Save Buffer As",
                    &format!("buffer.{}", f.extensions[0]),
                    &[(f.file_kind, f.extensions)],
                )
            }
            Purpose::ImportEntry => dialogs::open_file(
                ctx,
                purpose,
                "Import address-book entries (.ncbook or .ccgbbs)",
                &[dialogs::BOOK_FILES],
            ),
            Purpose::ImportList => dialogs::open_file(
                ctx,
                purpose,
                "Import a BBS list (syncterm.lst)",
                &[dialogs::BBS_LISTS],
            ),
            Purpose::OpenArt => dialogs::open_file(
                ctx,
                purpose,
                "Open a BBS art file",
                &[("BBS art", crate::art::EXTENSIONS)],
            ),
            Purpose::SavePng => dialogs::save_file(
                ctx,
                purpose,
                "Save screen as PNG",
                &format!("{}.png", file_stem(self.machine.name())),
                &[dialogs::PNG_FILES],
            ),
            Purpose::PickDownloadDir => dialogs::pick_folder(
                ctx,
                purpose,
                "Choose the download folder",
                Some(self.download_dir()),
            ),
            Purpose::PickLogDir => dialogs::pick_folder(
                ctx,
                purpose,
                "Choose the session-log folder",
                Some(self.log_dir()),
            ),
            Purpose::PickFont(m) => dialogs::open_file(
                ctx,
                purpose,
                match m {
                    "atari" => "Choose an Atari font (.fnt) or OS ROM",
                    "apple2" | "apple2-80" => "Choose an Apple II video ROM (2, 4 or 8 KiB)",
                    "atarist" => "Choose an Atari ST TOS ROM (or EmuTOS)",
                    "msx" | "msx-80" => "Choose an MSX BIOS ROM or a 2 KiB MSX font",
                    "ansi" => "Choose a PC font (.psf / .psf.gz, 8 pixels wide)",
                    "amiga" => "Choose a Kickstart ROM (for Topaz) or an Amiga font file",
                    "vic20" => "Choose a VIC-20 character ROM (4 KiB)",
                    "plus4" => "Choose a Plus/4 KERNAL ROM (16 KiB)",
                    "pet" | "pet80" => "Choose a PET character ROM (2 KiB)",
                    "c128" => "Choose a C128 character ROM (8 KiB)",
                    _ => "Choose a C64 character ROM (4 KiB)",
                },
                &[dialogs::ROM_FILES],
            ),
            Purpose::Export(scope) => {
                let (title, name, c64_entry) = match scope {
                    ExportScope::Entry(i) => {
                        let e = self.config.address_book.get(i);
                        (
                            "Export entry".to_string(),
                            e.map_or("entry".to_string(), |e| file_stem(&e.name)),
                            e.is_some_and(|e| machines::resolve(&e.machine) == "c64"),
                        )
                    }
                    ExportScope::Machine(m) => (
                        format!("Export all {} entries", machines::display_name(m)),
                        file_stem(machines::display_name(m)),
                        false,
                    ),
                    ExportScope::All => (
                        "Export the address book".to_string(),
                        "nightcarrier-address-book".to_string(),
                        false,
                    ),
                };
                // A single C64 entry defaults to .ccgbbs, which other C64
                // terminal programs read; everything else to .ncbook.
                let (ext, filters): (&str, &[dialogs::Filter]) = if c64_entry {
                    ("ccgbbs", &[CCGBBS_FILES, dialogs::NCBOOK_FILES])
                } else if matches!(scope, ExportScope::Entry(_)) {
                    ("ncbook", &[dialogs::NCBOOK_FILES, CCGBBS_FILES])
                } else {
                    ("ncbook", &[dialogs::NCBOOK_FILES])
                };
                dialogs::save_file(ctx, purpose, &title, &format!("{name}.{ext}"), filters)
            }
            _ => return,
        });
    }

    /// Show an art file (EDIT-11): on the machine its extension names (else
    /// the current one), straight away, with its SAUCE details. The bytes
    /// go in the Buffer too, so Replay draws it again at modem speed.
    pub(super) fn open_art(&mut self, path: &std::path::Path) {
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) => {
                self.status = format!("{}: {e}", path.display());
                return;
            }
        };
        let (art, sauce) = crate::art::split_sauce(&data);
        let art = art.to_vec();
        self.disconnect("");
        self.replay = None;
        if let Some(m) = crate::art::machine_for(path) {
            self.switch_machine(m);
        }
        self.reset_screen();
        if sauce.as_ref().is_some_and(|s| s.ice) && self.machine_id == "ansi" {
            self.machine.feed(b"\x1b[?33h", &mut self.screen);
        }
        self.machine.feed(&art, &mut self.screen);
        self.machine.take_reply();
        self.active = art.clone();
        self.buffer = art;
        let name = path
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        self.status = match &sauce {
            Some(s) => format!("{name}: {}", s.summary()),
            None => format!("Opened {name} as {}", self.machine.name()),
        };
        self.art_info = sauce.map(|s| (name, s));
    }

    /// The SAUCE details of the art file shown.
    fn art_window(&mut self, ctx: &egui::Context) {
        let Some((name, sauce)) = &self.art_info else {
            return;
        };
        let mut open = true;
        let mut replay = false;
        egui::Window::new(format!("Art: {name}"))
            .id(egui::Id::new("art-info"))
            .open(&mut open)
            .collapsible(true)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("art-grid").num_columns(2).show(ui, |ui| {
                    let date = sauce.date_text();
                    let width = sauce.width.map(|w| w.to_string()).unwrap_or_default();
                    for (label, value) in [
                        ("Title", sauce.title.as_str()),
                        ("Author", sauce.author.as_str()),
                        ("Group", sauce.group.as_str()),
                        ("Date", date.as_str()),
                        ("Width", width.as_str()),
                    ] {
                        if !value.is_empty() {
                            ui.label(label);
                            ui.label(value);
                            ui.end_row();
                        }
                    }
                    if sauce.ice {
                        ui.label("Colours");
                        ui.label("iCE (bright backgrounds)");
                        ui.end_row();
                    }
                });
                if sauce
                    .width
                    .is_some_and(|w| usize::from(w) > self.screen.cols())
                {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "Wider than the screen: lines wrap.",
                    );
                }
                for line in &sauce.comments {
                    ui.weak(line);
                }
                if ui.button("Replay at modem speed").clicked() {
                    replay = true;
                }
            });
        if replay {
            self.start_replay();
        }
        if !open {
            self.art_info = None;
        }
    }

    /// Save the screen as a PNG at the display scale (EDIT-10).
    fn save_png(&mut self, path: &std::path::Path) {
        let scale = usize::from(self.config.scale_for(&self.machine_id));
        let Some(img) = crate::snapshot::render(&self.screen, self.machine.as_ref(), scale) else {
            self.status = "No font to draw the screen with.".into();
            return;
        };
        self.status = match std::fs::write(path, crate::snapshot::png(&img)) {
            Ok(()) => format!(
                "Saved the screen ({}×{}) to {}",
                img.width,
                img.height,
                path.display()
            ),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    fn load_buffer(&mut self, path: &std::path::Path) {
        self.status = match std::fs::read(path) {
            Ok(data) => {
                let msg = format!(
                    "Loaded {} bytes into buffer from {}",
                    data.len(),
                    path.display()
                );
                self.buffer = data;
                msg
            }
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    fn save_buffer(&mut self, path: &std::path::Path) {
        self.status = match std::fs::write(path, &self.buffer) {
            Ok(()) => format!(
                "Saved {} bytes of buffer to {}",
                self.buffer.len(),
                path.display()
            ),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    /// Add the entries in an `.ncbook` or `.ccgbbs` file, leaving out
    /// boards already in the address book.
    fn import_entry(&mut self, path: &std::path::Path) {
        use nightcarrier_book::file;
        let parsed = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|s| file::read_entries(&s));
        let entries = match parsed {
            Ok(entries) => entries,
            Err(e) => {
                self.status = format!("{}: {e}", path.display());
                return;
            }
        };
        let single = (entries.len() == 1).then(|| entries[0].name.clone());
        let before = self.config.address_book.len();
        let result = file::add_entries(&mut self.config.address_book, entries);
        self.status = match (&single, result.added) {
            (Some(name), 1) => format!("Imported \"{name}\""),
            (Some(name), _) if result.duplicates == 1 => {
                format!("\"{name}\" is already in the address book")
            }
            _ => result.describe(),
        };
        if result.added > 0 {
            self.selected = before;
            self.preview = None;
            self.save_config();
        }
    }

    /// The entries an export of `scope` writes.
    fn export_list(&self, scope: ExportScope) -> Vec<Entry> {
        let book = &self.config.address_book;
        match scope {
            ExportScope::Entry(i) => book.get(i).cloned().into_iter().collect(),
            ExportScope::Machine(m) => book
                .iter()
                .filter(|e| machines::resolve(&e.machine) == m)
                .cloned()
                .collect(),
            ExportScope::All => book.clone(),
        }
    }

    /// Write entries to `path`: one entry to a `.ccgbbs` path as `.ccgbbs`,
    /// anything else as an `.ncbook` address book.
    fn export_entries(&mut self, scope: ExportScope, path: &std::path::Path) {
        let entries = self.export_list(scope);
        if entries.is_empty() {
            self.status = "Nothing to export.".into();
            return;
        }
        let ccgbbs = entries.len() == 1
            && path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("ccgbbs"));
        let text = if ccgbbs {
            entries[0].to_ccgbbs()
        } else {
            nightcarrier_book::file::to_ncbook(&entries)
        };
        self.status = match std::fs::write(path, text) {
            Ok(()) if entries.len() == 1 => {
                format!("Exported \"{}\" to {}", entries[0].name, path.display())
            }
            Ok(()) => format!("Exported {} entries to {}", entries.len(), path.display()),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    /// Start uploading the file at `path`.
    fn start_send(&mut self, kind: Kind, path: &std::path::Path) {
        if matches!(kind, Kind::YmodemSend | Kind::MultiPunterSend) {
            return self.start_batch_send(kind, &[path.to_path_buf()]);
        }
        if !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        match std::fs::read(path) {
            Ok(data) => {
                let now = Instant::now();
                let (t, out) = match kind {
                    Kind::PunterSend => (
                        Transfer::punter_send(&data, punter_file_type(path), now),
                        Vec::new(),
                    ),
                    Kind::Xmodem1kSend => (Transfer::xmodem_send(data, true, now), Vec::new()),
                    Kind::ZmodemSend => {
                        let name = path
                            .file_name()
                            .map_or("upload".into(), |n| n.to_string_lossy().into_owned());
                        Transfer::zmodem_send(&name, data, now)
                    }
                    _ => (Transfer::xmodem_send(data, false, now), Vec::new()),
                };
                self.status = t.progress_text();
                self.transfer = Some(t);
                self.send_raw(&out);
            }
            Err(e) => self.status = format!("{}: {e}", path.display()),
        }
    }

    fn save_received(&mut self, path: &std::path::Path) {
        let Some(data) = &self.received else { return };
        self.status = match std::fs::write(path, data) {
            Ok(()) => format!("Saved {} bytes to {}", data.len(), path.display()),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    /// Drive the transfer's retry timer and handle completion.
    fn step_transfer(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.zmodem_upload_wanted) && self.transfer.is_none() {
            self.choose_send_file(ctx, Kind::ZmodemSend);
        }
        self.save_zmodem_files();
        self.save_punter_files();
        let Some(t) = &mut self.transfer else { return };
        let out = t.poll(Instant::now());
        self.status = t.progress_text();
        let finished = t.is_finished();
        self.send_raw(&out);
        if !finished {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        let t = self.transfer.take().expect("transfer");
        self.finish_transfer(t);
    }

    /// A transfer has finished: report it, keep a received file.
    fn finish_transfer(&mut self, t: Transfer) {
        self.status = t.progress_text();
        // Drain after an abort (packets in flight), and after any Punter
        // transfer: real CCGMS repeats its closing S/B / SYN codes, which
        // would otherwise print on the terminal.
        if t.status() != &Status::Complete
            || t.kind().is_punter()
            || t.kind().protocol() == "Zmodem"
        {
            self.drain_until = Some(Instant::now() + DRAIN_AFTER_ABORT);
        }
        let kind = t.kind();
        if kind.is_receive() && t.status() == &Status::Complete && self.config.notify_downloads {
            self.notify("Download finished".into(), t.progress_text());
        }
        if matches!(
            kind,
            Kind::ZmodemReceive
                | Kind::MultiPunterReceive
                | Kind::YmodemReceive
                | Kind::YmodemGReceive
        ) {
            // Files were saved as they arrived (save_zmodem_files,
            // save_punter_files).
            self.status = self.zmodem_summary(&t);
            return;
        }
        self.received_name = match t.file_type() {
            Some(punter::FILE_TYPE_SEQ) => "download.seq",
            _ => self.machine.download_name(),
        };
        if kind.is_receive()
            && let Some(data) = t.into_received(self.config.strip_xmodem_padding)
        {
            self.status = format!("{} received {} bytes", kind.protocol(), data.len());
            self.received = Some(data);
            if self.config.prompt_after_receive {
                let ctx = self.ctx.clone();
                self.choose_save_received(&ctx);
            }
        }
    }

    /// Status after a ZMODEM receive: what was saved where.
    fn zmodem_summary(&self, t: &Transfer) -> String {
        let mut s = t.progress_text();
        match self.saved_files.as_slice() {
            [] => {}
            [one] => s = format!("{s} — saved {}", one.display()),
            many => {
                let dir = many[0].parent().unwrap_or(std::path::Path::new("."));
                s = format!("{s} — saved {} files in {}", many.len(), dir.display());
            }
        }
        if let Some(e) = &self.save_error {
            s = format!("{s} — could not save {e}");
        }
        s
    }

    #[cfg(feature = "test-control")]
    fn poll_control(&mut self) {
        let Some(rx) = &self.control else { return };
        let requests: Vec<_> = rx.try_iter().collect();
        for req in requests {
            let answer = self.control_command(&req.command);
            let _ = req.reply.send(answer);
        }
    }

    #[cfg(feature = "test-control")]
    fn control_command(&mut self, command: &str) -> String {
        let mut words = command.splitn(3, ' ');
        let verb = words.next().unwrap_or("");
        let arg = words.next().unwrap_or("");
        let rest = words.next().unwrap_or("");
        match (verb, arg) {
            ("status", _) => format!(
                "status={}|line={}|rx={}|tx={}|active={}|transfer={}|received={}|paste={}|bells={}|log={}|find={}|drop={}|login={}|words={}|notifications={}",
                self.status,
                self.session
                    .as_ref()
                    .map_or("none".into(), |s| s.line_mode()),
                self.rx,
                self.tx,
                self.active.len(),
                self.transfer.as_ref().map_or("none", |t| t.kind().label()),
                self.received.as_ref().map_or(0, Vec::len),
                self.paste
                    .as_ref()
                    .map_or("none".into(), |p| format!("{}/{}", p.sent(), p.len())),
                self.bells,
                self.log.as_ref().map_or("none".into(), |l| format!(
                    "{}:{}",
                    l.path().display(),
                    l.bytes()
                )),
                self.find.as_ref().map_or("closed".into(), |f| f.summary()),
                self.dropped_file
                    .as_ref()
                    .map_or("none".into(), |p| p.display().to_string()),
                if self.login.is_some() {
                    "running"
                } else {
                    "none"
                },
                self.words_seen,
                self.notifications,
            ),
            ("macro", n) => match n.parse::<usize>() {
                Ok(n @ 1..=10) => {
                    self.run_macro(n - 1);
                    self.status.clone()
                }
                _ => "error: macro 1-10".into(),
            },
            ("setting", "macro") => {
                let (n, text) = rest.split_once(' ').unwrap_or((rest, ""));
                match n.parse::<usize>() {
                    Ok(n @ 1..=10) => {
                        self.config.macros.resize(login::MACROS, String::new());
                        self.config.macros[n - 1] = text.replace("\\n", "\n");
                        self.save_config();
                        "ok".into()
                    }
                    _ => "error: setting macro N TEXT".into(),
                }
            }
            ("setting", "notify-words") => {
                self.config.notify_words = rest.to_string();
                self.save_config();
                "ok".into()
            }
            ("find", _) => {
                let text = command.split_once(' ').map_or("", |(_, t)| t);
                self.open_find();
                if let Some(f) = &mut self.find {
                    f.query = text.to_string();
                }
                self.find_step(None);
                self.find.as_ref().map_or(String::new(), |f| f.summary())
            }
            ("find-step", dir) => {
                self.find_step(Some(if dir == "newer" {
                    find::Direction::Newer
                } else {
                    find::Direction::Older
                }));
                let sel = self.selection.map(|s| s.ordered().0);
                format!(
                    "{}|at={}",
                    self.find.as_ref().map_or(String::new(), |f| f.summary()),
                    sel.map_or("none".into(), |p| format!("{},{}", p.row, p.gap))
                )
            }
            ("find-close", _) => {
                self.close_find();
                "ok".into()
            }
            ("drop", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.file_dropped(PathBuf::from(path));
                self.status.clone()
            }
            ("drop-send", proto) => {
                let kind = match proto {
                    "xmodem" => Some(Kind::XmodemSend),
                    "xmodem1k" => Some(Kind::Xmodem1kSend),
                    "punter" => Some(Kind::PunterSend),
                    "zmodem" => Some(Kind::ZmodemSend),
                    _ => None,
                };
                self.send_dropped(kind);
                self.status.clone()
            }
            ("window", w) => match (w.parse::<f32>(), rest.parse::<f32>()) {
                (Ok(w), Ok(h)) => {
                    self.ctx
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w, h)));
                    "ok".into()
                }
                _ => format!(
                    "size={:?}|maximized={}",
                    self.config.window_size, self.config.window_maximized
                ),
            },
            ("art", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.open_art(std::path::Path::new(path));
                self.status.clone()
            }
            ("png", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.save_png(std::path::Path::new(path));
                self.status.clone()
            }
            ("baud", rate) => {
                if let Ok(b) = rate.parse() {
                    self.config.baud = b;
                }
                format!(
                    "baud={}|queued={}",
                    self.config.baud,
                    self.display_queue.len()
                )
            }
            ("quit", _) => {
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                "ok".into()
            }
            ("log-sessions", on) => {
                self.config.log_sessions = on == "on";
                if !rest.is_empty() {
                    self.config.log_dir = Some(PathBuf::from(rest));
                }
                self.save_config();
                "ok".into()
            }
            ("bell", mode) => {
                if !mode.is_empty() {
                    self.config.bell = mode.to_string();
                }
                self.config.bell.clone()
            }
            ("screen", _) => {
                let rows = self.screen.viewport_rows();
                let text = self.machine.export(&rows, ExportFormat::Text);
                String::from_utf8_lossy(&text).trim_end().replace('\n', "|")
            }
            ("recv", "xmodem") => {
                self.start_receive(Kind::XmodemReceive);
                self.status.clone()
            }
            ("recv", "punter") => {
                self.start_receive(Kind::PunterReceive);
                self.status.clone()
            }
            ("recv", "multi") => {
                self.start_receive(Kind::MultiPunterReceive);
                self.status.clone()
            }
            ("recv", "ymodem" | "ymodem-g") => {
                self.start_receive(if arg == "ymodem" {
                    Kind::YmodemReceive
                } else {
                    Kind::YmodemGReceive
                });
                self.status.clone()
            }
            ("send-ymodem", _) => {
                let paths: Vec<PathBuf> = command
                    .split_once(' ')
                    .map_or("", |(_, p)| p)
                    .split('|')
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from)
                    .collect();
                self.start_batch_send(Kind::YmodemSend, &paths);
                self.status.clone()
            }
            ("send-multi", _) => {
                let paths: Vec<PathBuf> = command
                    .split_once(' ')
                    .map_or("", |(_, p)| p)
                    .split('|')
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from)
                    .collect();
                self.start_batch_send(Kind::MultiPunterSend, &paths);
                self.status.clone()
            }
            ("saved", _) => self
                .saved_files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("|"),
            ("recv", "zmodem") => {
                self.start_receive(Kind::ZmodemReceive);
                self.status.clone()
            }
            ("send", proto) => {
                let kind = match proto {
                    "punter" => Kind::PunterSend,
                    "xmodem1k" => Kind::Xmodem1kSend,
                    "zmodem" => Kind::ZmodemSend,
                    _ => Kind::XmodemSend,
                };
                self.start_send(kind, std::path::Path::new(rest));
                self.status.clone()
            }
            ("save", path) => {
                let full = if rest.is_empty() {
                    path.to_string()
                } else {
                    format!("{path} {rest}")
                };
                self.save_received(std::path::Path::new(&full));
                self.status.clone()
            }
            ("paste", _) => {
                // `paste TEXT`: like Paste to BBS with TEXT on the clipboard;
                // `\n` in TEXT is a line break.
                let text = format!("{arg} {rest}").trim_end().replace("\\n", "\n");
                self.start_paste(&text);
                self.status.clone()
            }
            ("type", _) => {
                let hex = format!("{arg} {rest}");
                let bytes: Result<Vec<u8>, _> = hex
                    .split_whitespace()
                    .map(|h| u8::from_str_radix(h, 16))
                    .collect();
                match bytes {
                    Ok(b) => {
                        self.send(&b);
                        format!("sent {}", b.len())
                    }
                    Err(e) => format!("error: {e}"),
                }
            }
            ("buffer-load", _) | ("buffer-save", _) | ("import", _) => {
                let path = std::path::PathBuf::from([arg, rest].join(" ").trim());
                match verb {
                    "buffer-load" => self.load_buffer(&path),
                    "buffer-save" => self.save_buffer(&path),
                    _ => self.import_entry(&path),
                }
                self.status.clone()
            }
            ("export", index) => match index.parse() {
                Ok(i) => {
                    self.export_entries(ExportScope::Entry(i), std::path::Path::new(rest));
                    self.status.clone()
                }
                Err(e) => format!("error: {e}"),
            },
            ("export-machine", id) => {
                let m = machines::resolve(id);
                self.export_entries(ExportScope::Machine(m), std::path::Path::new(rest));
                self.status.clone()
            }
            ("export-all", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.export_entries(ExportScope::All, std::path::Path::new(path));
                self.status.clone()
            }
            ("book", _) => self
                .config
                .address_book
                .iter()
                .map(|e| format!("{}={}:{}", e.name, e.address, e.port))
                .collect::<Vec<_>>()
                .join("|"),
            ("book-import-list", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.open_list(std::path::Path::new(path));
                match &self.import {
                    Some(l) => format!("boards={}", l.rows.len()),
                    None => self.status.clone(),
                }
            }
            ("import-list", _) => self.import.as_ref().map_or("none".into(), |l| {
                l.rows
                    .iter()
                    .map(|r| {
                        format!(
                            "{}={},{},{}",
                            r.board.name,
                            r.machine,
                            r.chosen,
                            r.blocked.as_deref().unwrap_or("ok")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("|")
            }),
            ("import-filter", _) => match &mut self.import {
                Some(l) => {
                    l.filter = command.split_once(' ').map_or("", |(_, f)| f).into();
                    format!("shown={}", l.shown().len())
                }
                None => "error: no list".into(),
            },
            ("import-tick", on) => match &mut self.import {
                Some(l) => {
                    l.choose_shown(on != "off");
                    format!("chosen={}", l.chosen())
                }
                None => "error: no list".into(),
            },
            ("import-machine", machine) => match &mut self.import {
                Some(l) => {
                    l.set_machine_of_chosen(machine);
                    format!("chosen={}", l.chosen())
                }
                None => "error: no list".into(),
            },
            ("import-add", _) => format!("added={}", self.finish_import()),
            ("prompt", _) => match &self.prompt {
                None => "none".into(),
                Some(ssh_prompt::Prompt::HostKey {
                    board, key, old, ..
                }) => {
                    format!("hostkey|{board}|{key}|changed={}", old.is_some())
                }
                Some(ssh_prompt::Prompt::Login { user, failed, .. }) => {
                    format!("login|{user}|failed={failed}")
                }
            },
            ("hostkey", answer) => match self.answer_host_key(answer == "trust") {
                Ok(()) => "ok".into(),
                Err(e) => format!("error: {e}"),
            },
            ("login", user) => {
                let login = (user != "-cancel").then(|| (user.to_string(), rest.to_string()));
                match self.answer_login(login) {
                    Ok(()) => "ok".into(),
                    Err(e) => format!("error: {e}"),
                }
            }
            ("book-check", _) => {
                self.check_boards(None);
                "checking".into()
            }
            ("book-status", _) => self
                .config
                .address_book
                .iter()
                .map(|e| {
                    let status = self
                        .probe
                        .status(&e.address, e.port)
                        .map_or("unchecked".into(), |s| format!("{s:?}"));
                    let called = self
                        .config
                        .last_called(&e.address, e.port)
                        .map_or("never".into(), |t| t.to_string());
                    format!("{}={status},{called}", e.name)
                })
                .collect::<Vec<_>>()
                .join("|"),
            ("buffer", _) => format!("buffer={}", self.buffer.len()),
            ("book-new", _) => {
                self.show_book = true;
                self.begin_edit(None);
                "editing new entry".into()
            }
            ("book-edit", index) => match index.parse() {
                Ok(i) => {
                    self.show_book = true;
                    self.selected = i;
                    self.begin_edit(Some(i));
                    "editing".into()
                }
                Err(e) => format!("error: {e}"),
            },
            ("draft-set", field) => match self.draft_set(field, rest) {
                Ok(()) => "ok".into(),
                Err(e) => format!("error: {e}"),
            },
            ("draft-screen", _) => {
                self.draft_use_screen();
                "ok".into()
            }
            ("draft-save", _) => match self.save_draft() {
                Ok(i) => format!("saved {i}"),
                Err(e) => format!("error: {e}"),
            },
            ("draft-cancel", _) => {
                self.edit = None;
                "ok".into()
            }
            ("draft", _) => match &self.edit {
                Some(e) => format!(
                    "index={:?}|name={}|address={}|port={}|fg={}|bg={}|echo={}|screenshot={}",
                    e.index,
                    e.entry.name,
                    e.entry.address,
                    e.port,
                    e.entry.foreground,
                    e.entry.background,
                    e.entry.echo,
                    e.entry.screenshot.len()
                ),
                None => "none".into(),
            },
            ("book-delete", index) => match index.parse() {
                Ok(i) => {
                    self.delete_entry(i);
                    self.status.clone()
                }
                Err(e) => format!("error: {e}"),
            },
            ("book-move", index) => match index.parse() {
                Ok(i) => {
                    self.move_entry(i, rest == "up");
                    format!("selected={}", self.selected)
                }
                Err(e) => format!("error: {e}"),
            },
            ("confirm", "delete") => {
                self.show_book = true;
                self.confirm = Some(Confirm::Delete(self.selected));
                "ok".into()
            }
            ("answer", choice) => {
                self.answer_confirm(choice);
                format!(
                    "confirm={:?}|show_book={}|editing={}",
                    self.confirm,
                    self.show_book,
                    self.edit.is_some()
                )
            }
            ("close", "book") => {
                // as if the window's close button was clicked
                if self.edit.is_some() {
                    self.confirm = Some(Confirm::UnsavedEdits);
                } else {
                    self.show_book = false;
                }
                format!("confirm={:?}", self.confirm)
            }
            ("select", "range") => {
                let n: Vec<usize> = rest
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect();
                if let [r0, g0, r1, g1] = n[..] {
                    self.selection = Some(Selection::new(Point::new(r0, g0), Point::new(r1, g1)));
                    "ok".into()
                } else {
                    "error: select range R0 G0 R1 G1".into()
                }
            }
            ("select", "word") => {
                let n: Vec<usize> = rest
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect();
                if let [r, c] = n[..] {
                    self.selection = Selection::word_at(&self.screen, r, c);
                    format!("{:?}", self.selection)
                } else {
                    "error: select word ROW COL".into()
                }
            }
            ("select", "screen") => {
                self.selection = Some(Selection::viewport(&self.screen));
                format!("{:?}", self.selection)
            }
            ("select", "none") => {
                self.selection = None;
                "ok".into()
            }
            // Reports what the copy commands would put on the clipboard,
            // without touching the user's clipboard.
            ("selection", "text") => self
                .selection_text()
                .map_or("none".into(), |t| t.replace('\n', "|")),
            ("selection", "petscii") => self.selection_native().map_or("none".into(), |b| {
                b.iter()
                    .map(|x| format!("{x:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
            ("selection", "seq") => {
                let path = std::path::PathBuf::from(rest);
                self.selection_seq = self.selection_native().unwrap_or_default();
                self.save_selection(&path);
                self.status.clone()
            }
            ("show", "book") => {
                self.show_book = true;
                "ok".into()
            }
            ("show", "keys") => {
                self.show_keys = true;
                "ok".into()
            }
            ("show", "settings") => {
                self.show_settings = true;
                "ok".into()
            }
            ("settings-machine", id) => {
                // As if this machine was picked in Settings.
                self.settings_machine = Some(machines::resolve(id));
                self.settings_machine.unwrap_or_default().into()
            }
            ("close", "settings") => {
                self.show_settings = false;
                "ok".into()
            }
            ("font", m) => {
                // `font MACHINE auto|builtin|PATH`: as if chosen in Settings.
                let m = machines::resolve(m);
                if rest.trim() == "auto" {
                    self.use_font_search(m);
                } else if rest.trim() == "builtin" {
                    self.use_builtin_font(m);
                } else {
                    self.choose_font(m, std::path::Path::new(rest.trim()));
                }
                format!(
                    "machine={}|font={}|note={}|error={}",
                    self.machine_id,
                    self.machine.font().is_some(),
                    self.font_info.long_note().replace('\n', " / "),
                    self.font_errors.get(m).map_or("none", String::as_str)
                )
            }
            ("charset", id) => {
                // As if connecting to an entry with this character set.
                self.apply_charset(id);
                format!(
                    "charset={}|font={}",
                    self.charset,
                    self.machine.font().map_or(0, |f| f.glyph_count())
                )
            }
            ("machine", id) => {
                // Switch profile without connecting (for testing).
                self.switch_machine(id);
                let (fg, bg) = machines::default_colours(&self.machine_id);
                self.machine.set_default_background(bg);
                self.machine.set_default_foreground(fg);
                self.reset_screen();
                self.screen.set_background(bg);
                self.machine_id.clone()
            }
            ("feed", _) => {
                // `feed PATH`: draw a file's bytes as if received.
                let path = [arg, rest].join(" ");
                match std::fs::read(path.trim()) {
                    Ok(data) => {
                        self.machine.feed(&data, &mut self.screen);
                        format!("fed {}", data.len())
                    }
                    Err(e) => format!("error: {e}"),
                }
            }
            ("select", index) => match index.parse() {
                Ok(i) => {
                    self.selected = i;
                    "ok".into()
                }
                Err(e) => format!("error: {e}"),
            },
            _ => format!("error: unknown command {command:?}"),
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

    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Terminal", |ui| {
                    if ui.button("Address Book…").clicked() {
                        self.show_book = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(self.session.is_some(), egui::Button::new("Disconnect"))
                        .clicked()
                    {
                        self.disconnect("Disconnected by user");
                        ui.close();
                    }
                    if self.machine.keymaps().len() > 1 {
                        ui.separator();
                        ui.label(format!("Keyboard ({})", self.machine.name()));
                        if self.keymap_radios(ui) {
                            self.save_config();
                        }
                    }
                    ui.separator();
                    if ui
                        .add_enabled(self.dialog.is_none(), egui::Button::new("Open art file…"))
                        .on_hover_text("Show a .seq, .ans or .vdt file, with its SAUCE details")
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::OpenArt);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Settings…").clicked() {
                        self.show_settings = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Edit", |ui| {
                    if ui
                        .add_enabled(
                            self.can_paste(),
                            egui::Button::new("Paste to BBS").shortcut_text("Alt+V"),
                        )
                        .clicked()
                    {
                        self.request_paste(ctx);
                        ui.close();
                    }
                    if ui
                        .add(egui::Button::new("Find…").shortcut_text("Alt+F"))
                        .clicked()
                    {
                        self.open_find();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.dialog.is_none(),
                            egui::Button::new("Save screen as PNG…"),
                        )
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::SavePng);
                        ui.close();
                    }
                    ui.separator();
                    let has = self.selection.is_some_and(|s| !s.is_empty());
                    let native = self.machine.native_format();
                    if let Some(a) = select::menu_items(ui, has, self.dialog.is_none(), native) {
                        self.selection_action(ctx, a);
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.weak(format!("Scale ({})", self.machine.name()));
                    let mut scale = self.config.scale_for(&self.machine_id);
                    for s in [1u8, 2, 3, 4, 5, 8] {
                        if ui.radio_value(&mut scale, s, format!("{s}×")).clicked() {
                            self.config.set_scale(&self.machine_id, s);
                            self.save_config();
                        }
                    }
                    ui.separator();
                    let g = self.machine.geometry();
                    if ui
                        .checkbox(
                            &mut self.config.fixed_screen,
                            format!("Fixed {}×{} screen", g.cols, g.rows),
                        )
                        .changed()
                    {
                        self.save_config();
                        self.rerender_active();
                    }
                    ui.separator();
                    if ui.button("Copy screen as text").clicked() {
                        let rows = self.screen.viewport_rows();
                        let text = self.machine.export(&rows, ExportFormat::Text);
                        ctx.copy_text(String::from_utf8_lossy(&text).into_owned());
                        self.status = "Screen copied as text.".into();
                        ui.close();
                    }
                });
                ui.menu_button("Transfer", |ui| {
                    let idle =
                        self.is_connected() && self.transfer.is_none() && self.dialog.is_none();
                    let item = |ui: &mut egui::Ui, enabled: bool, label: &str, keys: &str| {
                        ui.add_enabled(enabled, egui::Button::new(label).shortcut_text(keys))
                            .clicked()
                    };
                    if item(ui, idle, "Xmodem Receive", "Alt+R") {
                        self.start_receive(Kind::XmodemReceive);
                        ui.close();
                    }
                    let punter = self.machine.punter_transfers();
                    if punter && item(ui, idle, "Punter Receive", "Alt+P") {
                        self.start_receive(Kind::PunterReceive);
                        ui.close();
                    }
                    if punter && item(ui, idle, "Multi-Punter Receive", "Alt+M") {
                        self.start_receive(Kind::MultiPunterReceive);
                        ui.close();
                    }
                    if item(ui, idle, "Ymodem Receive", "Alt+B") {
                        self.start_receive(Kind::YmodemReceive);
                        ui.close();
                    }
                    if item(ui, idle, "Ymodem-G Receive", "") {
                        self.start_receive(Kind::YmodemGReceive);
                        ui.close();
                    }
                    if item(ui, idle, "Zmodem Receive", "Alt+Z") {
                        self.start_receive(Kind::ZmodemReceive);
                        ui.close();
                    }
                    ui.separator();
                    if item(ui, idle, "Xmodem Send…", "Alt+S") {
                        self.choose_send_file(ctx, Kind::XmodemSend);
                        ui.close();
                    }
                    if item(ui, idle, "Xmodem-1k Send…", "Alt+K") {
                        self.choose_send_file(ctx, Kind::Xmodem1kSend);
                        ui.close();
                    }
                    if punter && item(ui, idle, "Punter Send…", "Alt+U") {
                        self.choose_send_file(ctx, Kind::PunterSend);
                        ui.close();
                    }
                    if punter && item(ui, idle, "Multi-Punter Send…", "Alt+N") {
                        self.choose_send_file(ctx, Kind::MultiPunterSend);
                        ui.close();
                    }
                    if item(ui, idle, "Ymodem Send…", "Alt+T") {
                        self.choose_send_file(ctx, Kind::YmodemSend);
                        ui.close();
                    }
                    if item(ui, idle, "Zmodem Send…", "Alt+Y") {
                        self.choose_send_file(ctx, Kind::ZmodemSend);
                        ui.close();
                    }
                    ui.separator();
                    if item(
                        ui,
                        self.transfer.is_some(),
                        "Cancel Transfer",
                        "Alt+X / Esc",
                    ) {
                        self.cancel_transfer();
                        ui.close();
                    }
                    ui.separator();
                    let can_save = self.received.is_some() && self.dialog.is_none();
                    if item(ui, can_save, "Save Received File…", "Alt+W") {
                        self.choose_save_received(ctx);
                        ui.close();
                    }
                    let a = ui
                        .checkbox(
                            &mut self.config.prompt_after_receive,
                            "Prompt after receive",
                        )
                        .changed();
                    let b = ui
                        .checkbox(
                            &mut self.config.strip_xmodem_padding,
                            "Strip $1A padding from received files",
                        )
                        .changed();
                    if a || b {
                        self.save_config();
                    }
                });
                ui.menu_button("Buffer", |ui| {
                    if ui.button("Stash (copy session to buffer)").clicked() {
                        self.buffer = self.active.clone();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.buffer.is_empty(),
                            egui::Button::new("Replay (simulated)"),
                        )
                        .clicked()
                    {
                        self.start_replay();
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add_enabled(self.dialog.is_none(), egui::Button::new("Load…"))
                        .on_hover_text(format!(
                            "Load a {} into the buffer",
                            self.machine.native_format().file_kind
                        ))
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::LoadBuffer);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.buffer.is_empty() && self.dialog.is_none(),
                            egui::Button::new("Save…"),
                        )
                        .on_hover_text(format!(
                            "Save the buffer as a {}",
                            self.machine.native_format().file_kind
                        ))
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::SaveBuffer);
                        ui.close();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui
                        .button(format!("Keyboard: {}", self.machine.name()))
                        .clicked()
                    {
                        self.show_keys = true;
                        ui.close();
                    }
                    if ui.button("About NightCarrier").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                });
            });
        });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let g = self.machine.geometry();
                    ui.label(format!("{} {}:{}", self.machine.name(), g.cols, g.rows));
                    ui.separator();
                    ui.label(format!("Buffer: {}", self.buffer.len()));
                    ui.separator();
                    ui.label(format!("Active: {}", self.active.len()));
                    ui.separator();
                    ui.label(format!("Rx: {} | Tx: {}", self.rx, self.tx));
                    if let Some(s) = &self.session {
                        ui.separator();
                        ui.label(s.line_mode());
                    }
                    ui.separator();
                    ui.weak(self.font_info.short_note())
                        .on_hover_text(self.font_info.long_note());
                });
            });
        });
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
        // While maximised, keep the size to come back to.
        let changed = if maximized {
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
                area.show_rows(ui, cell.y, total, |ui, range| {
                    let size = vec2(cell.x * cols as f32, cell.y * range.len() as f32);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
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
                    whole.min,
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
        if let Some(a) = action {
            self.selection_action(ctx, a);
        }
    }

    /// Help → Keyboard: the current machine's special keys. Not modal, so
    /// it can stay open while typing.
    fn keys_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_keys;
        egui::Window::new(format!("Keyboard: {}", self.machine.name()))
            .id(egui::Id::new("keys-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("keys-grid")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Host");
                        ui.strong(self.machine.name());
                        ui.end_row();
                        for (host, machine) in self.machine.key_help() {
                            ui.monospace(*host);
                            ui.label(*machine);
                            ui.end_row();
                        }
                    });
            });
        self.show_keys = open;
    }

    fn about(&mut self, ctx: &egui::Context) {
        let mut open = self.show_about;
        egui::Window::new("About NightCarrier")
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(format!("NightCarrier v{}", env!("CARGO_PKG_VERSION")));
                ui.label("A multi-machine terminal for retro-computer BBSes.");
                ui.label("Machines: ");
                for (_, name) in machines::AVAILABLE {
                    ui.label(format!("  • {name}"));
                }
                ui.colored_label(
                    Color32::GRAY,
                    "Built-in fonts from Unscii (public domain) and Bedstead (CC0).",
                );
            });
        self.show_about = open;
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
        self.poll_network();
        self.probe.poll();
        #[cfg(feature = "test-control")]
        self.poll_control();
        self.poll_dialog();
        self.step_transfer(ctx);
        self.step_paste(ctx);
        self.step_replay(ctx);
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
            || self.dropped_file.is_some();
        if self.show_keys {
            self.keys_window(ctx);
        }
        if !modal && !ctx.wants_keyboard_input() {
            self.handle_keys(ctx);
        }
        let texture = self.texture(ctx);
        self.menu_bar(ctx);
        self.status_bar(ctx);
        if self.show_book {
            self.address_book(ctx, texture.as_ref());
        }
        self.find_bar(ctx);
        self.art_window(ctx);
        self.import_window(ctx);
        self.prompt_window(ctx);
        self.drop_window(ctx);
        if self.show_about {
            self.about(ctx);
        }
        if self.show_settings {
            self.settings(ctx);
        }
        self.terminal(ctx, texture.as_ref());
    }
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
    use super::{Kind, Protocol, Target, file_stem, kind_available, parse_target};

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
