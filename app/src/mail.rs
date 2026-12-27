//! The offline mail kept on disk (MAIL-02): every packet a board has
//! sent, in a folder per board, and what you've read of it.
//!
//! ```text
//! mail/
//!   VERT/
//!     packets/2026-12-26_210500.qwk   each packet as it arrived
//!     state.json                      the board's name, what's been read
//! ```
//!
//! A board's packets are read again each time its mail is opened and
//! joined into one set of messages, so nothing here can damage them.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nightcarrier_qwk::{Packet, board_id};
use serde_json::{Value, json};

/// Where mail lives: `mail` in the data folder, or beside a settings
/// file that isn't the usual one (so a test, or a copy run with its own
/// settings, keeps its own mail).
pub fn folder(config_path: Option<&Path>) -> PathBuf {
    let usual = nightcarrier_book::Config::default_path();
    match config_path {
        Some(p) if usual.as_deref() != Some(p) => p.parent().unwrap_or(Path::new(".")).join("mail"),
        _ => nightcarrier_core::paths::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mail"),
    }
}

/// The mail folder.
#[derive(Clone, Debug)]
pub struct Library {
    dir: PathBuf,
}

/// A board with mail: its QWK id and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardName {
    pub id: String,
    pub name: String,
}

/// What opening a packet added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    pub id: String,
    pub name: String,
    /// Messages that weren't here before.
    pub new: usize,
    /// The packet was here already.
    pub already: bool,
}

/// One board's mail, from all its packets.
#[derive(Debug)]
pub struct Board {
    pub id: String,
    dir: PathBuf,
    pub packet: Packet,
    /// Messages read, by conference and number.
    read: HashSet<(u32, u32)>,
    /// Packets that couldn't be read, and why.
    pub problems: Vec<String>,
    /// There are changes [`Board::save`] hasn't written.
    dirty: bool,
}

fn io(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Write `data` to `path` whole or not at all.
fn write_whole(path: &Path, data: &[u8]) -> Result<(), String> {
    let part = path.with_extension("part");
    std::fs::write(&part, data).map_err(|e| io(&part, e))?;
    std::fs::rename(&part, path).map_err(|e| io(path, e))
}

impl Library {
    pub fn new(dir: PathBuf) -> Library {
        Library { dir }
    }

    /// The boards with mail, by name.
    pub fn boards(&self) -> Vec<BoardName> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut boards: Vec<BoardName> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name();
                let id =
                    board_id(name.to_str()?).filter(|id| Some(id.as_str()) == name.to_str())?;
                e.path().join("packets").is_dir().then_some(id)
            })
            .map(|id| {
                let state = read_state(&self.dir.join(&id));
                let name = state["name"].as_str().unwrap_or(&id).to_string();
                BoardName { id, name }
            })
            .collect();
        boards.sort_by_key(|b| (b.name.to_lowercase(), b.id.clone()));
        boards
    }

    /// Keep the packet `data` (a file called `file_name`): checked first,
    /// then copied into its board's folder. `now` is the time, in seconds
    /// since 1970, and names the copy.
    pub fn import(&self, data: &[u8], file_name: &str, now: u64) -> Result<Imported, String> {
        let packet = Packet::read(data, Some(file_name))?;
        let id = packet.bbs.id.clone();
        let name = match packet.bbs.name.trim() {
            "" => id.clone(),
            name => name.to_string(),
        };
        let dir = self.dir.join(&id);
        let packets = dir.join("packets");
        std::fs::create_dir_all(&packets).map_err(|e| io(&packets, e))?;
        // Here already?
        let same = packet_files(&packets).into_iter().any(|p| {
            std::fs::metadata(&p).is_ok_and(|m| m.len() == data.len() as u64)
                && std::fs::read(&p).is_ok_and(|old| old == data)
        });
        if same {
            return Ok(Imported {
                id,
                name,
                new: 0,
                already: true,
            });
        }
        let mut before = self.load(&id).map(|b| b.packet).unwrap_or_default();
        let new = before.absorb(packet);
        let stamp = nightcarrier_book::file_time(now);
        let path = (0..1000)
            .map(|n| match n {
                0 => packets.join(format!("{stamp}.qwk")),
                // Sorts after the plain name, as it came later.
                n => packets.join(format!("{stamp}_{n}.qwk")),
            })
            .find(|p| !p.exists())
            .ok_or("too many packets at once")?;
        write_whole(&path, data)?;
        let mut state = read_state(&dir);
        state["name"] = json!(name);
        write_state(&dir, &state)?;
        Ok(Imported {
            id,
            name,
            new,
            already: false,
        })
    }

    /// A board's mail: all its packets, oldest first, as one.
    pub fn load(&self, id: &str) -> Result<Board, String> {
        let id = board_id(id).ok_or_else(|| format!("{id:?} isn't a board's QWK id"))?;
        let dir = self.dir.join(&id);
        let mut packet: Option<Packet> = None;
        let mut problems = Vec::new();
        for path in packet_files(&dir.join("packets")) {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let read = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|data| Packet::read(&data, Some(&format!("{id}.QWK"))));
            match read {
                Ok(p) => {
                    if p.damaged {
                        problems.push(format!("{name}: damaged, some messages are missing"));
                    }
                    match &mut packet {
                        Some(all) => {
                            all.absorb(p);
                        }
                        None => packet = Some(p),
                    }
                }
                Err(why) => problems.push(format!("{name}: {why}")),
            }
        }
        let packet = packet.ok_or_else(|| match problems.first() {
            Some(why) => why.clone(),
            None => format!("there's no mail from {id}"),
        })?;
        let state = read_state(&dir);
        let read = state["read"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair[0].as_u64()? as u32, pair[1].as_u64()? as u32)))
            .collect();
        Ok(Board {
            id,
            dir,
            packet,
            read,
            problems,
            dirty: false,
        })
    }

    /// Delete a board's packets and what was read of them.
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let id = board_id(id).ok_or_else(|| format!("{id:?} isn't a board's QWK id"))?;
        let dir = self.dir.join(id);
        std::fs::remove_dir_all(&dir).map_err(|e| io(&dir, e))
    }
}

/// The packets in a folder, oldest first (their names are their times).
fn packet_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "qwk"))
        .collect();
    files.sort();
    files
}

/// A board's `state.json`; an empty object if there's none or it's
/// unreadable (the mail itself is in the packets).
fn read_state(dir: &Path) -> Value {
    std::fs::read(dir.join("state.json"))
        .ok()
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn write_state(dir: &Path, state: &Value) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(state).expect("JSON");
    write_whole(&dir.join("state.json"), &text)
}

impl Board {
    pub fn is_read(&self, conference: u32, number: u32) -> bool {
        self.read.contains(&(conference, number))
    }

    pub fn mark_read(&mut self, conference: u32, number: u32) {
        self.dirty |= self.read.insert((conference, number));
    }

    pub fn mark_unread(&mut self, conference: u32, number: u32) {
        self.dirty |= self.read.remove(&(conference, number));
    }

    /// A message is written to you.
    pub fn to_you(&self, to: &str) -> bool {
        let you = self.packet.bbs.user.trim();
        !you.is_empty() && to.trim().eq_ignore_ascii_case(you)
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// Write what's been read. Other things kept in the file stay.
    pub fn save(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let mut state = read_state(&self.dir);
        let mut read: Vec<(u32, u32)> = self.read.iter().copied().collect();
        read.sort_unstable();
        state["read"] = json!(read);
        write_state(&self.dir, &state)?;
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nightcarrier_qwk::testing::{Extras, qwk, sample};

    pub(crate) fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nc-mail-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn packets_are_kept_joined_and_remembered() {
        let dir = temp("kept");
        let lib = Library::new(dir.clone());
        assert!(lib.boards().is_empty());
        let (bbs, conferences, messages) = sample();
        let first = qwk(&bbs, &conferences, &messages[..3], Extras::HeadersDat);
        let got = lib.import(&first, "VERT.QWK", 1_800_000_000).unwrap();
        assert_eq!(
            (got.id.as_str(), got.name.as_str(), got.new, got.already),
            ("VERT", "Vertrauen", 3, false)
        );
        // The same packet again, under another name: nothing new.
        let again = lib.import(&first, "VERT (1).QWK", 1_800_000_001).unwrap();
        assert!(again.already && again.new == 0);
        // The next packet overlaps the first by one message; same second.
        let second = qwk(&bbs, &conferences, &messages[2..], Extras::HeadersDat);
        assert_eq!(
            lib.import(&second, "vert.qwk", 1_800_000_000).unwrap().new,
            2
        );
        assert_eq!(packet_files(&dir.join("VERT/packets")).len(), 2);
        assert_eq!(
            lib.boards(),
            [BoardName {
                id: "VERT".into(),
                name: "Vertrauen".into()
            }]
        );
        let mut board = lib.load("vert").unwrap();
        assert_eq!(board.packet.messages, messages);
        assert!(board.problems.is_empty());
        assert!(board.to_you("greg") && !board.to_you("All"));
        // What's read is remembered, and nothing else in the file is lost.
        board.mark_read(1001, 4242);
        board.mark_read(0, 17);
        board.mark_unread(0, 17);
        assert!(board.dirty());
        board.save().unwrap();
        assert!(!board.dirty());
        let board = lib.load("VERT").unwrap();
        assert!(board.is_read(1001, 4242) && !board.is_read(0, 17));
        assert_eq!(read_state(&dir.join("VERT"))["name"], "Vertrauen");
        lib.delete("VERT").unwrap();
        assert!(lib.boards().is_empty() && lib.load("VERT").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_packets_and_names_are_refused_or_reported() {
        let dir = temp("bad");
        let lib = Library::new(dir.clone());
        assert!(lib.import(b"not a packet", "X.QWK", 0).is_err());
        assert!(!dir.exists(), "a refused packet leaves nothing behind");
        assert!(lib.load("../etc").is_err());
        assert!(lib.delete("..").is_err());
        let (bbs, conferences, messages) = sample();
        let good = qwk(&bbs, &conferences, &messages, Extras::None);
        lib.import(&good, "VERT.QWK", 5).unwrap();
        // A packet file damaged on disk since, and a state file too: the
        // rest still opens, and says so.
        std::fs::write(dir.join("VERT/packets/1999-01-01_000000.qwk"), b"junk").unwrap();
        std::fs::write(dir.join("VERT/state.json"), b"{ not json").unwrap();
        let board = lib.load("VERT").unwrap();
        assert_eq!(board.packet.messages.len(), messages.len());
        assert_eq!(board.problems.len(), 1);
        assert!(
            board.problems[0].starts_with("1999-01-01_000000.qwk: "),
            "{:?}",
            board.problems
        );
        // Folders that aren't boards are passed over.
        std::fs::create_dir_all(dir.join("not a board/packets")).unwrap();
        std::fs::create_dir_all(dir.join("vert/packets")).unwrap();
        std::fs::create_dir_all(dir.join("EMPTY")).unwrap();
        assert_eq!(lib.boards().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mail_lives_beside_unusual_settings() {
        let p = Path::new("/somewhere/else/config.json");
        assert_eq!(folder(Some(p)), Path::new("/somewhere/else/mail"));
        let usual = nightcarrier_book::Config::default_path();
        if let Some(u) = &usual {
            assert!(folder(Some(u)).ends_with("mail"));
            assert_ne!(folder(Some(u)), u.parent().unwrap().join("mail-x"));
        }
    }
}
