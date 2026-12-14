//! Public BBS lists in SyncTERM's dialing-directory format (`syncterm.lst`).
//!
//! SyncTERM writes its directory as an INI file: one `[Board name]` section
//! per board, with keys such as `Address`, `Port`, `ConnectionType`,
//! `ScreenMode` and `Comment`. Keys before the first section are defaults
//! for every board. The Telnet BBS Guide's monthly download includes its
//! whole list in this format, so this one reader covers both.

use crate::{Entry, board_key};

/// How a listed board is reached.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Connection {
    Telnet,
    Raw,
    Ssh,
    /// Something NightCarrier can't connect with (RLogin, a modem
    /// …): SyncTERM's name for it.
    Unsupported(String),
}

/// One board from a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedBoard {
    pub name: String,
    pub address: String,
    pub port: u16,
    pub connection: Connection,
    pub comment: String,
    /// The machine profile id the list suggests (from its screen mode or
    /// terminal type), if it says.
    pub machine: Option<&'static str>,
    /// The software the board runs, from the guide's full listing
    /// ([`apply_guide`]); empty if unknown.
    pub software: String,
}

impl ListedBoard {
    /// Can NightCarrier connect to it? `Err` says why not.
    pub fn importable(&self) -> Result<(), String> {
        if let Connection::Unsupported(kind) = &self.connection {
            return Err(format!("{kind} isn't supported"));
        }
        self.entry("ansi").validate()
    }

    /// The board as an address-book entry for `machine` (colours are left
    /// at the C64 defaults; the caller sets the machine's own).
    pub fn entry(&self, machine: &str) -> Entry {
        let mut e = Entry::new(&self.name, &self.address, self.port);
        e.description = self.comment.clone();
        e.telnet = self.connection == Connection::Telnet;
        e.ssh = self.connection == Connection::Ssh;
        e.machine = machine.into();
        e
    }

    /// See [`board_key`].
    pub fn key(&self) -> String {
        board_key(&self.address, self.port)
    }
}

/// Read a `syncterm.lst` file. Boards without a name or address are left
/// out; so is a second listing of the same address and port.
pub fn parse_syncterm(text: &str) -> Vec<ListedBoard> {
    let mut defaults: Vec<(String, String)> = Vec::new();
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            sections.push((name.trim().to_string(), Vec::new()));
        } else if let Some((key, value)) = line.split_once('=') {
            let pair = (key.trim().to_ascii_lowercase(), value.trim().to_string());
            match sections.last_mut() {
                Some((_, keys)) => keys.push(pair),
                None => defaults.push(pair),
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut boards = Vec::new();
    for (name, keys) in sections {
        // The board's own value, else the default; the last one wins.
        let get = |key: &str| {
            keys.iter()
                .rev()
                .chain(defaults.iter().rev())
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
                .filter(|v| !v.is_empty())
        };
        let Some(address) = get("address") else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        // SyncTERM's own default is SSH.
        let kind = get("connectiontype").unwrap_or("SSH");
        let (connection, default_port) = match kind.to_ascii_lowercase().as_str() {
            "telnet" => (Connection::Telnet, 23),
            "raw" => (Connection::Raw, 0),
            "ssh" => (Connection::Ssh, 22),
            _ => (Connection::Unsupported(kind.to_string()), 0),
        };
        let port = get("port")
            .and_then(|p| p.parse().ok())
            .unwrap_or(default_port);
        let machine = get("screenmode")
            .and_then(machine_for_screen_mode)
            .or_else(|| get("terminaltype").and_then(machine_for_terminal_type));
        let board = ListedBoard {
            name,
            address: address.to_string(),
            port,
            connection,
            comment: get("comment").unwrap_or("").to_string(),
            machine,
            software: String::new(),
        };
        if seen.insert((board.key(), board.connection.clone())) {
            boards.push(board);
        }
    }
    boards
}

/// Fill in what the Telnet BBS Guide's full listing knows about `boards`:
/// the software each runs and, where the list's own screen mode didn't
/// say, the machine it guesses from that (BOOK-16). Boards are matched by
/// address and port, then by name. Returns how many got a machine.
pub fn apply_guide(boards: &mut [ListedBoard], guide: &[crate::guide::GuideBoard]) -> usize {
    use std::collections::HashMap;
    let mut by_key: HashMap<&str, &crate::guide::GuideBoard> = HashMap::new();
    let mut by_name: HashMap<String, &crate::guide::GuideBoard> = HashMap::new();
    for g in guide {
        for k in &g.keys {
            by_key.entry(k.as_str()).or_insert(g);
        }
        by_name.entry(g.name.to_uppercase()).or_insert(g);
    }
    let mut guessed = 0;
    for b in boards.iter_mut() {
        let Some(g) = by_key
            .get(b.key().as_str())
            .or_else(|| by_name.get(&b.name.to_uppercase()))
        else {
            continue;
        };
        b.software = g.software.clone();
        if b.machine.is_none() {
            b.machine = g.machine();
            guessed += usize::from(b.machine.is_some());
        }
    }
    guessed
}

/// The profile for one of SyncTERM's screen modes, where it implies one.
fn machine_for_screen_mode(mode: &str) -> Option<&'static str> {
    Some(match mode.to_ascii_lowercase().as_str() {
        // A C128 in 40-column mode speaks the C64's PETSCII.
        "c64" | "c128-40col" => "c64",
        "c128-80col" => "c128",
        "atari" | "atari-xep80" => "atari",
        "prestel" => "viewdata",
        _ => return None,
    })
}

/// The profile for a terminal type a board entry names, where it implies one.
fn machine_for_terminal_type(term: &str) -> Option<&'static str> {
    let term = term.to_ascii_lowercase();
    if term.contains("petscii") {
        Some("c64")
    } else if term.contains("atascii") {
        Some("atari")
    } else if term.contains("prestel") {
        Some("viewdata")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\tPort           =23\r\n\
        \tConnectionType =Telnet\r\n\
        \tScreenMode     =80x25\r\n\
        \r\n\
        [Plain Board]\r\n\
        \tAddress        =plain.example.org\r\n\
        [Plain Board (SSH)]\r\n\
        \tAddress        =plain.example.org\r\n\
        \tPort           =2222\r\n\
        \tConnectionType =SSH\r\n\
        [Commodore Board]\r\n\
        \tAddress        =c64.example.org\r\n\
        \tPort           =6400\r\n\
        \tConnectionType =Raw\r\n\
        \tScreenMode     =C64\r\n\
        \tComment        =Runs on a real C64\r\n\
        [Atari Board]\r\n\
        Address=atari.example.org\r\n\
        ScreenMode=Atari\r\n\
        [Prestel Board]\r\n\
        Address=view.example.org\r\n\
        Port=6502\r\n\
        TerminalType=Prestel\r\n\
        ; a comment\r\n\
        [Same Board Again]\r\n\
        Address=PLAIN.example.org\r\n\
        [No Address]\r\n\
        Port=23\r\n\
        [Raw Without Port]\r\n\
        Address=raw.example.org\r\n\
        ConnectionType=Raw\r\n";

    #[test]
    fn reads_boards_with_defaults() {
        let boards = parse_syncterm(LIST);
        let names: Vec<_> = boards.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Plain Board",
                "Plain Board (SSH)",
                "Commodore Board",
                "Atari Board",
                "Prestel Board",
                "Raw Without Port"
            ]
        );
        let plain = &boards[0];
        assert_eq!(
            (plain.address.as_str(), plain.port),
            ("plain.example.org", 23)
        );
        assert_eq!(plain.connection, Connection::Telnet);
        assert_eq!(plain.machine, None, "80x25 doesn't say");
        assert!(plain.importable().is_ok());
        let e = plain.entry("ansi");
        assert!(e.telnet);
        assert_eq!(e.machine, "ansi");

        let ssh = &boards[1];
        assert_eq!(ssh.connection, Connection::Ssh);
        assert!(ssh.importable().is_ok());
        assert!(ssh.entry("ansi").ssh);

        let c64 = &boards[2];
        assert_eq!(c64.connection, Connection::Raw);
        assert_eq!(c64.machine, Some("c64"));
        assert_eq!(c64.comment, "Runs on a real C64");
        assert!(!c64.entry("c64").telnet);

        assert_eq!(boards[3].machine, Some("atari"));
        assert_eq!(boards[3].port, 23);
        assert_eq!(boards[4].machine, Some("viewdata"));
        assert_eq!(boards[4].port, 6502);
        assert_eq!(boards[5].port, 23, "the defaults' port");
        let no_port = parse_syncterm("[R]\nAddress=h\nConnectionType=Raw\n");
        assert_eq!(no_port[0].port, 0);
        assert!(no_port[0].importable().is_err(), "a raw board needs a port");
    }

    #[test]
    fn missing_type_is_ssh_as_in_syncterm() {
        let boards = parse_syncterm("[B]\nAddress=h\n[R]\nAddress=r\nConnectionType=RLogin\n");
        assert_eq!(boards[0].connection, Connection::Ssh);
        assert_eq!(boards[0].port, 22);
        assert_eq!(
            boards[1].connection,
            Connection::Unsupported("RLogin".into())
        );
        assert_eq!(boards[1].importable(), Err("RLogin isn't supported".into()));
    }

    #[test]
    fn guide_fills_in_machines() {
        let mut boards = parse_syncterm(
            "[Particles! BBS]\nAddress=particlesbbs.dyndns.org\nPort=6400\nConnectionType=Telnet\n\
             [Renamed]\nAddress=other.example.org\nConnectionType=Telnet\n\
             [Moved Board]\nAddress=new.example.org\nConnectionType=Telnet\n\
             [Listed C64]\nAddress=c.example.org\nConnectionType=Telnet\nScreenMode=C64\n\
             [Unknown]\nAddress=u.example.org\nConnectionType=Telnet\n",
        );
        let guide = crate::guide::parse_full(
            "----------------------------------------\n PARTICLES! BBS\n Telnet: PARTICLESBBS.dyndns.org:6400\n\
              Software: Centipede 128 BBS   Total Nodes: 1\n\
             ----------------------------------------\n SOMETHING ELSE\n Telnet: other.example.org\n\
              Software: AmiExpress   Total Nodes: 1\n\
             ----------------------------------------\n MOVED BOARD\n Telnet: old.example.org\n\
              Software: GBBS Pro   Total Nodes: 1\n\
             ----------------------------------------\n LISTED C64\n Telnet: c.example.org\n\
              Software: AmiExpress   Total Nodes: 1\n",
        );
        assert_eq!(apply_guide(&mut boards, &guide), 3);
        let m: Vec<_> = boards.iter().map(|b| b.machine).collect();
        assert_eq!(
            m,
            [
                Some("c64"),
                Some("amiga"),
                Some("apple2"),
                Some("c64"),
                None
            ],
            "by address, by address, by name, the list's own mode wins, no match"
        );
        assert_eq!(boards[0].software, "Centipede 128 BBS");
        assert_eq!(boards[3].software, "AmiExpress");
        assert_eq!(boards[4].software, "");
    }

    #[test]
    fn screen_modes() {
        assert_eq!(machine_for_screen_mode("C128-40col"), Some("c64"));
        assert_eq!(machine_for_screen_mode("C128-80col"), Some("c128"));
        assert_eq!(machine_for_screen_mode("Atari-XEP80"), Some("atari"));
        assert_eq!(machine_for_screen_mode("132x37"), None);
        assert_eq!(machine_for_terminal_type("PETSCII"), Some("c64"));
        assert_eq!(machine_for_terminal_type("xterm"), None);
    }
}
