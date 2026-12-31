//! Main window: session handling, menus, address book and terminal view.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Sense, TextureHandle, Vec2, vec2};
use nightcarrier_book::{Config, Entry, Protocol};
use nightcarrier_core::{ExportFormat, Key, KeyEvent, Machine, Mods, Screen};
use nightcarrier_sound::{Channel, music::Tune};
use nightcarrier_transfer::{Kind, Status, Transfer, kermit, multi, punter, ymodem};

use crate::dialogs::{self, ExportScope, Pending, Purpose};
use crate::downloads::{self, Autostart, Detector};
use crate::keys;
use crate::machines;
use crate::net::{Connection, NetEvent};
use crate::paste::Paste;
use crate::probe::Probe;
use crate::render::{self, Renderer};
use crate::saver::Saver;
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
mod mail;
mod menus;
mod modem;
mod notes;
mod open_with;
mod palette;
mod preview_offer;
mod rescue;
mod select;
mod session_text;
mod settings;
mod speech;
mod ssh_prompt;
mod terminal;
mod transfer;
mod unsaved;
mod updates;
use book::{Confirm, EditState, Preview};
use nightcarrier_core::{Point, Selection};
use select::SelAction;

/// After a cancelled or failed transfer (and after any Punter transfer),
/// discard input this long so leftover protocol bytes don't spill onto the
/// terminal as garbage.
const DRAIN_AFTER_ABORT: Duration = Duration::from_secs(2);

/// The most text that waits to be shown at the modem speed: past it the
/// board waits (CONN-16).
const MOST_QUEUED: usize = 1 << 20;

/// The most of a session kept as "Active", and how much goes at once when
/// there's more (CONN-16). The screen's own history is far shorter.
const MOST_ACTIVE: usize = 64 << 20;
const ACTIVE_STEP: usize = 8 << 20;

/// While less than this waits to be sent, a transfer hands over more.
const ROOM: usize = 64 * 1024;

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
    /// Telnet inside TLS (CONN-12).
    tls: bool,
    /// Telnet inside a WebSocket (CONN-13): `Some(true)` for `wss://`.
    websocket: Option<bool>,
    echo: bool,
    connected: bool,
    /// When the call got through, for the online timer and the board's
    /// call statistics (BOOK-18).
    since: Option<Instant>,
    /// Tests: time to add to the call's length, standing in for a long
    /// call (an `Instant` moved back past the computer's start panics on
    /// Windows).
    #[cfg(test)]
    ahead: Duration,
    /// Telnet codec when the entry asks for Telnet; `None` = raw bytes.
    telnet: Option<nightcarrier_telnet::Telnet>,
}

impl Session {
    /// How long the call has been through, if it has.
    fn online(&self) -> Option<Duration> {
        let t = self.since?.elapsed();
        #[cfg(test)]
        let t = t + self.ahead;
        Some(t)
    }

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
            None => match self.websocket {
                Some(true) => "wss".into(),
                Some(false) => "ws".into(),
                None => "raw".into(),
            },
            Some(t) => format!(
                "telnet{}{}",
                match (self.websocket, self.tls) {
                    (Some(true), _) => "+wss",
                    (Some(false), _) => "+ws",
                    (None, true) => "+tls",
                    (None, false) => "",
                },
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

/// Every window and bar that can be open over the terminal, with what each
/// holds. `blocks_typing` names each one, so a new window must say whether
/// keys still reach the board while it's open.
#[derive(Default)]
struct Windows {
    show_book: bool,
    /// A question from an SSH connection, waiting for the user.
    prompt: Option<ssh_prompt::Prompt>,
    /// A BBS list being imported (BOOK-13).
    import: Option<import::ImportList>,
    show_about: bool,
    show_settings: bool,
    show_keys: bool,
    /// View → Character Palette (KEY-04).
    show_palette: bool,
    /// View → Session Text (TERM-09), with the text it shows.
    session_text: Option<session_text::SessionText>,
    /// Terminal → Offline Mail (MAIL-02), with the board it shows.
    mail: Option<mail::Mail>,
    /// The board asked for an upload while mail replies wait (MAIL-03):
    /// the boards whose replies may go on this call (MAIL-04).
    rep_offer: Option<Vec<crate::mail::Waiting>>,
    /// The last connection that failed before it was made, to explain
    /// and offer another try.
    failure: Option<Failure>,
    /// The settings file had something wrong in it (SET-21).
    rescue: Option<rescue::Rescue>,
    /// The dial queue's setup window, while open.
    dial_setup: Option<dial::DialSetup>,
    /// The board-notes window is open, and its notes have unsaved changes.
    show_notes: bool,
    /// The find bar, when open (EDIT-09).
    find: Option<find::Find>,
    /// A file dropped on the window, waiting for a protocol (XFER-12).
    dropped_file: Option<PathBuf>,
    /// The screen you hung up on, offered as the board's preview
    /// (BOOK-19). Off line, so it never holds keys back.
    preview_offer: Option<preview_offer::PreviewOffer>,
}

impl Windows {
    /// A window is open that keeps keys from reaching the board.
    fn blocks_typing(&self) -> bool {
        let Windows {
            show_book,
            prompt,
            import,
            show_about,
            show_settings,
            show_keys: _,
            show_palette: _,
            session_text: _,
            mail: _,
            rep_offer,
            failure,
            rescue,
            dial_setup,
            show_notes: _,
            find: _,
            dropped_file,
            preview_offer: _,
        } = self;
        *show_book
            || *show_about
            || *show_settings
            || import.is_some()
            || prompt.is_some()
            || dropped_file.is_some()
            || rep_offer.is_some()
            || failure.is_some()
            || rescue.is_some()
            || dial_setup.is_some()
    }
}

pub struct App {
    config: Config,
    config_path: Option<PathBuf>,
    /// Saves the settings there; `None` when they're not to be saved.
    saver: Option<Saver>,
    /// Where settings and data are kept, when this copy is portable
    /// (SET-19), to say so in About.
    portable: Option<PathBuf>,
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
    /// The start of what may be a Kermit sender's first packet.
    kermit_spot: Vec<u8>,
    /// The BBS is waiting for a ZMODEM upload: ask for a file.
    zmodem_upload_wanted: bool,
    /// The upload in progress is this board's mail replies (MAIL-03).
    rep_upload: Option<(String, Vec<nightcarrier_qwk::Reply>)>,
    /// ZMODEM downloads saved during the current transfer, and the last
    /// save error.
    saved_files: Vec<PathBuf>,
    /// What waited to be sent when the transfer was last looked at.
    line_waiting: usize,
    /// The board the last download came from, for a mail packet in it
    /// (MAIL-04).
    saved_from: Option<crate::mail::Line>,
    /// Opening them in other programs (XFER-13).
    open_with: open_with::OpenWith,
    save_error: Option<String>,
    /// Received files that couldn't be saved, until they are (XFER-15).
    unsaved: Vec<unsaved::Unsaved>,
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
    manual_machine: String,
    manual_charset: String,
    /// Address-book list filter.
    book_filter: String,
    preview: Option<Preview>,
    /// Address-book entry being edited.
    edit: Option<EditState>,
    /// Pending yes/no question in the address book.
    confirm: Option<Confirm>,
    /// Mouse selection over the terminal (absolute rows).
    selection: Option<Selection>,
    /// `screen.dropped()` when last checked, to move the selection with the
    /// rows when old history is dropped.
    screen_dropped: u64,
    /// Bytes waiting for the "Save selection as SEQ" dialog.
    selection_seq: Vec<u8>,
    /// The update checker (SET-15).
    updates: updates::Updates,
    /// The machine Settings shows, if one other than the current was picked.
    settings_machine: Option<&'static str>,
    /// The theme last applied, to apply changes only once.
    applied_theme: Option<egui::Theme>,
    /// What the desktop says about its look (TERM-24).
    desktop: crate::desktop::Desktop,
    /// Keep flashing, blinking and animations down this frame (TERM-25).
    motion_reduced: bool,
    /// The motion last applied to egui's own animations.
    applied_motion: Option<bool>,
    /// With reduced motion, the bell shows in the status bar until then.
    bell_symbol_until: Option<Instant>,
    /// What the screen reader has been told (TERM-26).
    speech: speech::Speech,
    /// The character palette, worked out for the machine as set up.
    palette: Option<palette::Palette>,
    /// Where the terminal's top row was drawn, and its cell size, for the
    /// screen reader's text (TERM-26).
    terminal_origin: egui::Pos2,
    terminal_cell: egui::Vec2,
    /// The text size last applied (with the brand colours).
    applied_text_size: Option<u16>,
    /// The entry of the latest connection, for Try again.
    last_entry: Option<Entry>,
    /// Screens begun so far: tells a new one from the last scrolled on.
    screens: u64,
    /// Boards being called in turn until one answers.
    dial: Option<dial::DialQueue>,
    notes_dirty: bool,
    /// Show "F11 leaves full screen" until then.
    fullscreen_hint: Option<Instant>,
    /// Alt+Enter is a full screen key too: on Windows, where people expect
    /// it (TERM-27). Tests set it by hand.
    alt_enter: bool,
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
    /// Whether the last frame showed blinking text (for the whole-app
    /// tests).
    #[cfg(test)]
    blink_shown: bool,
    /// The screen flashes for the bell until then (TERM-12).
    bell_flash_until: Option<Instant>,
    /// When the bell last beeped (TERM-28).
    beeped: Option<Instant>,
    /// Plays sounds (TERM-28).
    audio: crate::audio::Audio,
    /// How far the modem sounds of a call have got (CONN-14).
    dialling: modem::Dialling,
    /// Where the board's tune stands (MACH-21).
    tune: Tune,
    /// Received text held back because it may be a tune: which and how
    /// much, and since when it's been that much.
    held: (Option<(u32, usize)>, Instant),
    /// Bells rung this run (for the control socket).
    bells: u64,
    /// Scroll the terminal to show this absolute row on the next frame.
    scroll_to_row: Option<usize>,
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
    /// The windows and bars that are open (and what they hold).
    windows: Windows,
}

/// How long the cursor stays on, then off, while blinking.
const CURSOR_BLINK: Duration = Duration::from_millis(400);
/// How long the screen flashes for the bell.
const BELL_FLASH: Duration = Duration::from_millis(150);
/// The most music waiting to be played, in seconds.
const MAX_MUSIC: f32 = 300.0;
/// Text that may be a tune is shown after this long without more of it.
const HOLD: Duration = Duration::from_millis(500);
/// A run of bells gives one beep in this long.
const BEEP_EVERY: Duration = Duration::from_millis(400);
/// How long the bell shows in the status bar instead, with reduced motion.
const BELL_SYMBOL: Duration = Duration::from_secs(2);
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
        let mut app = Self::with_config_path(cc, replay, Config::default_path());
        // Tests leave this unset, so the user's desktop never decides
        // their look.
        app.desktop = crate::desktop::Desktop::watch(&cc.egui_ctx);
        app.portable = nightcarrier_core::paths::portable_dir();
        app
    }

    /// [`App::new`] with the settings file at `config_path` (tests use a
    /// scratch folder, never the user's own settings).
    pub fn with_config_path(
        cc: &eframe::CreationContext<'_>,
        replay: Option<PathBuf>,
        config_path: Option<PathBuf>,
    ) -> Self {
        setup_context(&cc.egui_ctx);
        let (config, config_path, rescue) = rescue::open(config_path);
        let saver = config_path.clone().map(|p| {
            let ctx = cc.egui_ctx.clone();
            Saver::new(p, &config, move || ctx.request_repaint())
        });
        let audio = crate::audio::Audio::new(config.sound_volume);
        let machine_id = "c64".to_string();
        let (mut machine, font_info) =
            machines::create(&machine_id, config.font_choice(&machine_id));
        if let Some(&k) = config.keymaps.get(&machine_id) {
            machine.set_keymap(k);
        }
        let mut screen = machine.new_screen(config.fixed_screen);
        machine.feed(BANNER, &mut screen);
        let mut app = App {
            windows: Windows {
                rescue,
                ..Windows::default()
            },
            portable: None,
            config,
            config_path,
            saver,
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
            kermit_spot: Vec::new(),
            zmodem_upload_wanted: false,
            rep_upload: None,
            saved_files: Vec::new(),
            line_waiting: 0,
            saved_from: None,
            open_with: Default::default(),
            save_error: None,
            unsaved: Vec::new(),
            dialog: None,
            #[cfg(feature = "test-control")]
            control: crate::control::start(&cc.egui_ctx),
            drain_until: None,
            rx: 0,
            tx: 0,
            prev_mods: egui::Modifiers::NONE,
            #[cfg(test)]
            calls_made: 0,
            probe: Probe::default(),
            ctx: cc.egui_ctx.clone(),
            selected: 0,
            manual_host: String::new(),
            manual_port: "6400".into(),
            manual_protocol: Protocol::Raw,
            manual_user: String::new(),
            manual_machine: "c64".into(),
            manual_charset: String::new(),
            book_filter: String::new(),
            preview: None,
            edit: None,
            confirm: None,
            selection: None,
            screen_dropped: 0,
            selection_seq: Vec::new(),
            updates: updates::Updates::new(),
            settings_machine: None,
            applied_theme: None,
            desktop: crate::desktop::Desktop::default(),
            motion_reduced: false,
            applied_motion: None,
            bell_symbol_until: None,
            speech: speech::Speech::default(),
            palette: None,
            terminal_origin: egui::Pos2::ZERO,
            terminal_cell: egui::Vec2::splat(16.0),
            applied_text_size: None,
            last_entry: None,
            screens: 0,
            dial: None,
            notes_dirty: false,
            fullscreen_hint: None,
            alt_enter: cfg!(windows),
            font_errors: HashMap::new(),
            font_cache: HashMap::new(),
            paste: None,
            paste_requested: None,
            window_changed: None,
            cursor_activity: Instant::now(),
            #[cfg(test)]
            cursor_drawn: false,
            #[cfg(test)]
            blink_shown: false,
            bell_flash_until: None,
            beeped: None,
            audio,
            dialling: Default::default(),
            tune: Tune::default(),
            held: (None, Instant::now()),
            bells: 0,
            scroll_to_row: None,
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
                // The board may be one of those lost from the settings file
                // (SET-21), and need its encryption.
                let known = |e: &Entry| e.address.eq_ignore_ascii_case(host) && e.port == port;
                if app.windows.rescue.is_some()
                    && protocol.is_none()
                    && !app.config.address_book.iter().any(known)
                {
                    app.status = format!(
                        "Not calling {arg}: its settings may be among those that couldn't be read"
                    );
                    return app;
                }
                // An address-book entry for the same board brings its
                // machine, Telnet and colour settings.
                let mut entry = app
                    .config
                    .address_book
                    .iter()
                    .find(|e| known(e))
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
            // A mail packet opens in Offline Mail (MAIL-05).
            if crate::mail::is_packet(&path) {
                app.open_packet(&path);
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
        let Some(saver) = &self.saver else { return };
        saver.save(self.config.clone());
        // Tests read the file next; the program doesn't wait.
        #[cfg(test)]
        if let Some(why) = saver.wait() {
            self.status = format!("Failed to save config: {why}");
        }
    }

    fn reset_screen(&mut self) {
        self.selection = None;
        self.display_queue.clear();
        self.screen = self.machine.new_screen(self.config.fixed_screen);
        self.screens += 1;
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
        // A new call: the last one's preview offer goes unanswered.
        self.windows.preview_offer = None;
        self.open_with.withdraw();
        #[cfg(test)]
        {
            self.calls_made += 1;
        }
        self.disconnect("");
        self.replay = None;
        self.windows.failure = None;
        self.last_entry = Some(entry.clone());
        self.switch_machine(&entry.machine);
        self.use_screen_size(entry.screen_size());
        self.machine
            .set_font_source(machines::font_source(&self.config));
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
        } else if let Some(ws) = entry.websocket() {
            let wrap = crate::net::Wrap {
                tls: ws.secure.then(crate::tls::system_roots),
                websocket: Some(ws.url(entry.port)),
            };
            Connection::open_wrapped(entry.host(), entry.dial_port(), wrap, timeout, wake)
        } else if entry.tls {
            let wrap = crate::net::Wrap {
                tls: Some(crate::tls::system_roots()),
                websocket: None,
            };
            Connection::open_wrapped(entry.address.clone(), entry.port, wrap, timeout, wake)
        } else {
            Connection::open(entry.address.clone(), entry.port, timeout, wake)
        };
        self.dial_sounds(&entry);
        self.status = format!("Connecting to {}… (Alt+H to cancel)", entry.target());
        self.watcher = Watcher::default();
        self.login = login::AutoLogin::for_entry(&entry, ctx);
        // Boards' WebSockets carry Telnet; Minitel services' carry the page
        // itself, and would show Telnet's questions as text.
        let ws = entry.websocket().is_some();
        let telnet = if ws && self.machine_id == "minitel" {
            false
        } else {
            (entry.telnet || entry.tls || ws) && !entry.ssh
        };
        let telnet = telnet.then(|| {
            nightcarrier_telnet::Telnet::new(
                self.machine.telnet_terminal_type(),
                g.cols as u16,
                g.rows as u16,
            )
        });
        let websocket = entry.websocket().filter(|_| !entry.ssh).map(|ws| ws.secure);
        self.session = Some(Session {
            conn,
            name: entry.name,
            address: entry.address,
            port: entry.port,
            ssh: entry.ssh,
            tls: entry.tls && !entry.ssh,
            websocket,
            echo: entry.echo,
            connected: false,
            since: None,
            #[cfg(test)]
            ahead: Duration::ZERO,
            telnet,
        });
    }

    /// Choose the machine's screen size (TERM-22): `size` if it offers it,
    /// else its own. The next `reset_screen` builds the screen at it.
    pub(super) fn use_screen_size(&mut self, size: Option<(usize, usize)>) {
        let sizes = self.machine.screen_sizes();
        let Some(&own) = sizes.first() else {
            return;
        };
        let chosen = size
            .map(|(cols, rows)| nightcarrier_core::Geometry { cols, rows })
            .filter(|g| sizes.contains(g))
            .unwrap_or(own);
        self.machine.set_screen_size(chosen);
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
        self.windows.dropped_file = None;
        self.windows.rep_offer = None;
        self.transfer = None;
        // An upload of mail replies cut short didn't send them.
        self.rep_upload = None;
        self.zmodem_detect.reset();
        self.paste = None;
        // Dropping an open question answers "no".
        self.windows.prompt = None;
        self.login = None;
        self.stop_music();
        self.stop_modem();
        if let Some(mut s) = self.session.take() {
            s.conn.close();
            self.count_call_time(&s);
            if !why.is_empty() {
                self.status = why.to_string();
            }
        }
        self.end_log();
    }

    /// Stop the board's tune and forget the rest of it.
    fn stop_music(&mut self) {
        self.audio.stop(Channel::Music);
        self.tune = Tune::default();
    }

    /// Add an ended call's time on the line to its board's statistics.
    fn count_call_time(&mut self, s: &Session) {
        if let Some(t) = s.online() {
            let seconds = t.as_secs();
            self.config.record_call_time(&s.address, s.port, seconds);
            self.save_config();
        }
    }

    /// How long the current call has been through, if it has.
    pub(super) fn online_for(&self) -> Option<Duration> {
        self.session.as_ref()?.online()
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
        if self.display_queue.len() > MOST_QUEUED {
            return; // show_queued() makes room, and asks for more frames
        }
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
                    session.since = Some(Instant::now());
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
                        // As `can_start_transfer`: a paste would type into
                        // it. The board offers again.
                        let free = self.paste.is_none() && self.dialog.is_none();
                        if !free {
                            self.punter_spot = multi::HeaderParser::default();
                            self.kermit_spot.clear();
                        }
                        if found.is_none()
                            && free
                            && self.config.multi_punter_auto
                            && self.machine.punter_transfers()
                            && let Some((header, at)) = multi::spot(&mut self.punter_spot, &bytes)
                        {
                            shown = at;
                            batch = Some(header);
                        }
                        // A Kermit sender's first packet (XFER-14).
                        let mut kermit = None;
                        if found.is_none()
                            && free
                            && batch.is_none()
                            && self.config.kermit_auto
                            && let Some((rest, at)) = kermit::spot(&mut self.kermit_spot, &bytes)
                        {
                            shown = at;
                            kermit = Some(rest);
                        }
                        self.active.extend_from_slice(&bytes[..shown]);
                        if self.active.len() > MOST_ACTIVE + ACTIVE_STEP {
                            self.active.drain(..self.active.len() - MOST_ACTIVE);
                        }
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
                            machines::feed(
                                self.machine.as_mut(),
                                &bytes[..shown],
                                &mut self.screen,
                            );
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
                        if let Some(rest) = kermit {
                            let (mut t, _) = Transfer::kermit_receive(now);
                            outgoing.extend(t.on_bytes(&rest, now));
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
            self.rep_upload = None;
            // Never got through: explain, and offer another try.
            if failed
                && !self.session.as_ref().is_some_and(|s| s.connected)
                && let Some(entry) = self.last_entry.clone()
            {
                self.windows.failure = Some(Failure {
                    entry,
                    why: why.clone(),
                });
            }
            if let Some(s) = self.session.take() {
                self.count_call_time(&s);
            }
            self.windows.prompt = None;
            self.login = None;
            self.windows.dropped_file = None;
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
            machines::feed(self.machine.as_mut(), bytes, &mut self.screen);
            // What's shown is what's logged.
            if let Some(log) = &mut self.log {
                let _ = log.write(bytes);
            }
        }
    }

    // ---------------------------------------------------------- transfers

    /// Alt+H: hang up, and stop a dial queue.
    fn hang_up(&mut self) {
        self.offer_preview();
        let queue = self.stop_dial();
        if self.session.is_some() {
            self.disconnect(if queue {
                "Disconnected by user; dial queue stopped"
            } else {
                "Disconnected by user"
            });
        } else {
            // A goodbye tune plays on after the board hangs up.
            self.stop_music();
            self.stop_modem();
            if queue {
                self.status = "Dial queue stopped.".into();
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
            machines::feed(
                self.machine.as_mut(),
                &r.data[r.pos..target],
                &mut self.screen,
            );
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
        machines::feed(self.machine.as_mut(), &data, &mut self.screen);
        self.active = data;
        // Its bells have rung and its tunes have played already.
        self.machine.take_bell();
        self.machine.take_music();
    }

    // ----------------------------------------------------------------- UI

    fn texture(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        let font = self.machine.font()?;
        let prefix = format!("{}|{}|", self.machine_id, self.charset);
        let key = format!("{prefix}{}", self.machine.font_generation());
        if !self.textures.contains_key(&key) {
            // A board's CTerm fonts changed the drawing: drop the old one.
            self.textures.retain(|k, _| !k.starts_with(&prefix));
            let tex = render::font_texture(ctx, &key, font);
            self.textures.insert(key.clone(), tex);
        }
        self.textures.get(&key).cloned()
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
            machines::feed(self.machine.as_mut(), &bytes, &mut self.screen);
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

    /// Play the tunes the board sent (MACH-21), after those still playing.
    fn play_music(&mut self) {
        for string in self.machine.take_music() {
            if !self.config.ansi_music {
                continue;
            }
            let room = MAX_MUSIC - self.audio.left(Channel::Music);
            let steps = self.tune.play(&string, room);
            if !steps.is_empty() {
                self.audio.play(Channel::Music, steps);
            }
        }
    }

    /// `CSI M` starts a tune or deletes a line, and the machine holds the
    /// text after it until it can tell. When no more comes, it was a line.
    fn show_held(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let held = self.machine.held();
        if held != self.held.0 {
            self.held = (held, now);
        }
        if held.is_none() {
            return;
        }
        let waited = now - self.held.1;
        if waited < HOLD {
            ctx.request_repaint_after(HOLD - waited);
        } else {
            self.machine.show_held(&mut self.screen);
            self.held.0 = None;
        }
    }

    /// The board rang the bell: beep (TERM-28), flash the screen, and ask for attention
    /// when the window is in the background (TERM-12). A burst of bells
    /// gives one flash. With reduced motion (TERM-25) a bell shows in the
    /// status bar instead of the flash.
    fn ring_bell(&mut self, ctx: &egui::Context) {
        self.bells += 1;
        if self.config.bell == "off" {
            return;
        }
        let now = Instant::now();
        if self.config.bell_sound && self.beeped.is_none_or(|t| now >= t + BEEP_EVERY) {
            self.beeped = Some(now);
            self.audio.play(Channel::Bell, nightcarrier_sound::bell());
        }
        if self.motion_reduced {
            let showing = self.bell_symbol_until.is_some_and(|t| now < t);
            self.bell_symbol_until = Some(now + BELL_SYMBOL);
            ctx.request_repaint_after(BELL_SYMBOL);
            if showing {
                return;
            }
        } else {
            if self.bell_flash_until.is_some_and(|t| now < t + BELL_FLASH) {
                return;
            }
            self.bell_flash_until = Some(now + BELL_FLASH);
            ctx.request_repaint_after(BELL_FLASH);
        }
        if !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }

    /// Is the bell showing in the status bar (reduced motion)?
    fn bell_symbol_shown(&self) -> bool {
        self.bell_symbol_until.is_some_and(|t| Instant::now() < t)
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
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Old scrollback was dropped: keep the selection on the same text.
        let dropped = self.screen.dropped();
        if dropped > self.screen_dropped {
            let rows = (dropped - self.screen_dropped) as usize;
            self.selection = self.selection.and_then(|s| s.shifted_up(rows));
            if let Some(f) = &mut self.windows.find {
                f.shift_up(rows);
            }
            self.scroll_to_row = self.scroll_to_row.and_then(|r| r.checked_sub(rows));
        }
        self.screen_dropped = dropped;
        // egui's own Light / Dark looks, chosen or the desktop's (TERM-24).
        let theme =
            crate::desktop::resolve(&self.config.theme, self.desktop.theme(), ctx.system_theme());
        if self.applied_theme != Some(theme) {
            ctx.set_theme(egui::ThemePreference::from(theme));
            self.applied_theme = Some(theme);
        }
        // Reduced motion (TERM-25): egui's own animations too.
        self.motion_reduced =
            crate::desktop::reduce_motion(&self.config.motion, self.desktop.reduce_motion());
        if self.applied_motion != Some(self.motion_reduced) {
            let reduced = self.motion_reduced;
            let usual = egui::Style::default();
            ctx.all_styles_mut(|style| {
                if reduced {
                    style.animation_time = 0.0;
                    style.scroll_animation = egui::style::ScrollAnimation::none();
                } else {
                    style.animation_time = usual.animation_time;
                    style.scroll_animation = usual.scroll_animation;
                }
            });
            self.applied_motion = Some(reduced);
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
        self.play_music();
        self.step_modem(ctx);
        self.show_held(ctx);
        self.track_window(ctx);
        // Quitting during a call: count its time so far (BOOK-18).
        if ctx.input(|i| i.viewport().close_requested())
            && let Some(s) = &mut self.session
            && let Some(t) = s.online()
        {
            // Counted from here on if the quit doesn't happen.
            s.since = Some(Instant::now());
            #[cfg(test)]
            {
                s.ahead = Duration::ZERO;
            }
            let (address, port) = (s.address.clone(), s.port);
            self.config.record_call_time(&address, port, t.as_secs());
            self.save_config();
        }
        // The online timer ticks once a second.
        if let Some(t) = self.online_for() {
            ctx.request_repaint_after(Duration::from_millis(1000 - t.subsec_millis() as u64));
        }
        self.poll_drops(ctx);
        self.poll_keyring();
        if let Some(why) = self.saver.as_ref().and_then(Saver::failure) {
            self.status = format!("Failed to save config: {why}");
        }
        if self.is_connected() {
            self.step_login();
        }
        let modal = self.windows.blocks_typing();
        // Full screen works everywhere, whatever window is open.
        if self.fullscreen_key(ctx) {
            self.toggle_fullscreen(ctx);
        }
        // Esc closes the find bar, and goes no further: egui takes the
        // focus off the find field on Esc before the bar sees the key, so
        // the terminal would otherwise send it to the board.
        if self.windows.find.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_find();
        }
        if self.windows.show_keys {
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
        if !full || self.transfer.is_some() || self.dial.is_some() || self.bell_symbol_shown() {
            self.status_bar(ctx);
        }
        if self.windows.show_book {
            self.address_book(ctx, texture.as_ref());
        }
        self.find_bar(ctx);
        self.art_window(ctx);
        self.import_window(ctx);
        self.prompt_window(ctx);
        self.drop_window(ctx);
        self.failure_window(ctx);
        self.rescue_window(ctx);
        self.preview_offer_window(ctx);
        self.dial_window(ctx);
        self.notes_window(ctx);
        self.palette_window(ctx, texture.as_ref());
        self.session_text_window(ctx);
        self.mail_window(ctx);
        self.rep_offer_window(ctx);
        self.unsaved_window(ctx);
        self.fullscreen_hint(ctx);
        self.update_question(ctx);
        self.update_window(ctx);
        if self.windows.show_about {
            self.about(ctx);
        }
        if self.windows.show_settings {
            self.settings(ctx);
        }
        self.terminal(ctx, texture.as_ref());
        self.accessibility(ctx);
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

/// `host:port`, `telnet://host[:port]`, `telnets://host[:port]`,
/// `ssh://[user@]host[:port]`, or a WebSocket URL (`ws://`, `wss://`),
/// whose host is the whole URL without its port.
fn parse_target(arg: &str) -> Option<Target> {
    if let Some(ws) = nightcarrier_book::WebSocketAddress::parse(arg) {
        let usual = if ws.secure { 443 } else { 80 };
        let port = ws.port.unwrap_or(usual);
        let address = nightcarrier_book::WebSocketAddress { port: None, ..ws };
        let url = address.url(port);
        // The URL with its port taken back out: `wss://host/path`.
        let host = url.replacen(&format!(":{port}/"), "/", 1);
        return Some(Target {
            protocol: Some(Protocol::WebSocket),
            user: String::new(),
            host,
            port,
        });
    }
    let (protocol, rest) = if let Some(r) = arg.strip_prefix("telnet://") {
        (Some(Protocol::Telnet), r)
    } else if let Some(r) = arg.strip_prefix("telnets://") {
        (Some(Protocol::TelnetTls), r)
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
        None => (rest, protocol?.usual_port()),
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
        assert_eq!(
            parse_target("telnets://bbs.example.org"),
            t(Some(Protocol::TelnetTls), "", "bbs.example.org", 992)
        );
        assert_eq!(
            parse_target("wss://bbs.example.org:11235/telnet"),
            t(
                Some(Protocol::WebSocket),
                "",
                "wss://bbs.example.org/telnet",
                11235
            )
        );
        assert_eq!(
            parse_target("ws://bbs.example.org"),
            t(Some(Protocol::WebSocket), "", "ws://bbs.example.org/", 80)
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
