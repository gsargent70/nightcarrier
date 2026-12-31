//! The offline mail kept on disk (MAIL-02): every packet a board has
//! sent, in a folder per board, and what you've read of it.
//!
//! ```text
//! mail/
//!   VERT/
//!     packets/2026-12-26_210500.qwk   each packet as it arrived
//!     state.json                      the board's name, where it's called
//!                                     (MAIL-04), what's been read, replies
//!                                     waiting and sent
//!     VERT.REP                        the reply packet, while it's uploaded
//! ```
//!
//! A board's packets are read again each time its mail is opened and
//! joined into one set of messages, so nothing here can damage them.
//!
//! Two copies of the program can have the same mail open (a file manager
//! starts one for each packet, MAIL-05), so a change is made to what's on
//! disk at that moment, never by writing back what was loaded earlier.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use nightcarrier_qwk::{Packet, Reply, Stamp, board_id};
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

/// The file is a mail packet, by its name.
pub fn is_packet(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("qwk"))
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

/// Where a board with mail is called (MAIL-04): an address-book entry's
/// address, and its name to tell two entries for one address apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// `host:port`, as [`nightcarrier_book::board_key`] writes it.
    pub at: String,
    pub name: String,
}

impl Line {
    pub fn new(name: &str, address: &str, port: u16) -> Line {
        Line {
            at: nightcarrier_book::board_key(address, port),
            name: name.to_string(),
        }
    }

    /// The host alone: one board often answers on several ports, and on
    /// Telnet and WebSocket.
    fn host(&self) -> String {
        let address = self.at.rsplit_once(':').map_or(&*self.at, |(a, _)| a);
        match nightcarrier_book::WebSocketAddress::parse(address) {
            Some(ws) => ws.host,
            None => address.to_string(),
        }
    }
}

/// A board with replies waiting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub board: BoardName,
    pub replies: usize,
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

/// A message being written, not yet kept to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfinished {
    pub reply: Reply,
    /// The waiting reply it's a change to.
    pub of: Option<Reply>,
}

/// One board's mail, from all its packets.
#[derive(Debug)]
pub struct Board {
    pub id: String,
    dir: PathBuf,
    pub packet: Packet,
    /// Where it's called, the latest first; empty when that isn't known.
    pub lines: Vec<Line>,
    /// Messages read, by conference and number.
    read: HashSet<(u32, u32)>,
    /// Replies and new messages waiting to be sent (MAIL-03).
    replies: Vec<Reply>,
    /// The last ones sent, newest last.
    sent: Vec<Reply>,
    /// A message being written when the window was last closed (MAIL-06).
    draft: Option<Unfinished>,
    /// It's different from what's on disk.
    draft_changed: bool,
    /// Packets that couldn't be read, and why.
    pub problems: Vec<String>,
    /// Messages marked read (`true`) or unread since the last
    /// [`Board::save`].
    marks: HashMap<(u32, u32), bool>,
}

/// Names Windows keeps for devices: no folder can have one.
fn reserved(id: &str) -> bool {
    let numbered = |stem: &str| {
        id.strip_prefix(stem)
            .is_some_and(|n| n.len() == 1 && n != "0" && n.bytes().all(|b| b.is_ascii_digit()))
    };
    matches!(id, "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

fn io(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Write `data` to `path` whole or not at all.
fn write_whole(path: &Path, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let part = path.with_extension("part");
    // On the disk before it takes the old file's place, so a power cut
    // leaves one or the other, never a cut-off file.
    std::fs::File::create(&part)
        .and_then(|mut f| {
            f.write_all(data)?;
            f.sync_all()
        })
        .map_err(|e| io(&part, e))?;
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
                let state = read_state(&self.dir.join(&id)).unwrap_or_default();
                let name = state.0["name"].as_str().unwrap_or(&id).to_string();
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
        if reserved(&id) {
            return Err(format!(
                "this board's ID, {id}, can't be a folder's name on every system, \
                 so its mail can't be kept"
            ));
        }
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
        // Before anything is written: a state file that can't be read
        // stops the packet coming in at all.
        let (mut state, _) = read_state(&dir)?;
        write_whole(&path, data)?;
        state["name"] = json!(name);
        write_state(&dir, &state)?;
        Ok(Imported {
            id,
            name,
            new,
            already: false,
        })
    }

    /// A board with a message still being written, if there is one.
    pub fn unfinished(&self) -> Option<String> {
        self.boards().into_iter().map(|b| b.id).find(|id| {
            let state = read_state(&self.dir.join(id));
            state.is_ok_and(|(s, _)| s.get("draft").and_then(unfinished_in).is_some())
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
        let (state, spoilt) = read_state(&dir)?;
        problems.extend(spoilt);
        Ok(Board {
            id,
            dir,
            packet,
            lines: lines_in(&state["calls"]),
            read: read_in(&state["read"]),
            replies: replies_in(&state["replies"]),
            sent: replies_in(&state["sent"]),
            draft: state.get("draft").and_then(unfinished_in),
            draft_changed: false,
            problems,
            marks: HashMap::new(),
        })
    }

    /// The boards with replies to offer on a call to `call` (MAIL-04).
    ///
    /// Mail known to come from there is all that's offered. When no mail
    /// is, the boards whose own address isn't known are: `known` says
    /// whether an address is still in the address book, as a board that
    /// moved is as good as unknown.
    pub fn waiting_for(&self, call: &Line, known: impl Fn(&Line) -> bool) -> Vec<Waiting> {
        let boards: Vec<(Waiting, Vec<Line>)> = self
            .boards()
            .into_iter()
            .map(|board| {
                let (state, _) = read_state(&self.dir.join(&board.id)).unwrap_or_default();
                let replies = replies_in(&state["replies"]).len();
                (Waiting { board, replies }, lines_in(&state["calls"]))
            })
            .collect();
        let here = |same: &dyn Fn(&Line) -> bool| -> Vec<Waiting> {
            boards
                .iter()
                .filter(|(_, lines)| lines.iter().any(same))
                .map(|(w, _)| w.clone())
                .collect()
        };
        let mut found = here(&|l| l.at == call.at);
        if found.is_empty() {
            found = here(&|l| l.host() == call.host());
        }
        if found.is_empty() {
            found = boards
                .iter()
                .filter(|(_, lines)| !lines.iter().any(&known))
                .map(|(w, _)| w.clone())
                .collect();
        }
        found.retain(|w| w.replies > 0);
        found
    }

    /// Mail from the board `id` came from `line`, or its replies went
    /// there: remember it, ahead of the board's other addresses.
    pub fn called_at(&self, id: &str, line: &Line) -> Result<(), String> {
        self.set_lines(id, |lines| {
            lines.retain(|l| l.at != line.at);
            lines.insert(0, line.clone());
            lines.truncate(LINES_KEPT);
        })
    }

    /// The user's own choice of where the board `id` is called (`None`:
    /// not known).
    pub fn choose_line(&self, id: &str, line: Option<&Line>) -> Result<(), String> {
        self.set_lines(id, |lines| *lines = line.into_iter().cloned().collect())
    }

    fn set_lines(&self, id: &str, change: impl FnOnce(&mut Vec<Line>)) -> Result<(), String> {
        let id = board_id(id).ok_or_else(|| format!("{id:?} isn't a board's QWK id"))?;
        let dir = self.dir.join(id);
        let (mut state, _) = read_state(&dir)?;
        let before = lines_in(&state["calls"]);
        let mut lines = before.clone();
        change(&mut lines);
        if lines == before {
            return Ok(());
        }
        state["calls"] = lines
            .iter()
            .map(|l| json!({"at": l.at, "name": l.name}))
            .collect();
        write_state(&dir, &state)
    }

    /// Delete a board's packets, what was read of them, and its replies.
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

/// The most addresses remembered for a board.
const LINES_KEPT: usize = 8;

fn lines_in(list: &Value) -> Vec<Line> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            Some(Line {
                at: l["at"].as_str()?.to_string(),
                name: l["name"].as_str().unwrap_or("").to_string(),
            })
        })
        .collect()
}

fn read_in(list: &Value) -> HashSet<(u32, u32)> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|pair| Some((pair[0].as_u64()? as u32, pair[1].as_u64()? as u32)))
        .collect()
}

/// The most sent replies kept, for looking back.
const SENT_KEPT: usize = 200;

fn replies_in(list: &Value) -> Vec<Reply> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(reply_in)
        .collect()
}

fn reply_in(r: &Value) -> Option<Reply> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    r.is_object().then(|| Reply {
        conference: r["conference"].as_u64().unwrap_or(0) as u32,
        to: text(&r["to"]),
        subject: text(&r["subject"]),
        body: text(&r["body"]),
        private: r["private"].as_bool().unwrap_or(false),
        reference: r["reference"].as_u64().unwrap_or(0) as u32,
    })
}

fn replies_out(replies: &[Reply]) -> Value {
    replies.iter().map(reply_out).collect()
}

fn reply_out(r: &Reply) -> Value {
    json!({
        "conference": r.conference,
        "to": r.to,
        "subject": r.subject,
        "body": r.body,
        "private": r.private,
        "reference": r.reference,
    })
}

fn unfinished_in(draft: &Value) -> Option<Unfinished> {
    Some(Unfinished {
        reply: reply_in(&draft["reply"])?,
        of: reply_in(&draft["of"]),
    })
}

/// The time `now` (seconds since 1970) as replies are stamped. UTC: the
/// board puts its own time on what it takes in.
pub fn stamp(now: u64) -> Stamp {
    let (year, month, day, hour, minute) = nightcarrier_book::date_time(now);
    Stamp {
        year,
        month,
        day,
        hour,
        minute,
    }
}

/// A board's `state.json`: an empty object if there's none yet.
///
/// A file that can't be read just now is an error, so nothing is written
/// over it. One that makes no sense is set aside as `state.json.bad`
/// before anything replaces it, and the second value says so.
fn read_state(dir: &Path) -> Result<(Value, Option<String>), String> {
    let path = dir.join("state.json");
    let data = match std::fs::read(&path) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((json!({}), None)),
        Err(e) => return Err(io(&path, e)),
    };
    match serde_json::from_slice::<Value>(&data) {
        Ok(state) if state.is_object() => Ok((state, None)),
        _ => {
            let bad = dir.join("state.json.bad");
            std::fs::copy(&path, &bad).map_err(|e| io(&bad, e))?;
            Ok((
                json!({}),
                Some(format!(
                    "The list of what you've read and your replies couldn't be read, \
                     and starts again. The old file is kept as {}",
                    bad.display()
                )),
            ))
        }
    }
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
        if self.read.insert((conference, number)) {
            self.marks.insert((conference, number), true);
        }
    }

    pub fn mark_unread(&mut self, conference: u32, number: u32) {
        if self.read.remove(&(conference, number)) {
            self.marks.insert((conference, number), false);
        }
    }

    /// A message is written to you.
    pub fn to_you(&self, to: &str) -> bool {
        let you = self.packet.bbs.user.trim();
        !you.is_empty() && to.trim().eq_ignore_ascii_case(you)
    }

    /// There are changes [`Board::save`] hasn't written.
    pub fn dirty(&self) -> bool {
        !self.marks.is_empty() || self.draft_changed
    }

    /// The message that was being written when this was last saved.
    pub fn draft(&self) -> Option<&Unfinished> {
        self.draft.as_ref()
    }

    /// What's being written now, for the next save. Whether it changed.
    pub fn set_draft(&mut self, draft: Option<Unfinished>) -> bool {
        let changed = self.draft != draft;
        if changed {
            self.draft = draft;
            self.draft_changed = true;
        }
        changed
    }

    /// The replies waiting to be sent.
    pub fn replies(&self) -> &[Reply] {
        &self.replies
    }

    /// The replies sent, oldest first.
    pub fn sent(&self) -> &[Reply] {
        &self.sent
    }

    /// Keep a reply to send: a new one, or in place of waiting reply `at`.
    /// Saved at once.
    pub fn keep_reply(&mut self, at: Option<usize>, reply: Reply) -> Result<(), String> {
        let old = at.and_then(|i| self.replies.get(i)).cloned();
        self.change(|replies, _| {
            // Gone meanwhile (sent, say): what was written is a new one.
            match old.and_then(|old| replies.iter_mut().find(|r| **r == old)) {
                Some(old) => *old = reply,
                None => replies.push(reply),
            }
        })
    }

    pub fn delete_reply(&mut self, at: usize) -> Result<(), String> {
        let Some(old) = self.replies.get(at).cloned() else {
            return Ok(());
        };
        self.change(|replies, _| {
            if let Some(i) = replies.iter().position(|r| *r == old) {
                replies.remove(i);
            }
        })
    }

    /// Where the reply packet is written for uploading.
    pub fn rep_path(&self) -> PathBuf {
        self.dir.join(format!("{}.REP", self.id))
    }

    /// The reply packet for the waiting replies, as a file's contents.
    pub fn rep(&self, now: u64) -> Result<Vec<u8>, String> {
        let from = self.packet.bbs.user.trim();
        if from.is_empty() {
            return Err("this board's packets don't say what your name is there".into());
        }
        nightcarrier_qwk::rep(
            &self.id,
            from,
            &self.replies,
            self.packet.long_fields,
            stamp(now),
        )
    }

    /// Write the reply packet to [`Board::rep_path`], ready to upload.
    pub fn write_rep(&self, now: u64) -> Result<PathBuf, String> {
        let path = self.rep_path();
        write_whole(&path, &self.rep(now)?)?;
        Ok(path)
    }

    /// The replies in `went` have reached the board: those of them still
    /// waiting are sent now (one written or changed since isn't), and
    /// the packet written for the upload goes.
    pub fn mark_sent(&mut self, went: &[Reply]) -> Result<usize, String> {
        let mut n = 0;
        self.change(|replies, sent| {
            for r in went {
                if let Some(at) = replies.iter().position(|w| w == r) {
                    sent.push(replies.remove(at));
                    n += 1;
                }
            }
            let extra = sent.len().saturating_sub(SENT_KEPT);
            sent.drain(..extra);
        })?;
        let _ = std::fs::remove_file(self.rep_path());
        Ok(n)
    }

    /// Write what's been read since the last time, and what's being
    /// written.
    pub fn save(&mut self) -> Result<(), String> {
        if !self.dirty() {
            return Ok(());
        }
        let (mut state, _) = read_state(&self.dir)?;
        let read = self.marked(&mut state);
        self.put_draft(&mut state);
        write_state(&self.dir, &state)?;
        self.read = read;
        self.marks.clear();
        self.draft_changed = false;
        Ok(())
    }

    /// Put what's being written in `state`, if that changed here.
    fn put_draft(&self, state: &mut Value) {
        if !self.draft_changed {
            return;
        }
        match &self.draft {
            Some(d) => {
                state["draft"] = json!({
                    "reply": reply_out(&d.reply),
                    "of": d.of.as_ref().map(reply_out),
                });
            }
            None => {
                if let Some(state) = state.as_object_mut() {
                    state.remove("draft");
                }
            }
        }
    }

    /// Put what's been marked since the last save in `state`: all that's
    /// read now.
    fn marked(&self, state: &mut Value) -> HashSet<(u32, u32)> {
        let mut read = match state.get("read") {
            Some(list) => read_in(list),
            None => self.read.clone(),
        };
        for (&message, &is_read) in &self.marks {
            if is_read {
                read.insert(message);
            } else {
                read.remove(&message);
            }
        }
        let mut list: Vec<(u32, u32)> = read.iter().copied().collect();
        list.sort_unstable();
        state["read"] = json!(list);
        read
    }

    /// Change the replies waiting and sent, and write them with what's
    /// been read. The change is made to what's on disk now, which another
    /// copy of the program may have added to; nothing here changes if it
    /// can't be written. Other things kept in the file stay.
    fn change(
        &mut self,
        edit: impl FnOnce(&mut Vec<Reply>, &mut Vec<Reply>),
    ) -> Result<(), String> {
        let (mut state, _) = read_state(&self.dir)?;
        // A file that lost its lists (spoilt, or gone) gets back what was
        // loaded from it.
        let list = |name: &str, loaded: &[Reply]| match state.get(name) {
            Some(list) => replies_in(list),
            None => loaded.to_vec(),
        };
        let mut replies = list("replies", &self.replies);
        let mut sent = list("sent", &self.sent);
        edit(&mut replies, &mut sent);
        let read = self.marked(&mut state);
        self.put_draft(&mut state);
        state["replies"] = replies_out(&replies);
        state["sent"] = replies_out(&sent);
        write_state(&self.dir, &state)?;
        self.read = read;
        self.replies = replies;
        self.sent = sent;
        self.marks.clear();
        self.draft_changed = false;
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
        assert_eq!(
            read_state(&dir.join("VERT")).unwrap().0["name"],
            "Vertrauen"
        );
        lib.delete("VERT").unwrap();
        assert!(lib.boards().is_empty() && lib.load("VERT").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A state file that makes no sense is set aside, not lost; one that
    /// can't be read just now is never written over.
    #[test]
    fn a_state_file_in_trouble_is_never_written_over() {
        let dir = temp("state");
        let lib = Library::new(dir.clone());
        let now = 1_798_319_100;
        let (bbs, conferences, messages) = sample();
        let mail = qwk(&bbs, &conferences, &messages, Extras::None);
        lib.import(&mail, "VERT.QWK", now).unwrap();
        let state = dir.join("VERT/state.json");
        let mut board = lib.load("VERT").unwrap();
        let reply = Reply {
            to: "All".into(),
            subject: "Kept".into(),
            body: "Text".into(),
            ..Reply::default()
        };
        board.keep_reply(None, reply).unwrap();
        // Cut short, as a power cut might leave it.
        let whole = std::fs::read(&state).unwrap();
        std::fs::write(&state, &whole[..whole.len() / 2]).unwrap();
        let mut again = lib.load("VERT").unwrap();
        assert!(again.replies().is_empty());
        assert_eq!(again.problems.len(), 1);
        assert!(
            again.problems[0].contains("state.json.bad"),
            "{:?}",
            again.problems
        );
        again.mark_read(0, 1);
        again.save().unwrap();
        let bad = std::fs::read(dir.join("VERT/state.json.bad")).unwrap();
        assert_eq!(bad, &whole[..whole.len() / 2]);
        // Not readable at all (a folder stands in for a locked file):
        // nothing loads, and nothing is written.
        std::fs::remove_file(&state).unwrap();
        std::fs::create_dir(&state).unwrap();
        assert!(lib.load("VERT").is_err());
        assert!(
            lib.import(
                &qwk(&bbs, &conferences, &messages[..3], Extras::None),
                "VERT.QWK",
                now + 60
            )
            .is_err()
        );
        assert!(again.keep_reply(None, Reply::default()).is_err());
        assert!(state.is_dir());
        assert_eq!(packet_files(&dir.join("VERT/packets")).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn device_names_are_not_folders() {
        for id in ["CON", "NUL", "AUX", "PRN", "COM1", "LPT9"] {
            assert!(reserved(id), "{id}");
        }
        for id in ["VERT", "COM", "COM0", "COM10", "CONS", "LPT"] {
            assert!(!reserved(id), "{id}");
        }
        let dir = temp("device");
        let lib = Library::new(dir.clone());
        let (mut bbs, conferences, messages) = sample();
        bbs.id = "CON".into();
        let packet = qwk(&bbs, &conferences, &messages, Extras::None);
        let why = lib.import(&packet, "CON.QWK", 0).unwrap_err();
        assert!(why.contains("CON, can't be a folder's name"), "{why}");
        assert!(!dir.join("CON").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replies_wait_on_disk_until_they_are_sent() {
        let dir = temp("replies");
        let lib = Library::new(dir.clone());
        let (bbs, conferences, messages) = sample();
        let data = qwk(&bbs, &conferences, &messages, Extras::HeadersDat);
        lib.import(&data, "VERT.QWK", 0).unwrap();
        let call = Line::new("Anywhere", "bbs.example", 23);
        let waiting = || lib.waiting_for(&call, |_| true);
        assert!(waiting().is_empty());
        let mut board = lib.load("VERT").unwrap();
        assert!(board.rep(0).is_err(), "nothing to send yet");
        let reply = |subject: &str| Reply {
            conference: 1001,
            to: "Digital Man".into(),
            subject: subject.into(),
            body: "Thanks.\nSee you.".into(),
            private: true,
            reference: 4242,
        };
        board.keep_reply(None, reply("First")).unwrap();
        board.keep_reply(None, reply("Second")).unwrap();
        board.keep_reply(Some(0), reply("First, edited")).unwrap();
        board.keep_reply(None, reply("Third")).unwrap();
        board.delete_reply(2).unwrap();
        // On disk at once, and counted for the upload offer.
        let again = lib.load("VERT").unwrap();
        assert_eq!(again.replies(), [reply("First, edited"), reply("Second")]);
        assert_eq!(waiting().len(), 1);
        assert_eq!(waiting()[0].replies, 2);
        // The packet: from the name the board knows you by, at the time
        // given (2026-12-26 21:05 UTC).
        let path = board.write_rep(1_798_319_100).unwrap();
        assert_eq!(path, dir.join("VERT/VERT.REP"));
        let members = nightcarrier_qwk::zip::read(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(members[0].name, "VERT.MSG");
        let msg = &members[0].data;
        assert_eq!(&msg[128 + 1..128 + 21], b"1001   12-26-2621:05");
        assert_eq!(&msg[128 + 46..128 + 50], b"GREG");
        assert_eq!(&msg[128 + 71..128 + 84], b"First, edited");
        // Sent: nothing waits, the packet has gone, the record stays.
        let went = board.replies().to_vec();
        // One written while the packet was on its way stays.
        let mut late = went[0].clone();
        late.body = "Written during the upload".into();
        board.keep_reply(None, late.clone()).unwrap();
        assert_eq!(board.mark_sent(&went).unwrap(), 2);
        assert_eq!(board.replies(), std::slice::from_ref(&late));
        assert_eq!(board.mark_sent(&went).unwrap(), 0);
        assert_eq!(board.mark_sent(&[late]).unwrap(), 1);
        assert!(!path.exists() && waiting().is_empty());
        let again = lib.load("VERT").unwrap();
        assert!(again.replies().is_empty());
        assert_eq!(again.sent().len(), 3);
        assert!(again.is_read(0, 0) == board.is_read(0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Three boards' mail in `dir`, each with a reply waiting.
    fn three_boards(dir: &Path) -> Library {
        let lib = Library::new(dir.to_path_buf());
        for id in ["ONE", "TWO", "THREE"] {
            let (mut bbs, conferences, messages) = sample();
            bbs.id = id.into();
            bbs.name = format!("Board {id}");
            let data = qwk(&bbs, &conferences, &messages, Extras::None);
            lib.import(&data, &format!("{id}.QWK"), 0).unwrap();
            let mut board = lib.load(id).unwrap();
            board.keep_reply(None, written("Hello")).unwrap();
        }
        lib
    }

    fn written(subject: &str) -> Reply {
        Reply {
            to: "All".into(),
            subject: subject.into(),
            body: "Text".into(),
            ..Reply::default()
        }
    }

    /// Only the called board's replies are offered (MAIL-04); mail whose
    /// board isn't known is offered where nothing else is.
    #[test]
    fn replies_are_offered_to_their_own_board() {
        let dir = temp("lines");
        let lib = three_boards(&dir);
        let one = Line::new("One", "One.Example", 23);
        let two = Line::new("Two", "two.example", 23);
        let offered = |call: &Line, book: &[&Line]| -> Vec<String> {
            lib.waiting_for(call, |l| book.iter().any(|b| b.at == l.at))
                .into_iter()
                .map(|w| w.board.id)
                .collect()
        };
        let book = [&one, &two];
        // Mail from before boards were remembered: all of it.
        assert!(lib.load("ONE").unwrap().lines.is_empty());
        assert_eq!(offered(&one, &book), ["ONE", "THREE", "TWO"]);
        lib.called_at("ONE", &one).unwrap();
        assert_eq!(offered(&one, &book), ["ONE"]);
        assert_eq!(offered(&two, &book), ["THREE", "TWO"]);
        lib.called_at("TWO", &two).unwrap();
        assert_eq!(offered(&two, &book), ["TWO"]);
        // The same host by another way in is the same board; two boards
        // on one host are told apart by the port.
        for (address, port) in [("one.example", 22), ("wss://one.example/bbs", 443)] {
            assert_eq!(offered(&Line::new("", address, port), &book), ["ONE"]);
        }
        let other = Line::new("Other", "one.example", 2323);
        lib.called_at("THREE", &other).unwrap();
        let book = [&one, &two, &other];
        assert_eq!(offered(&one, &book), ["ONE"]);
        assert_eq!(offered(&other, &book), ["THREE"]);
        let nowhere = Line::new("New", "new.example", 23);
        assert!(offered(&nowhere, &book).is_empty());
        // An entry that's gone or was changed: that mail isn't lost.
        assert_eq!(offered(&nowhere, &[&two, &other]), ["ONE"]);
        // Nothing waiting for the board called: nobody else's either.
        lib.load("ONE").unwrap().delete_reply(0).unwrap();
        lib.choose_line("THREE", None).unwrap();
        assert!(offered(&one, &book).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A board's addresses stay through everything else that's saved, and
    /// saving them costs nothing else.
    #[test]
    fn where_a_board_is_called_is_kept() {
        let dir = temp("called");
        let lib = three_boards(&dir);
        let line = |n: u16| Line::new(&format!("Entry {n}"), "BBS.example", n);
        let mut board = lib.load("ONE").unwrap();
        board.mark_read(0, 17);
        lib.called_at("ONE", &line(1)).unwrap();
        lib.called_at("ONE", &line(2)).unwrap();
        lib.called_at("ONE", &line(1)).unwrap();
        board.save().unwrap();
        board.keep_reply(None, written("Again")).unwrap();
        let again = lib.load("ONE").unwrap();
        assert_eq!(again.lines, [line(1), line(2)]);
        assert_eq!(again.lines[0].at, "bbs.example:1");
        assert_eq!(again.replies().len(), 2);
        assert!(again.is_read(0, 17));
        // The next packet keeps them too.
        let (mut bbs, conferences, messages) = sample();
        bbs.id = "ONE".into();
        let data = qwk(&bbs, &conferences, &messages[..2], Extras::None);
        lib.import(&data, "ONE.QWK", 60).unwrap();
        assert_eq!(lib.load("ONE").unwrap().lines.len(), 2);
        lib.choose_line("ONE", Some(&line(3))).unwrap();
        assert_eq!(lib.load("ONE").unwrap().lines, [line(3)]);
        for n in 10..40 {
            lib.called_at("ONE", &line(n)).unwrap();
        }
        let lines = lib.load("ONE").unwrap().lines;
        assert_eq!((lines.len(), &lines[0]), (LINES_KEPT, &line(39)));
        assert!(lib.called_at("../etc", &line(1)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two copies of the program with one board's mail open (MAIL-05):
    /// neither writes over what the other did.
    #[test]
    fn two_copies_keep_each_others_changes() {
        let dir = temp("copies");
        let lib = three_boards(&dir);
        let mut a = lib.load("ONE").unwrap();
        let mut b = lib.load("ONE").unwrap();
        a.mark_read(0, 17);
        b.keep_reply(None, written("From b")).unwrap();
        b.mark_read(1001, 4242);
        a.save().unwrap();
        b.save().unwrap();
        a.keep_reply(None, written("From a")).unwrap();
        let now = lib.load("ONE").unwrap();
        let all = [written("Hello"), written("From b"), written("From a")];
        assert_eq!(now.replies(), all);
        assert_eq!(a.replies(), all);
        assert!(now.is_read(0, 17) && now.is_read(1001, 4242));
        // One copy sends the first while the other changes and deletes.
        b.mark_sent(&[written("Hello")]).unwrap();
        a.keep_reply(Some(1), written("From b, edited")).unwrap();
        assert_eq!(a.replies(), [written("From b, edited"), written("From a")]);
        a.delete_reply(1).unwrap();
        // One that has changed since isn't the one b deletes.
        b.delete_reply(0).unwrap();
        // Changing one that has gone keeps what was written.
        let mut late = lib.load("ONE").unwrap();
        assert_eq!(late.replies(), [written("From b, edited")]);
        a.delete_reply(0).unwrap();
        late.keep_reply(Some(0), written("Not lost")).unwrap();
        let now = lib.load("ONE").unwrap();
        assert_eq!(now.sent(), [written("Hello")]);
        assert_eq!(now.replies(), [written("Not lost")]);
        // A state file spoilt while the mail is open gets it all back.
        std::fs::write(dir.join("ONE/state.json"), b"{ not json").unwrap();
        late.mark_read(0, 9);
        late.save().unwrap();
        late.keep_reply(None, written("After")).unwrap();
        let now = lib.load("ONE").unwrap();
        assert_eq!(now.replies(), [written("Not lost"), written("After")]);
        assert_eq!(now.sent().len(), 1);
        assert!(now.is_read(0, 17) && now.is_read(0, 9));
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
        assert_eq!(board.problems.len(), 2);
        assert!(board.problems[1].contains("state.json.bad"));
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
