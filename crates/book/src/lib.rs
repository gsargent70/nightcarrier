#![forbid(unsafe_code)]
//! Address book and configuration.
//!
//! Address-book entries use the `.ccgbbs` JSON format, so entries can be
//! exchanged with other C64 terminal programs that read it. NightCarrier's
//! own fields (`machine`, `telnet`, `charset`) are written only when they
//! differ from the default, so C64 entries stay byte-compatible.

use std::io;
use std::path::{Path, PathBuf};

pub mod file;
pub mod guide;
pub mod lists;
pub mod rescue;
pub mod shared;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};

fn v1() -> String {
    "1".into()
}
fn c64() -> String {
    "c64".into()
}
fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}
fn is_zero_u64(n: &u64) -> bool {
    *n == 0
}
fn is_false(b: &bool) -> bool {
    !*b
}
fn is_zero(n: &u32) -> bool {
    *n == 0
}
fn text_size_default() -> u16 {
    100
}
fn is_text_size_default(n: &u16) -> bool {
    *n == 100
}
fn dial_rounds_default() -> u8 {
    10
}
fn is_dial_rounds_default(n: &u8) -> bool {
    *n == dial_rounds_default()
}
fn dial_pause_default() -> u16 {
    30
}
fn is_dial_pause_default(n: &u16) -> bool {
    *n == dial_pause_default()
}
fn connect_timeout_default() -> u16 {
    30
}
fn is_connect_timeout_default(n: &u16) -> bool {
    *n == connect_timeout_default()
}
/// The connect timeout's range in Settings, in seconds (CONN-11).
pub const CONNECT_TIMEOUT_RANGE: std::ops::RangeInclusive<u16> = 5..=300;
fn is_c64(m: &str) -> bool {
    m == "c64"
}
fn fg_default() -> u8 {
    15
}
fn cols_default() -> u16 {
    40
}

/// One BBS entry (`.ccgbbs` compatible).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(default = "v1")]
    pub address_book_entry: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub address: String,
    pub port: u16,
    #[serde(default)]
    pub background: u8,
    #[serde(default = "fg_default")]
    pub foreground: u8,
    #[serde(default)]
    pub echo: bool,
    #[serde(default = "cols_default")]
    pub columns: u16,
    /// Base64 of a native screen stream (PETSCII for the C64).
    #[serde(default)]
    pub screenshot: String,
    /// Machine profile id. NightCarrier's own field.
    #[serde(default = "c64", skip_serializing_if = "is_c64")]
    pub machine: String,
    /// Speak Telnet (RFC 854) instead of a raw byte stream. NightCarrier's
    /// own field; written only when true.
    #[serde(default, skip_serializing_if = "is_false")]
    pub telnet: bool,
    /// Character set for machines that offer a choice (e.g. `"pc"` for an
    /// Amiga board drawn with IBM PC characters). NightCarrier's own field;
    /// written only when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub charset: String,
    /// Connect over SSH (it takes precedence over `telnet`). NightCarrier's
    /// own field; written only when true.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ssh: bool,
    /// Telnet inside TLS ("telnets", CONN-12). Always with `telnet`.
    /// NightCarrier's own field; written only when true.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tls: bool,
    /// The screen size for machines that offer a choice (TERM-22), as
    /// `COLSxROWS` (`"132x37"`); empty is the machine's own. NightCarrier's
    /// own field; written only when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub screen_size: String,
    /// The SSH user name; empty means "ask when connecting". The password
    /// is never stored. NightCarrier's own field; written only when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ssh_user: String,
    /// Auto-login (CONN-05): the user name sent for `{user}`.
    /// NightCarrier's own field; written only when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub login_user: String,
    /// Auto-login steps: wait for a prompt, then send a reply.
    /// NightCarrier's own field; written only when there are steps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub login_steps: Vec<LoginStep>,
    /// The auto-login password is kept in the desktop's keyring (CONN-08),
    /// never in this file. NightCarrier's own field; written only when true.
    #[serde(default, skip_serializing_if = "is_false")]
    pub login_keyring: bool,
    /// The user's own notes on the board (their handle, login hints,
    /// doors worth trying), unlike `description`, which describes the
    /// board and comes from lists. NightCarrier's own field; written only
    /// when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// One auto-login step: when `wait` appears (ignoring case, colours and
/// escape codes), send `send`. In `send`, `{user}` is the entry's login
/// user, `{password}` the password from the keyring, and a line break is
/// RETURN. An empty `wait` sends straight away.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginStep {
    #[serde(default)]
    pub wait: String,
    #[serde(default)]
    pub send: String,
}

impl LoginStep {
    pub fn new(wait: &str, send: &str) -> Self {
        LoginStep {
            wait: wait.into(),
            send: send.into(),
        }
    }

    /// The usual two steps: user name, then password.
    pub fn defaults() -> Vec<LoginStep> {
        vec![
            LoginStep::new("name", "{user}\n"),
            LoginStep::new("password", "{password}\n"),
        ]
    }
}

/// How an entry connects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// A plain byte stream (PETSCII boards, tcpser).
    Raw,
    Telnet,
    /// Telnet inside TLS (CONN-12), usually on port 992.
    TelnetTls,
    /// Telnet inside a WebSocket (CONN-13): the address is a `ws://` or
    /// `wss://` URL.
    WebSocket,
    Ssh,
}

impl Protocol {
    pub const ALL: [Protocol; 5] = [
        Protocol::Raw,
        Protocol::Telnet,
        Protocol::TelnetTls,
        Protocol::WebSocket,
        Protocol::Ssh,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Raw => "Raw",
            Protocol::Telnet => "Telnet",
            Protocol::TelnetTls => "Telnet over TLS",
            Protocol::WebSocket => "WebSocket",
            Protocol::Ssh => "SSH",
        }
    }

    /// The port boards usually answer this protocol on.
    pub fn usual_port(self) -> u16 {
        match self {
            Protocol::Raw | Protocol::Telnet => 23,
            Protocol::TelnetTls => 992,
            Protocol::WebSocket => 443,
            Protocol::Ssh => 22,
        }
    }
}

/// A `ws://` or `wss://` address, split up (CONN-13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSocketAddress {
    /// `wss://`: the WebSocket runs inside TLS.
    pub secure: bool,
    pub host: String,
    /// A port written in the address (`wss://host:11235/`).
    pub port: Option<u16>,
    /// The path, starting with `/`.
    pub path: String,
}

impl WebSocketAddress {
    /// Read `ws://host[:port][/path]` or `wss://…`; `None` for anything
    /// else (including a bad port).
    pub fn parse(address: &str) -> Option<WebSocketAddress> {
        let address = address.trim();
        let lower = address.to_ascii_lowercase();
        let (secure, rest) = if lower.starts_with("wss://") {
            (true, &address[6..])
        } else if lower.starts_with("ws://") {
            (false, &address[5..])
        } else {
            return None;
        };
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = match authority.strip_prefix('[') {
            // An IPv6 address: [::1]:port
            Some(v6) => {
                let (h, after) = v6.split_once(']')?;
                let port = match after.strip_prefix(':') {
                    Some(p) => Some(p.parse().ok()?),
                    None if after.is_empty() => None,
                    None => return None,
                };
                (h, port)
            }
            None => match authority.rsplit_once(':') {
                Some((h, p)) => (h, Some(p.parse().ok()?)),
                None => (authority, None),
            },
        };
        (!host.is_empty() && !host.contains(char::is_whitespace)).then(|| WebSocketAddress {
            secure,
            host: host.to_string(),
            port,
            path: path.to_string(),
        })
    }

    /// The URL to ask for, with `port` unless the address names its own.
    pub fn url(&self, port: u16) -> String {
        let scheme = if self.secure { "wss" } else { "ws" };
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!(
            "{scheme}://{host}:{}{}",
            self.port.unwrap_or(port),
            self.path
        )
    }
}

impl Entry {
    pub fn new(name: &str, address: &str, port: u16) -> Self {
        Entry {
            address_book_entry: v1(),
            name: name.into(),
            description: String::new(),
            address: address.into(),
            port,
            background: 0,
            foreground: fg_default(),
            echo: false,
            columns: cols_default(),
            screenshot: String::new(),
            machine: c64(),
            telnet: false,
            charset: String::new(),
            ssh: false,
            tls: false,
            screen_size: String::new(),
            ssh_user: String::new(),
            login_user: String::new(),
            login_steps: Vec::new(),
            login_keyring: false,
            notes: String::new(),
        }
    }

    /// The keyring account for this entry's auto-login password:
    /// `host:port user`.
    pub fn keyring_account(&self) -> String {
        format!(
            "{} {}",
            board_key(&self.address, self.port),
            self.login_user.trim()
        )
    }

    pub fn protocol(&self) -> Protocol {
        if self.ssh {
            Protocol::Ssh
        } else if self.websocket().is_some() {
            Protocol::WebSocket
        } else if self.tls {
            Protocol::TelnetTls
        } else if self.telnet {
            Protocol::Telnet
        } else {
            Protocol::Raw
        }
    }

    pub fn set_protocol(&mut self, p: Protocol) {
        self.ssh = p == Protocol::Ssh;
        self.tls = p == Protocol::TelnetTls;
        self.telnet = matches!(
            p,
            Protocol::Telnet | Protocol::TelnetTls | Protocol::WebSocket
        );
        // The address says whether it's a WebSocket.
        match (p == Protocol::WebSocket, self.websocket()) {
            (true, None) => {
                let host = self.address.trim().trim_end_matches('/');
                self.address = format!("wss://{host}/");
            }
            (false, Some(ws)) => self.address = ws.host,
            _ => {}
        }
    }

    /// The chosen screen size as `(columns, rows)`, if one is set and
    /// reads as `COLSxROWS` (TERM-22).
    pub fn screen_size(&self) -> Option<(usize, usize)> {
        let (c, r) = self.screen_size.trim().split_once(['x', 'X', '×'])?;
        Some((c.trim().parse().ok()?, r.trim().parse().ok()?))
    }

    /// The entry's WebSocket address, if it has one (CONN-13).
    pub fn websocket(&self) -> Option<WebSocketAddress> {
        WebSocketAddress::parse(&self.address)
    }

    /// The host to connect to: the address, or a WebSocket address's host.
    pub fn host(&self) -> String {
        match self.websocket() {
            Some(ws) => ws.host,
            None => self.address.trim().to_string(),
        }
    }

    /// Where the entry calls, for people: `host:port`, or a WebSocket
    /// address's URL.
    pub fn target(&self) -> String {
        match self.websocket() {
            Some(ws) => ws.url(self.port),
            None => format!("{}:{}", self.address.trim(), self.port),
        }
    }

    /// The port to connect to: a port written in a WebSocket address wins.
    pub fn dial_port(&self) -> u16 {
        self.websocket().and_then(|ws| ws.port).unwrap_or(self.port)
    }

    pub fn screenshot_bytes(&self) -> Result<Vec<u8>, base64::DecodeError> {
        B64.decode(self.screenshot.trim())
    }

    pub fn set_screenshot(&mut self, native: &[u8]) {
        self.screenshot = B64.encode(native);
    }

    /// Parse a `.ccgbbs` file.
    pub fn from_ccgbbs(json: &str) -> serde_json::Result<Entry> {
        serde_json::from_str(json)
    }

    /// Serialise as a `.ccgbbs` file.
    /// Check the fields a connection needs. Returns a user-facing message.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Name is required.".into());
        }
        if self.address.trim().is_empty() {
            return Err("Address is required.".into());
        }
        if self.address.trim().contains(char::is_whitespace) {
            return Err("Address can't contain spaces.".into());
        }
        if self.port == 0 {
            return Err("Port must be 1–65535.".into());
        }
        Ok(())
    }

    pub fn to_ccgbbs(&self) -> String {
        serde_json::to_string(self).expect("entry serialises")
    }
}

/// Starter address book (BOOK-17): a few public C64 BBSes, then one for
/// each of the other machines most boards are for, all answering when
/// chosen (December 2026). No art. The colours are each machine's usual
/// ones (the app's `machines::default_colours`; a test there checks).
pub fn default_book() -> Vec<Entry> {
    let board =
        |name: &str, address: &str, port: u16, machine: &str, telnet: bool, fg: u8, bg: u8| {
            let mut e = Entry::new(name, address, port);
            e.machine = machine.into();
            e.telnet = telnet;
            (e.foreground, e.background) = (fg, bg);
            e
        };
    vec![
        Entry::new("Antidote", "antidote.triad.se", 64128),
        Entry::new("Boar's Head Tavern", "byob.hopto.org", 64128),
        Entry::new("RetroCampus", "bbs.retrocampus.com", 6510),
        Entry::new("The Hidden", "the-hidden.hopto.org", 64128),
        // Synchronet's home board.
        board("Vertrauen", "vert.synchro.net", 23, "ansi", true, 7, 0),
        board(
            "Atari BBS Gateway",
            "ataribbs.ddns.net",
            6502,
            "atari",
            false,
            0x0A,
            0x94,
        ),
        board(
            "Digital Highway",
            "digitalhighway.com.se",
            1084,
            "amiga",
            true,
            7,
            0,
        ),
        board(
            "Captain's Quarters BBS",
            "cqbbs.ddns.net",
            6502,
            "apple2-80",
            false,
            2,
            0,
        ),
        board(
            "DarkForce! BBS",
            "darkforce-bbs.dyndns.org",
            1040,
            "atarist",
            false,
            3,
            0,
        ),
        // The Prestel-style Viewdata service.
        board("Telstar", "glasstty.com", 6502, "viewdata", false, 7, 0),
        // The way in to most of today's Minitel services.
        board("MiniPAVI", "go.minipavi.fr", 516, "minitel", false, 7, 0),
        // Lays itself out for the CoCo's 32 × 16 screen.
        board("COCONet", "coconet.ddns.net", 6809, "coco", true, 9, 1),
    ]
}

fn yes() -> bool {
    true
}
fn version_default() -> u32 {
    1
}
fn scale_default() -> u8 {
    2
}

/// Persistent settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "version_default")]
    pub version: u32,
    /// Scale for machines without their own entry in `scales`.
    #[serde(default = "scale_default")]
    pub scale: u8,
    /// Scale per machine profile, e.g. `{"ansi": 1}`.
    #[serde(default)]
    pub scales: std::collections::BTreeMap<String, u8>,
    /// Keymap index per machine profile, e.g. `{"c64": 0}`.
    #[serde(default)]
    pub keymaps: std::collections::BTreeMap<String, usize>,
    /// Fixed-screen mode instead of scrollback.
    #[serde(default)]
    pub fixed_screen: bool,
    #[serde(default)]
    pub prompt_after_receive: bool,
    /// Strip trailing XMODEM `$1A` padding from received files.
    #[serde(default = "yes")]
    pub strip_xmodem_padding: bool,
    /// Where ZMODEM downloads are saved (otherwise the desktop's
    /// Downloads folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_dir: Option<PathBuf>,
    /// Start a ZMODEM download when the BBS begins one, and offer an
    /// upload when it waits for one.
    #[serde(default = "yes")]
    pub zmodem_auto: bool,
    /// Start a Multi-Punter download when a C64 board sends a batch
    /// header (XFER-10).
    #[serde(default = "yes")]
    pub multi_punter_auto: bool,
    /// Start a Kermit download when the board starts sending one (XFER-14).
    #[serde(default = "yes")]
    pub kermit_auto: bool,
    /// Explicit C64 character ROM path (otherwise searched).
    #[serde(default)]
    pub c64_chargen: Option<PathBuf>,
    /// Explicit Atari font: a 1 KiB `.fnt` or an OS ROM (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atari_font: Option<PathBuf>,
    /// Explicit MSX BIOS ROM or 2 KiB font, for both MSXes (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msx_rom: Option<PathBuf>,
    /// Explicit Atari ST TOS ROM, for its font (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atarist_rom: Option<PathBuf>,
    /// Explicit Apple II video ROM, for both Apple IIs (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apple2_rom: Option<PathBuf>,
    /// Explicit PC font for ANSI: a console .psf(.gz) or raw dump.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ansi_font: Option<PathBuf>,
    /// Explicit Amiga font: a Kickstart ROM (Topaz), an Amiga bitmap font
    /// file, or a Latin-1 console font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amiga_font: Option<PathBuf>,
    /// Explicit VIC-20 character ROM path (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vic20_chargen: Option<PathBuf>,
    /// Explicit Plus/4 KERNAL ROM (its characters) path (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plus4_font: Option<PathBuf>,
    /// Explicit PET character ROM path, for both PETs (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pet_chargen: Option<PathBuf>,
    /// Explicit C128 character ROM path (otherwise searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c128_chargen: Option<PathBuf>,
    /// Machines set to use NightCarrier's built-in font even when a ROM or
    /// font file could be found.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub builtin_fonts: std::collections::BTreeSet<String>,
    /// Width of the address book's entry list, as dragged by the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_list_width: Option<f32>,
    /// Pause after each pasted character, in milliseconds, so slow BBSes
    /// and modem bridges don't drop input.
    #[serde(default = "paste_char_delay_default")]
    pub paste_char_delay_ms: u32,
    /// Extra pause after each pasted RETURN, in milliseconds, for line
    /// editors that redraw a prompt per line.
    #[serde(default = "paste_line_delay_default")]
    pub paste_line_delay_ms: u32,
    /// Text typed by Alt+1 … Alt+0 (CONN-05); a line break is RETURN.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<String>,
    /// Desktop notifications while NightCarrier is in the background
    /// (TERM-20): when a download finishes.
    #[serde(default = "yes")]
    pub notify_downloads: bool,
    /// … and when any of these words or phrases (comma-separated) arrive.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notify_words: String,
    /// Interface theme: "system" (the desktop's light or dark, TERM-24),
    /// "dark" or "light" (egui's built-in looks). New settings start on
    /// System; a file without the field (from before themes) stays Dark.
    #[serde(default = "theme_default")]
    pub theme: String,
    /// Text size of menus and windows, in percent (not the terminal, which
    /// has its own scale).
    #[serde(
        default = "text_size_default",
        skip_serializing_if = "is_text_size_default"
    )]
    pub text_size: u16,
    /// Dial queue: how many times to go round the boards before giving up.
    #[serde(
        default = "dial_rounds_default",
        skip_serializing_if = "is_dial_rounds_default"
    )]
    pub dial_rounds: u8,
    /// Dial queue: seconds to wait between rounds.
    #[serde(
        default = "dial_pause_default",
        skip_serializing_if = "is_dial_pause_default"
    )]
    pub dial_pause: u16,
    /// Seconds to wait for a board to answer before giving up (CONN-11).
    #[serde(
        default = "connect_timeout_default",
        skip_serializing_if = "is_connect_timeout_default"
    )]
    pub connect_timeout: u16,
    /// The update checker (SET-15): how often to check by itself (0 never,
    /// 1 at each start, 2 daily, 3 weekly, 4 monthly).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub update_cadence: u8,
    /// Whether the first-run question about update checks was answered.
    #[serde(default, skip_serializing_if = "is_false")]
    pub update_asked: bool,
    /// When a check last got an answer, in seconds since 1970 (0 never).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub update_last_check: u64,
    /// A version the user chose to skip: automatic checks don't offer it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub update_skip: String,
    /// The window's inner size in points when NightCarrier last closed
    /// (TERM-13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_size: Option<[f32; 2]>,
    /// The window was maximised when NightCarrier last closed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub window_maximized: bool,
    /// Show incoming text at this many bits per second, as a modem would
    /// (0: as fast as it arrives; TERM-17).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub baud: u32,
    /// CRT look (TERM-18): scanlines, phosphor glow, darker edges.
    #[serde(default, skip_serializing_if = "is_false")]
    pub crt_scanlines: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub crt_glow: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub crt_vignette: bool,
    /// The cursor blinks (TERM-11).
    #[serde(default = "yes")]
    pub cursor_blink: bool,
    /// What the bell does: "flash" (the screen flashes, and the taskbar
    /// asks for attention when the window is in the background) or "off"
    /// (TERM-12).
    #[serde(default = "bell_default")]
    pub bell: String,
    /// The bell beeps too, unless it's "off" (TERM-28).
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub bell_sound: bool,
    /// Play the tunes boards send (ANSI music, MACH-21).
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub ansi_music: bool,
    /// A modem's dial tone, ringing and handshake while connecting
    /// (CONN-14).
    #[serde(default, skip_serializing_if = "is_false")]
    pub modem_sounds: bool,
    /// How loud NightCarrier's sounds are, 0 to 100 (TERM-28).
    #[serde(
        default = "sound_volume_default",
        skip_serializing_if = "is_sound_volume_default"
    )]
    pub sound_volume: u8,
    /// Motion (TERM-25): "system" follows the desktop's reduced-motion
    /// setting, "reduce" keeps flashing text, the cursor and the bell
    /// steady, "full" never does.
    #[serde(default = "motion_default", skip_serializing_if = "is_motion_default")]
    pub motion: String,
    /// Save every session's received bytes to a file (EDIT-08).
    #[serde(default, skip_serializing_if = "is_false")]
    pub log_sessions: bool,
    /// Where session logs go (otherwise `logs` in the data folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_dir: Option<PathBuf>,
    /// Programs chosen to open downloads in (XFER-13), by kind of file;
    /// a kind that isn't here uses one that's found.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub open_with: std::collections::BTreeMap<String, PathBuf>,
    #[serde(default = "default_book")]
    pub address_book: Vec<Entry>,
    /// When each board was last called, in seconds since 1970 (UTC), keyed
    /// by [`board_key`]. Kept beside the entries so `.ccgbbs` entries stay
    /// unchanged.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub last_called: std::collections::BTreeMap<String, u64>,
    /// Calls that got through to each board and the time spent on them
    /// (BOOK-18), keyed by [`board_key`]. Counted from the version that
    /// added it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub call_stats: std::collections::BTreeMap<String, CallStats>,
    /// Boards already asked whether to use the screen you hung up on as
    /// their preview (BOOK-19), by [`board_key`]: each is asked once.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub preview_asked: std::collections::BTreeSet<String>,
    /// The SSH host key trusted for each board, keyed by [`board_key`]:
    /// its type and SHA-256 fingerprint, e.g. `ssh-ed25519 SHA256:…`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub ssh_host_keys: std::collections::BTreeMap<String, String>,
    /// The TLS certificate trusted for each board that has no certificate
    /// from an authority (CONN-12), keyed by [`board_key`]: `SHA256:…` of
    /// the certificate.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tls_certs: std::collections::BTreeMap<String, String>,
}

/// The largest display scale (TERM-10).
pub const MAX_SCALE: u8 = 8;

/// The key that identifies a board: `host:port`, the host in lower case.
pub fn board_key(address: &str, port: u16) -> String {
    format!("{}:{port}", address.trim().to_lowercase())
}

/// Calls to one board (BOOK-18).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallStats {
    /// Calls that got through.
    #[serde(default)]
    pub calls: u32,
    /// Seconds on the line, all calls together.
    #[serde(default)]
    pub seconds: u64,
}

impl CallStats {
    /// "1 call, 12 minutes in all", "7 calls, 3 hours 5 minutes in all".
    pub fn describe(&self) -> String {
        let calls = format!(
            "{} call{}",
            self.calls,
            if self.calls == 1 { "" } else { "s" }
        );
        format!("{calls}, {} in all", describe_length(self.seconds))
    }
}

/// A length of time for people: "under a minute", "1 minute",
/// "45 minutes", "2 hours 5 minutes", "3 hours".
pub fn describe_length(seconds: u64) -> String {
    let unit = |n: u64, u: &str| format!("{n} {u}{}", if n == 1 { "" } else { "s" });
    let (h, m) = (seconds / 3600, seconds % 3600 / 60);
    match (h, m) {
        (0, 0) => "under a minute".into(),
        (0, m) => unit(m, "minute"),
        (h, 0) => unit(h, "hour"),
        (h, m) => format!("{} {}", unit(h, "hour"), unit(m, "minute")),
    }
}

/// An online timer: `4:07`, or `1:02:09` from an hour on.
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// How long ago `then` was, at `now` (both seconds since 1970, UTC):
/// "just now", "5 minutes ago", "3 hours ago", "yesterday", "4 days ago",
/// then the date (`2026-11-30`).
pub fn describe_age(then: u64, now: u64) -> String {
    let secs = now.saturating_sub(then);
    let plural = |n: u64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match secs {
        0..60 => "just now".into(),
        60..3600 => plural(secs / 60, "minute"),
        3600..86_400 => plural(secs / 3600, "hour"),
        86_400..172_800 => "yesterday".into(),
        _ if secs < 30 * 86_400 => plural(secs / 86_400, "day"),
        _ => {
            let (y, m, d) = civil_from_days((then / 86_400) as i64);
            format!("{y:04}-{m:02}-{d:02}")
        }
    }
}

/// `secs` (since 1970, UTC) as `2026-11-30_143005`, for file names.
pub fn file_time(secs: u64) -> String {
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let t = secs % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02}_{:02}{:02}{:02}",
        t / 3600,
        t / 60 % 60,
        t % 60
    )
}

/// `secs` (since 1970, UTC) as year, month, day, hour and minute.
pub fn date_time(secs: u64) -> (u32, u32, u32, u32, u32) {
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let t = (secs % 86_400) as u32;
    (y as u32, m, d, t / 3600, t / 60 % 60)
}

/// The calendar date of a day number (days since 1970-01-01).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    // Howard Hinnant's algorithm.
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn theme_default() -> String {
    "dark".into()
}

fn motion_default() -> String {
    "system".into()
}

fn is_motion_default(m: &str) -> bool {
    m == "system"
}

fn bell_default() -> String {
    "flash".into()
}

fn is_yes(b: &bool) -> bool {
    *b
}

fn sound_volume_default() -> u8 {
    50
}

fn is_sound_volume_default(v: &u8) -> bool {
    *v == sound_volume_default()
}

fn paste_char_delay_default() -> u32 {
    10
}

fn paste_line_delay_default() -> u32 {
    250
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: version_default(),
            scale: scale_default(),
            scales: Default::default(),
            keymaps: Default::default(),
            fixed_screen: false,
            prompt_after_receive: false,
            strip_xmodem_padding: true,
            download_dir: None,
            zmodem_auto: true,
            multi_punter_auto: true,
            kermit_auto: true,
            c64_chargen: None,
            atari_font: None,
            apple2_rom: None,
            atarist_rom: None,
            msx_rom: None,
            ansi_font: None,
            amiga_font: None,
            vic20_chargen: None,
            plus4_font: None,
            pet_chargen: None,
            c128_chargen: None,
            builtin_fonts: Default::default(),
            book_list_width: None,
            paste_char_delay_ms: paste_char_delay_default(),
            paste_line_delay_ms: paste_line_delay_default(),
            theme: "system".into(),
            text_size: text_size_default(),
            dial_rounds: dial_rounds_default(),
            dial_pause: dial_pause_default(),
            connect_timeout: connect_timeout_default(),
            update_cadence: 0,
            update_asked: false,
            update_last_check: 0,
            update_skip: String::new(),
            macros: Vec::new(),
            notify_downloads: true,
            notify_words: String::new(),
            baud: 0,
            crt_scanlines: false,
            crt_glow: false,
            crt_vignette: false,
            window_size: None,
            window_maximized: false,
            cursor_blink: true,
            bell: bell_default(),
            bell_sound: true,
            ansi_music: true,
            modem_sounds: false,
            sound_volume: sound_volume_default(),
            motion: motion_default(),
            log_sessions: false,
            log_dir: None,
            open_with: Default::default(),
            address_book: default_book(),
            last_called: Default::default(),
            call_stats: Default::default(),
            preview_asked: Default::default(),
            ssh_host_keys: Default::default(),
            tls_certs: Default::default(),
        }
    }
}

/// Both PETs share one font setting.
fn font_key(id: &str) -> &str {
    match id {
        "pet80" => "pet",
        "apple2-80" => "apple2",
        "vt52" | "cpm" => "ansi",
        "msx-80" => "msx",
        _ => id,
    }
}

/// Which font a machine should use, as chosen in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontChoice<'a> {
    /// Search the well-known places; else the built-in font, if any.
    Auto,
    /// The built-in font.
    Builtin,
    /// This file.
    File(&'a Path),
}

impl Config {
    /// The font chosen in Settings for machine `id`.
    pub fn font_choice(&self, id: &str) -> FontChoice<'_> {
        if self.builtin_fonts.contains(font_key(id)) {
            FontChoice::Builtin
        } else {
            self.font_path(id)
                .map_or(FontChoice::Auto, FontChoice::File)
        }
    }

    /// Use machine `id`'s built-in font (forgetting any chosen file).
    pub fn set_builtin_font(&mut self, id: &str) {
        self.set_font_path(id, None);
        self.builtin_fonts.insert(font_key(id).to_string());
    }

    /// Display scale for machine `id`. 80-column machines, Viewdata and
    /// the Minitel (whose fonts are already 12×20) default to 1×, other 40-column ones
    /// to the general `scale`.
    pub fn scale_for(&self, id: &str) -> u8 {
        // 80-column machines with tall cells, and Viewdata's and the
        // Minitel's 12 × 20 cells,
        // start at 1×.
        let fallback = if matches!(
            id,
            "ansi"
                | "amiga"
                | "viewdata"
                | "minitel"
                | "c128"
                | "vt52"
                | "cpm"
                | "atarist"
                | "msx-80"
        ) {
            1
        } else {
            self.scale
        };
        self.scales
            .get(id)
            .copied()
            .unwrap_or(fallback)
            .clamp(1, MAX_SCALE)
    }

    pub fn set_scale(&mut self, id: &str, scale: u8) {
        self.scales
            .insert(id.to_string(), scale.clamp(1, MAX_SCALE));
    }

    /// The font file chosen in Settings for machine `id`, if any.
    pub fn font_path(&self, id: &str) -> Option<&std::path::Path> {
        match id {
            "atari" => self.atari_font.as_deref(),
            "apple2" | "apple2-80" => self.apple2_rom.as_deref(),
            "atarist" => self.atarist_rom.as_deref(),
            "msx" | "msx-80" => self.msx_rom.as_deref(),
            "ansi" | "vt52" | "cpm" => self.ansi_font.as_deref(),
            "amiga" => self.amiga_font.as_deref(),
            "vic20" => self.vic20_chargen.as_deref(),
            "plus4" => self.plus4_font.as_deref(),
            "pet" | "pet80" => self.pet_chargen.as_deref(),
            "c128" => self.c128_chargen.as_deref(),
            _ => self.c64_chargen.as_deref(),
        }
    }

    /// Use this font file for machine `id`, or `None` to search. Either way
    /// the built-in font is no longer the choice.
    pub fn set_font_path(&mut self, id: &str, path: Option<PathBuf>) {
        self.builtin_fonts.remove(font_key(id));
        match id {
            "atari" => self.atari_font = path,
            "apple2" | "apple2-80" => self.apple2_rom = path,
            "atarist" => self.atarist_rom = path,
            "msx" | "msx-80" => self.msx_rom = path,
            "ansi" | "vt52" | "cpm" => self.ansi_font = path,
            "amiga" => self.amiga_font = path,
            "vic20" => self.vic20_chargen = path,
            "plus4" => self.plus4_font = path,
            "pet" | "pet80" => self.pet_chargen = path,
            "c128" => self.c128_chargen = path,
            _ => self.c64_chargen = path,
        }
    }

    /// Move entry `index` one place up or down. Returns its new index
    /// (unchanged at either end or when out of range).
    pub fn move_entry(&mut self, index: usize, up: bool) -> usize {
        let len = self.address_book.len();
        if index >= len {
            return index;
        }
        let to = if up {
            index.saturating_sub(1)
        } else {
            (index + 1).min(len - 1)
        };
        self.address_book.swap(index, to);
        to
    }

    /// Remove entry `index`, returning it.
    pub fn remove_entry(&mut self, index: usize) -> Option<Entry> {
        (index < self.address_book.len()).then(|| self.address_book.remove(index))
    }

    /// Note that the board at `address:port` was called at `now` (seconds
    /// since 1970).
    pub fn record_call(&mut self, address: &str, port: u16, now: u64) {
        let key = board_key(address, port);
        self.call_stats.entry(key.clone()).or_default().calls += 1;
        self.last_called.insert(key, now);
    }

    /// Add `seconds` on the line to the board at `address:port`.
    pub fn record_call_time(&mut self, address: &str, port: u16, seconds: u64) {
        let s = self.call_stats.entry(board_key(address, port)).or_default();
        s.seconds = s.seconds.saturating_add(seconds);
    }

    /// The calls to the board at `address:port`, if any were counted.
    pub fn call_stats(&self, address: &str, port: u16) -> Option<CallStats> {
        self.call_stats.get(&board_key(address, port)).copied()
    }

    /// When the board at `address:port` was last called, if ever.
    pub fn last_called(&self, address: &str, port: u16) -> Option<u64> {
        self.last_called.get(&board_key(address, port)).copied()
    }

    /// `config.json` in NightCarrier's settings folder:
    /// `$XDG_CONFIG_HOME/nightcarrier` (or `~/.config/…`) on Linux,
    /// `%APPDATA%\NightCarrier` on Windows.
    pub fn default_path() -> Option<PathBuf> {
        Some(nightcarrier_core::paths::config_dir()?.join("config.json"))
    }

    /// Load from `path`; a missing file yields the defaults. One wrong value
    /// is an error: the app reads its settings with [`Config::open`].
    pub fn load(path: &Path) -> io::Result<Config> {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(e),
        }
    }

    /// Write the file whole, whatever is in it now. The app saves with
    /// [`shared::SharedFile`], which keeps what another copy put there.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        shared::write_whole(path, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Motion follows the desktop unless chosen (TERM-25), and the
    /// default isn't written out.
    #[test]
    fn motion_defaults() {
        let old: Config = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert_eq!(old.motion, "system");
        assert!(!serde_json::to_string(&old).unwrap().contains("motion"));
        let mut c = old;
        c.motion = "reduce".into();
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.motion, "reduce");
    }

    /// New settings follow the desktop's theme (TERM-24); a saved Dark or
    /// Light stays, and a file from before themes keeps the old Dark.
    #[test]
    fn theme_defaults() {
        assert_eq!(Config::default().theme, "system");
        let old: Config = serde_json::from_str(r#"{"version":1,"scale":3}"#).unwrap();
        assert_eq!(old.theme, "dark");
        let dark: Config = serde_json::from_str(r#"{"version":1,"theme":"dark"}"#).unwrap();
        assert_eq!(dark.theme, "dark");
        let back: Config =
            serde_json::from_str(&serde_json::to_string(&Config::default()).unwrap()).unwrap();
        assert_eq!(back.theme, "system");
    }

    /// A settings file written before the text size existed loads with
    /// the normal size, and a chosen size survives a save and load.
    #[test]
    fn text_size_defaults_and_round_trips() {
        let old: Config =
            serde_json::from_str(r#"{"version":1,"scale":3,"theme":"light"}"#).unwrap();
        assert_eq!(old.text_size, 100);
        assert_eq!(old.scale, 3);
        assert_eq!(old.theme, "light");
        // The default isn't written out, so old files stay as they were.
        assert!(!serde_json::to_string(&old).unwrap().contains("textSize"));
        let mut c = old;
        c.text_size = 130;
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.text_size, 130);
    }

    /// Notes and the dial queue's settings are written only when set, so
    /// older files and entries load and save as they were.
    #[test]
    fn notes_and_dial_settings_default_and_round_trip() {
        let old: Config = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert_eq!((old.dial_rounds, old.dial_pause), (10, 30));
        let json = serde_json::to_string(&old).unwrap();
        assert!(!json.contains("dialRounds") && !json.contains("dialPause"));
        let mut c = old;
        c.dial_rounds = 3;
        c.dial_pause = 60;
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!((back.dial_rounds, back.dial_pause), (3, 60));

        let e: Entry = serde_json::from_str(SAMPLE).unwrap();
        assert_eq!(e.notes, "");
        assert!(!serde_json::to_string(&e).unwrap().contains("notes"));
        let mut e = e;
        e.notes = "Handle: NIGHTOWL. Try the trivia door.".into();
        let back: Entry = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back.notes, e.notes);
    }

    /// The connect timeout (CONN-11) is 30 s in older files, written only
    /// when changed, and kept.
    #[test]
    fn connect_timeout_defaults_and_round_trips() {
        let old: Config = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert_eq!(old.connect_timeout, 30);
        assert!(
            !serde_json::to_string(&old)
                .unwrap()
                .contains("connectTimeout")
        );
        let mut c = old;
        c.connect_timeout = 90;
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains(r#""connectTimeout":90"#), "{json}");
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.connect_timeout, 90);
    }

    /// The update checker's settings (SET-15) are written only once set,
    /// so older files load as "not asked yet, never check".
    #[test]
    fn update_settings_default_and_round_trip() {
        let old: Config = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert_eq!(
            (old.update_cadence, old.update_asked, old.update_last_check),
            (0, false, 0)
        );
        assert!(old.update_skip.is_empty());
        assert!(!serde_json::to_string(&old).unwrap().contains("update"));
        let mut c = old;
        c.update_cadence = 3;
        c.update_asked = true;
        c.update_last_check = 1_765_000_000;
        c.update_skip = "1.0.5".into();
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains(r#""updateCadence":3"#), "{json}");
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(
            (
                back.update_cadence,
                back.update_asked,
                back.update_last_check
            ),
            (3, true, 1_765_000_000)
        );
        assert_eq!(back.update_skip, "1.0.5");
    }

    const SAMPLE: &str = r#"{"addressBookEntry":"1","name":"Test","description":"d","address":"bbs.example.org","port":6400,"background":0,"foreground":15,"echo":false,"columns":40,"screenshot":"DQ0OkpsgIA=="}"#;

    #[test]
    fn font_choices() {
        let mut c = Config::default();
        assert_eq!(c.font_choice("c64"), FontChoice::Auto);
        assert!(!serde_json::to_string(&c).unwrap().contains("builtinFonts"));
        c.set_font_path("pet", Some("/rom".into()));
        assert_eq!(c.font_choice("pet80"), FontChoice::File(Path::new("/rom")));
        c.set_builtin_font("pet80");
        assert_eq!(c.font_choice("pet"), FontChoice::Builtin);
        assert_eq!(c.font_path("pet"), None);
        let again: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(again.font_choice("pet80"), FontChoice::Builtin);
        assert_eq!(again.font_choice("c64"), FontChoice::Auto);
        c.set_font_path("pet", None);
        assert_eq!(c.font_choice("pet80"), FontChoice::Auto);
    }

    #[test]
    fn ccgbbs_round_trip_is_byte_identical() {
        let e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert_eq!(e.machine, "c64");
        assert_eq!(
            e.screenshot_bytes().unwrap(),
            [0x0D, 0x0D, 0x0E, 0x92, 0x9B, 0x20, 0x20]
        );
        assert_eq!(e.to_ccgbbs(), SAMPLE);
    }

    #[test]
    fn telnet_flag_only_written_when_on() {
        let mut e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert!(!e.telnet);
        assert!(!e.to_ccgbbs().contains("telnet"));
        e.telnet = true;
        let json = e.to_ccgbbs();
        assert!(json.ends_with(r#","telnet":true}"#));
        assert!(Entry::from_ccgbbs(&json).unwrap().telnet);
    }

    #[test]
    fn charset_only_written_when_set() {
        let mut e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert!(e.charset.is_empty());
        assert!(!e.to_ccgbbs().contains("charset"));
        e.charset = "pc".into();
        let json = e.to_ccgbbs();
        assert!(json.contains(r#""charset":"pc""#));
        assert_eq!(Entry::from_ccgbbs(&json).unwrap().charset, "pc");
    }

    #[test]
    fn ssh_fields_only_written_when_set() {
        let mut e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert_eq!(e.protocol(), Protocol::Raw);
        e.set_protocol(Protocol::Ssh);
        assert!(e.ssh && !e.telnet);
        e.ssh_user = "guest".into();
        let json = e.to_ccgbbs();
        assert!(
            json.ends_with(r#","ssh":true,"sshUser":"guest"}"#),
            "{json}"
        );
        let back = Entry::from_ccgbbs(&json).unwrap();
        assert_eq!(back.protocol(), Protocol::Ssh);
        assert_eq!(back.ssh_user, "guest");
        e.set_protocol(Protocol::Telnet);
        e.ssh_user.clear();
        assert!(!e.to_ccgbbs().contains("ssh"));
        assert_eq!(e.protocol(), Protocol::Telnet);
    }

    #[test]
    fn tls_field_only_written_when_set() {
        let mut e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert!(!e.to_ccgbbs().contains("tls"));
        e.set_protocol(Protocol::TelnetTls);
        assert!(e.tls && e.telnet && !e.ssh);
        let json = e.to_ccgbbs();
        assert!(json.contains(r#""telnet":true"#) && json.contains(r#""tls":true"#));
        assert_eq!(
            Entry::from_ccgbbs(&json).unwrap().protocol(),
            Protocol::TelnetTls
        );
        e.set_protocol(Protocol::Telnet);
        assert!(!e.tls && !e.to_ccgbbs().contains("tls"));
        assert_eq!(Protocol::TelnetTls.usual_port(), 992);
    }

    #[test]
    fn screen_size_only_written_when_set() {
        let mut e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert_eq!(e.screen_size(), None);
        assert!(!e.to_ccgbbs().contains("screenSize"));
        e.screen_size = "132x37".into();
        assert_eq!(e.screen_size(), Some((132, 37)));
        let json = e.to_ccgbbs();
        assert!(json.contains(r#""screenSize":"132x37""#), "{json}");
        assert_eq!(
            Entry::from_ccgbbs(&json).unwrap().screen_size(),
            Some((132, 37))
        );
        for bad in ["132", "x37", "big", "80x"] {
            e.screen_size = bad.into();
            assert_eq!(e.screen_size(), None, "{bad}");
        }
    }

    #[test]
    fn websocket_addresses() {
        let p = WebSocketAddress::parse;
        let ws = p("wss://bbs.example.org:11235/telnet").unwrap();
        assert!(ws.secure);
        assert_eq!(
            (ws.host.as_str(), ws.port),
            ("bbs.example.org", Some(11235))
        );
        assert_eq!(ws.path, "/telnet");
        assert_eq!(ws.url(443), "wss://bbs.example.org:11235/telnet");
        let ws = p("WS://bbs.example.org").unwrap();
        assert!(!ws.secure);
        assert_eq!(ws.url(1123), "ws://bbs.example.org:1123/");
        let ws = p("wss://[::1]:8080/").unwrap();
        assert_eq!((ws.host.as_str(), ws.port), ("::1", Some(8080)));
        assert_eq!(ws.url(1), "wss://[::1]:8080/");
        for bad in [
            "bbs.example.org",
            "telnet://h",
            "wss://",
            "wss://h:x/",
            "wss://a b/",
        ] {
            assert_eq!(p(bad), None, "{bad}");
        }
    }

    #[test]
    fn websocket_entries() {
        let mut e = Entry::new("B", "bbs.example.org", 23);
        e.set_protocol(Protocol::WebSocket);
        assert_eq!(e.address, "wss://bbs.example.org/");
        assert!(e.telnet && !e.tls && !e.ssh);
        assert_eq!(e.protocol(), Protocol::WebSocket);
        e.set_protocol(Protocol::WebSocket);
        assert_eq!(e.address, "wss://bbs.example.org/", "unchanged when kept");
        assert_eq!((e.host().as_str(), e.dial_port()), ("bbs.example.org", 23));
        e.address = "ws://bbs.example.org:1123/".into();
        assert_eq!(e.dial_port(), 1123, "the address's own port wins");
        assert_eq!(e.target(), "ws://bbs.example.org:1123/");
        let back = Entry::from_ccgbbs(&e.to_ccgbbs()).unwrap();
        assert_eq!(back.protocol(), Protocol::WebSocket);
        e.set_protocol(Protocol::Telnet);
        assert_eq!(e.address, "bbs.example.org");
        assert_eq!(e.protocol(), Protocol::Telnet);
    }

    #[test]
    fn login_fields_only_written_when_set() {
        let mut e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert_eq!(e.to_ccgbbs(), SAMPLE);
        e.login_user = "GREG".into();
        e.login_steps = LoginStep::defaults();
        e.login_keyring = true;
        let json = e.to_ccgbbs();
        assert!(json.ends_with(
            r#""loginUser":"GREG","loginSteps":[{"wait":"name","send":"{user}\n"},{"wait":"password","send":"{password}\n"}],"loginKeyring":true}"#
        ), "{json}");
        assert_eq!(Entry::from_ccgbbs(&json).unwrap(), e);
        assert_eq!(e.keyring_account(), "bbs.example.org:6400 GREG");
    }

    #[test]
    fn non_c64_machine_is_serialised() {
        let mut e = Entry::new("A", "h", 23);
        e.machine = "atari".into();
        assert!(e.to_ccgbbs().contains(r#""machine":"atari""#));
    }

    #[test]
    fn validation() {
        let mut e = Entry::new("Board", "bbs.example.org", 6400);
        assert!(e.validate().is_ok());
        e.port = 0;
        assert!(e.validate().is_err());
        e.port = 23;
        e.address = "bad host".into();
        assert!(e.validate().is_err());
        e.address = " ".into();
        assert!(e.validate().is_err());
        e.address = "h".into();
        e.name = "".into();
        assert!(e.validate().is_err());
    }

    #[test]
    fn move_and_remove() {
        let mut c = Config::default();
        let names = |c: &Config| {
            c.address_book
                .iter()
                .map(|e| e.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(c.move_entry(0, true), 0, "top stays put");
        assert_eq!(c.move_entry(0, false), 1);
        assert_eq!(names(&c)[..2], ["Boar's Head Tavern", "Antidote"]);
        let last = c.address_book.len() - 1;
        assert_eq!(c.move_entry(last, false), last, "bottom stays put");
        assert_eq!(c.move_entry(99, true), 99, "out of range ignored");
        assert_eq!(c.remove_entry(1).unwrap().name, "Antidote");
        assert_eq!(c.address_book.len(), last);
        assert!(c.remove_entry(99).is_none());
    }

    #[test]
    fn call_stats_per_board() {
        let mut c = Config::default();
        assert!(!serde_json::to_string(&c).unwrap().contains("callStats"));
        assert_eq!(c.call_stats("bbs.example.org", 6400), None);
        c.record_call("BBS.example.org", 6400, 1000);
        c.record_call_time("bbs.example.org", 6400, 125);
        c.record_call("bbs.example.org", 6400, 2000);
        c.record_call_time("bbs.example.org", 6400, 3600);
        c.record_call_time("other.example.org", 23, 30);
        let s = c.call_stats("bbs.example.org", 6400).unwrap();
        assert_eq!((s.calls, s.seconds), (2, 3725));
        assert_eq!(s.describe(), "2 calls, 1 hour 2 minutes in all");
        let again: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(again.call_stats, c.call_stats);
        // An old config has none; a hand-edited one may lack a field.
        let old: Config = serde_json::from_str(r#"{"callStats":{"h:23":{"calls":3}}}"#).unwrap();
        assert_eq!(
            old.call_stats("h", 23),
            Some(CallStats {
                calls: 3,
                seconds: 0
            })
        );
    }

    #[test]
    fn lengths_and_clocks() {
        assert_eq!(describe_length(59), "under a minute");
        assert_eq!(describe_length(60), "1 minute");
        assert_eq!(describe_length(45 * 60 + 59), "45 minutes");
        assert_eq!(describe_length(3600), "1 hour");
        assert_eq!(describe_length(2 * 3600 + 5 * 60), "2 hours 5 minutes");
        assert_eq!(
            CallStats {
                calls: 1,
                seconds: 720
            }
            .describe(),
            "1 call, 12 minutes in all"
        );
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(247), "4:07");
        assert_eq!(clock(3729), "1:02:09");
        assert_eq!(clock(36000), "10:00:00");
    }

    #[test]
    fn last_called_is_kept_per_board() {
        let mut c = Config::default();
        assert!(!serde_json::to_string(&c).unwrap().contains("lastCalled"));
        c.record_call("BBS.Example.org ", 6400, 1000);
        assert_eq!(c.last_called("bbs.example.org", 6400), Some(1000));
        assert_eq!(c.last_called("bbs.example.org", 23), None);
        let again: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(again.last_called("bbs.example.org", 6400), Some(1000));
        // Entries themselves don't change.
        let e = Entry::from_ccgbbs(SAMPLE).unwrap();
        assert_eq!(e.to_ccgbbs(), SAMPLE);
    }

    #[test]
    fn ages() {
        let now = 1_764_460_800; // 2025-11-30 00:00 UTC
        assert_eq!(describe_age(now - 5, now), "just now");
        assert_eq!(describe_age(now - 60, now), "1 minute ago");
        assert_eq!(describe_age(now - 7200, now), "2 hours ago");
        assert_eq!(describe_age(now - 90_000, now), "yesterday");
        assert_eq!(describe_age(now - 4 * 86_400, now), "4 days ago");
        assert_eq!(describe_age(now - 40 * 86_400, now), "2025-10-21");
        assert_eq!(describe_age(951_782_400, now), "2000-02-29");
        assert_eq!(describe_age(now + 50, now), "just now", "clock went back");
        assert_eq!(file_time(now + 3600 * 14 + 65), "2025-11-30_140105");
        assert_eq!(file_time(0), "1970-01-01_000000");
    }

    #[test]
    fn polish_settings_default_and_round_trip() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert!(c.cursor_blink);
        assert_eq!(c.bell, "flash");
        // An older file gets the beep (TERM-28), and isn't changed by it.
        assert!(!c.modem_sounds);
        assert!(c.bell_sound && c.ansi_music && c.sound_volume == 50);
        assert!(c.window_size.is_none() && !c.window_maximized && !c.log_sessions);
        let json = serde_json::to_string(&c).unwrap();
        assert!(!json.contains("windowSize") && !json.contains("logSessions"));
        assert!(
            !json.contains("bellSound")
                && !json.contains("ansiMusic")
                && !json.contains("modemSounds")
                && !json.contains("soundVolume")
        );
        let mut c = c;
        c.window_size = Some([800.0, 600.0]);
        c.window_maximized = true;
        c.cursor_blink = false;
        c.bell = "off".into();
        c.bell_sound = false;
        c.ansi_music = false;
        c.modem_sounds = true;
        c.sound_volume = 0;
        c.log_sessions = true;
        c.log_dir = Some("/logs".into());
        c.open_with.insert("c64".into(), "/opt/x64sc".into());
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn config_defaults_and_save() {
        let dir = std::env::temp_dir().join(format!("nightcarrier-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.address_book, default_book());
        cfg.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), cfg);
        std::fs::remove_dir_all(dir).ok();
    }
}
