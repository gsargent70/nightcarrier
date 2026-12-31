//! Reading a `.QWK` packet: `CONTROL.DAT` (the board and its
//! conferences), `MESSAGES.DAT` (the messages, in 128-byte blocks) and,
//! from Synchronet boards, `HEADERS.DAT` (names and subjects too long for
//! the blocks, and which messages are UTF-8).

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use crate::text::{clean, decode};
use crate::{BLOCK, NEWLINE, zip};

/// The board a packet came from, as its `CONTROL.DAT` gives it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bbs {
    pub name: String,
    pub city: String,
    pub phone: String,
    pub sysop: String,
    /// Its QWK id: the name of its packets, and of the reply packet.
    pub id: String,
    /// Your name there, as the board wrote it.
    pub user: String,
    /// When the packet was made, as the board wrote it.
    pub date: String,
}

/// A message area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conference {
    pub number: u32,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Message {
    pub conference: u32,
    /// Its number on the board.
    pub number: u32,
    pub to: String,
    pub from: String,
    pub subject: String,
    /// `2026-12-26 21:05`, or what the packet had if that wasn't a date.
    pub when: String,
    pub private: bool,
    /// The number of the message it answers, 0 for none.
    pub reference: u32,
    /// Plain text, lines ended by `\n`.
    pub body: String,
}

/// A text file a board put in the packet: its welcome, news or a bulletin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bulletin {
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packet {
    pub bbs: Bbs,
    pub conferences: Vec<Conference>,
    pub messages: Vec<Message>,
    pub bulletins: Vec<Bulletin>,
    /// The board writes names and subjects longer than 25 characters, so
    /// replies may too.
    pub long_fields: bool,
    /// `MESSAGES.DAT` stopped making sense part-way: the messages before
    /// that are here.
    pub damaged: bool,
}

/// The most blocks one message may claim.
const MAX_BLOCKS: usize = 1 << 20;

impl Packet {
    /// Read a packet. `file_name` is the packet's own, for the board's id
    /// when `CONTROL.DAT` doesn't give one.
    pub fn read(data: &[u8], file_name: Option<&str>) -> Result<Packet, String> {
        let members = zip::read(data)?;
        let find = |name: &str| {
            members
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
                .map(|m| m.data.as_slice())
        };
        let control =
            find("CONTROL.DAT").ok_or("this isn't a QWK mail packet (it has no CONTROL.DAT)")?;
        let Control {
            mut bbs,
            mut conferences,
            texts,
        } = control_dat(control);
        if bbs.id.is_empty() {
            let stem = file_name.and_then(|n| n.split('.').next()).unwrap_or("");
            bbs.id = crate::board_id(stem)
                .ok_or("this packet doesn't say which board it's from (no QWK id)")?;
        }
        let headers_dat_file = find("HEADERS.DAT");
        let headers = headers_dat_file.map(headers_dat).unwrap_or_default();
        let mut packet = Packet {
            long_fields: headers_dat_file.is_some() || find("TOREADER.EXT").is_some(),
            ..Packet::default()
        };
        if let Some(data) = find("MESSAGES.DAT") {
            packet.read_messages(data, &headers);
        }
        let mut known: HashSet<u32> = conferences.iter().map(|c| c.number).collect();
        for m in &packet.messages {
            if known.insert(m.conference) {
                conferences.push(Conference {
                    number: m.conference,
                    name: unlisted(m.conference),
                });
            }
        }
        for m in &members {
            let upper = m.name.to_ascii_uppercase();
            let listed = texts.iter().any(|t| t.eq_ignore_ascii_case(&m.name));
            if listed || (upper.starts_with("BLT") && !upper.ends_with(".NDX")) {
                let text = clean(&m.data, None, false);
                if !text.is_empty() {
                    packet.bulletins.push(Bulletin {
                        name: m.name.clone(),
                        text,
                    });
                }
            }
        }
        packet.bbs = bbs;
        packet.conferences = conferences;
        Ok(packet)
    }

    /// Add a later packet from the same board: its messages join these
    /// (one that's here already, by conference and number, is replaced),
    /// and its board details, conference names and bulletins are the ones
    /// kept. Returns how many messages were new.
    pub fn absorb(&mut self, newer: Packet) -> usize {
        self.bbs = newer.bbs;
        // (Looked up, not searched for: a packet can list a great many.)
        let mut listed: HashMap<u32, usize> = HashMap::new();
        for (i, c) in self.conferences.iter().enumerate() {
            listed.entry(c.number).or_insert(i);
        }
        for c in newer.conferences {
            match listed.get(&c.number) {
                // Not for the name a conference gets when its packet
                // doesn't list it.
                Some(&i) if c.name != unlisted(c.number) => self.conferences[i].name = c.name,
                Some(_) => {}
                None => {
                    listed.insert(c.number, self.conferences.len());
                    self.conferences.push(c);
                }
            }
        }
        let mut place: HashMap<(u32, u32), usize> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| m.number != 0)
            .map(|(i, m)| ((m.conference, m.number), i))
            .collect();
        // A message without a number is the same one only if all of it
        // is: those are found by their hash (looking through them all for
        // each took hours on a packet of 100,000).
        let hash = |m: &Message| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            m.hash(&mut h);
            h.finish()
        };
        let mut loose: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, m) in self.messages.iter().enumerate() {
            if m.number == 0 {
                loose.entry(hash(m)).or_default().push(i);
            }
        }
        let mut added = 0;
        for m in newer.messages {
            if m.number == 0 {
                let same = loose.entry(hash(&m)).or_default();
                if !same.iter().any(|&i| self.messages[i] == m) {
                    same.push(self.messages.len());
                    self.messages.push(m);
                    added += 1;
                }
                continue;
            }
            let key = (m.conference, m.number);
            match place.get(&key) {
                Some(&i) => self.messages[i] = m,
                None => {
                    place.insert(key, self.messages.len());
                    self.messages.push(m);
                    added += 1;
                }
            }
        }
        if !newer.bulletins.is_empty() {
            self.bulletins = newer.bulletins;
        }
        self.long_fields |= newer.long_fields;
        self.damaged |= newer.damaged;
        added
    }

    fn read_messages(&mut self, data: &[u8], headers: &Headers) {
        // The first block is the mail door's own notice.
        let mut at = BLOCK;
        while let Some(head) = data.get(at..at + BLOCK) {
            // Padding after the last message.
            if head.iter().all(|&b| b == b' ' || b == 0) {
                at += BLOCK;
                continue;
            }
            let Some(blocks) = number(&head[116..122]).filter(|n| (1..=MAX_BLOCKS).contains(n))
            else {
                self.damaged = true;
                return;
            };
            let end = (at + blocks * BLOCK).min(data.len());
            let body = &data[at + BLOCK..end];
            let extra = headers.get(&at);
            if head[122] != 226 {
                let m = self.message(head, body, extra);
                self.messages.push(m);
            }
            at += blocks * BLOCK;
        }
    }

    fn message(&mut self, head: &[u8], body: &[u8], extra: Option<&Section>) -> Message {
        let key = |k: &str| extra.and_then(|s| s.get(k)).map(String::as_str);
        let utf8 = key("utf8").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let field = |range: std::ops::Range<usize>| decode(&head[range], false).trim().to_string();
        let mut m = Message {
            conference: u32::from(u16::from_le_bytes([head[123], head[124]])),
            number: number(&head[1..8]).unwrap_or(0) as u32,
            to: field(21..46),
            from: field(46..71),
            subject: field(71..96),
            when: when(&head[8..21]),
            private: matches!(head[0], b'*' | b'+'),
            reference: number(&head[108..116]).unwrap_or(0) as u32,
            body: clean(body, (!utf8).then_some(NEWLINE), utf8),
        };
        // Lines before the text that carry what the block had no room for.
        let mut lines = m.body.split('\n');
        let mut kludges = 0;
        for line in lines.by_ref() {
            let Some((name, value)) = line.split_once(':') else {
                break;
            };
            let value = value.trim().to_string();
            match name.to_ascii_lowercase().as_str() {
                "to" => m.to = value,
                "from" => m.from = value,
                "subject" => m.subject = value,
                "@via" | "@msgid" | "@reply" | "@tz" | "@replyto" => {
                    kludges += 1;
                    continue;
                }
                _ => break,
            }
            self.long_fields = true;
            kludges += 1;
        }
        if kludges > 0 {
            let rest: Vec<&str> = m
                .body
                .split('\n')
                .skip(kludges)
                .skip_while(|l| l.is_empty())
                .collect();
            m.body = rest.join("\n");
        }
        // HEADERS.DAT has the last word.
        if let Some(v) = key("to") {
            m.to = v.to_string();
        }
        if let Some(v) = key("sender") {
            m.from = v.to_string();
        }
        if let Some(v) = key("subject") {
            m.subject = v.to_string();
        }
        if let Some(n) = key("conference").and_then(|v| v.parse().ok()) {
            m.conference = n;
        }
        if let Some(v) = key("whenwritten").and_then(when_written) {
            m.when = v;
        }
        m
    }
}

/// What a conference is called when `CONTROL.DAT` doesn't list it.
fn unlisted(number: u32) -> String {
    format!("Conference {number}")
}

/// A number written in digits, with spaces or NULs around it.
fn number(field: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(field).ok()?;
    text.trim_matches([' ', '\0']).parse().ok()
}

/// `MM-DD-YYHH:MM` as `YYYY-MM-DD HH:MM`.
fn when(field: &[u8]) -> String {
    let two = |at: usize| number(&field[at..at + 2]).filter(|_| field[at].is_ascii_digit());
    let parts = (two(0), two(3), two(6), two(8), two(11));
    if let (Some(month), Some(day), Some(yy), Some(hour), Some(minute)) = parts
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
    {
        let year = if yy < 80 { 2000 + yy } else { 1900 + yy };
        return format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}");
    }
    let (date, time) = field.split_at(8);
    format!(
        "{} {}",
        decode(date, false).trim(),
        decode(time, false).trim()
    )
    .trim()
    .to_string()
}

/// `20190807093601-0700  c1e0` as `2019-08-07 09:36`.
fn when_written(value: &str) -> Option<String> {
    let d = value
        .get(..12)
        .filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
    Some(format!(
        "{}-{}-{} {}:{}",
        &d[..4],
        &d[4..6],
        &d[6..8],
        &d[8..10],
        &d[10..12]
    ))
}

struct Control {
    bbs: Bbs,
    conferences: Vec<Conference>,
    /// The names of the welcome, news and goodbye files.
    texts: Vec<String>,
}

fn control_dat(data: &[u8]) -> Control {
    let text = clean(data, None, false);
    let mut lines = text.split('\n').map(str::trim);
    let mut next = || lines.next().unwrap_or("").to_string();
    let mut bbs = Bbs {
        name: next(),
        city: next(),
        phone: next(),
        sysop: next(),
        ..Bbs::default()
    };
    // "serial number,ID"
    let id = next();
    bbs.id = id
        .rsplit_once(',')
        .and_then(|(_, id)| crate::board_id(id))
        .unwrap_or_default();
    bbs.date = next();
    bbs.user = next();
    // A menu name, a zero and the count of messages: unused.
    let _ = (next(), next(), next());
    // One less than the number of conferences.
    let count = next().parse::<usize>().map_or(0, |n| n.saturating_add(1));
    let mut conferences: Vec<Conference> = Vec::new();
    let mut known: HashSet<u32> = HashSet::new();
    let mut texts = Vec::new();
    while let Some(line) = lines.next() {
        match line.parse() {
            Ok(number) if conferences.len() < count => {
                let name = lines.next().unwrap_or("").to_string();
                if known.insert(number) {
                    conferences.push(Conference { number, name });
                }
            }
            _ if !line.is_empty() && texts.len() < 3 => texts.push(line.to_string()),
            _ => {}
        }
    }
    Control {
        bbs,
        conferences,
        texts,
    }
}

/// One message's lines of `HEADERS.DAT`, keys in lower case.
type Section = HashMap<String, String>;
/// `HEADERS.DAT`: sections by where their message's block starts in
/// `MESSAGES.DAT`.
type Headers = HashMap<usize, Section>;

fn headers_dat(data: &[u8]) -> Headers {
    // A message's lines are UTF-8 when it says so, and plain ASCII or the
    // PC set otherwise: read as UTF-8 where that works.
    let mut headers = Headers::new();
    let mut section: Option<usize> = None;
    for raw in data.split(|&b| b == b'\n') {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        let line = match std::str::from_utf8(raw) {
            Ok(s) => s.to_string(),
            Err(_) => decode(raw, false),
        };
        let line = line.trim_start();
        if let Some(name) = line.strip_prefix('[') {
            section = usize::from_str_radix(name.trim_end().trim_end_matches(']'), 16).ok();
            continue;
        }
        let (Some(at), Some(split)) = (section, line.find([':', '='])) else {
            continue;
        };
        let key = line[..split].trim().to_ascii_lowercase();
        let value = line[split + 1..].trim().to_string();
        // The first of a repeated key counts.
        headers.entry(at).or_default().entry(key).or_insert(value);
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Extras, qwk, sample};

    #[test]
    fn a_plain_packet_reads() {
        let (bbs, conferences, messages) = sample();
        let data = qwk(&bbs, &conferences, &messages, Extras::None);
        let p = Packet::read(&data, None).unwrap();
        assert_eq!(p.bbs, bbs);
        assert_eq!(p.conferences, conferences);
        assert!(!p.long_fields && !p.damaged);
        // The plain layout holds 25 characters of each name and subject.
        assert_eq!(p.messages.len(), messages.len());
        for (got, want) in p.messages.iter().zip(&messages) {
            let short = |s: &str| s.chars().take(25).collect::<String>().trim().to_string();
            assert_eq!(got.to, short(&want.to));
            assert_eq!(got.subject, short(&want.subject));
            assert_eq!(got.body, want.body);
            assert_eq!(
                (got.conference, got.number, got.private, got.reference),
                (want.conference, want.number, want.private, want.reference)
            );
            assert_eq!(got.when, want.when);
        }
        assert_eq!(p.bulletins.len(), 2);
        assert_eq!(p.bulletins[0].name, "HELLO");
        assert_eq!(p.bulletins[0].text, "Welcome to the board");
        assert_eq!(p.bulletins[1].name, "BLT-1.1");
    }

    /// Both ways of carrying long names and subjects give every message
    /// back whole.
    #[test]
    fn long_fields_arrive_whole() {
        let (bbs, conferences, messages) = sample();
        for extras in [Extras::Kludges, Extras::HeadersDat] {
            let data = qwk(&bbs, &conferences, &messages, extras);
            let p = Packet::read(&data, None).unwrap();
            assert!(p.long_fields, "{extras:?}");
            assert_eq!(p.messages, messages, "{extras:?}");
        }
    }

    #[test]
    fn utf8_messages_say_so_in_headers_dat() {
        let (bbs, conferences, mut messages) = sample();
        messages[0].body = "Grüße — こんにちは\nπ ≈ 3.14159".into();
        messages[0].subject = "Ünïcödé".into();
        let data = qwk(&bbs, &conferences, &messages, Extras::HeadersDat);
        let p = Packet::read(&data, None).unwrap();
        assert_eq!(p.messages[0], messages[0]);
    }

    #[test]
    fn the_file_name_gives_a_missing_id() {
        let (mut bbs, conferences, messages) = sample();
        bbs.id.clear();
        let data = qwk(&bbs, &conferences, &messages, Extras::None);
        let p = Packet::read(&data, Some("vert.qwk")).unwrap();
        assert_eq!(p.bbs.id, "VERT");
        let why = Packet::read(&data, Some("a very long name.qwk")).unwrap_err();
        assert!(why.contains("which board"), "{why}");
    }

    #[test]
    fn what_is_not_a_packet_is_refused() {
        let when = crate::Stamp {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
        };
        let z = zip::write(&[("README.TXT", b"hi")], when);
        assert!(Packet::read(&z, None).unwrap_err().contains("CONTROL.DAT"));
        assert!(Packet::read(b"junk", None).is_err());
    }

    /// A header whose length makes no sense ends the reading there, and
    /// says so; deleted messages are passed over.
    #[test]
    fn damage_keeps_what_came_before() {
        let (bbs, conferences, messages) = sample();
        let mut dat = crate::testing::messages_dat(&messages, Extras::None).0;
        // The second message's header starts after the first's blocks.
        let first: usize = number(&dat[BLOCK + 116..BLOCK + 122]).unwrap();
        let second = BLOCK + first * BLOCK;
        let mut hurt = dat.clone();
        hurt[second + 116..second + 122].copy_from_slice(b"what? ");
        let p = Packet::read(&crate::testing::pack(&bbs, &conferences, &hurt, None), None).unwrap();
        assert!(p.damaged);
        assert_eq!(p.messages.len(), 1);
        dat[second + 122] = 226;
        let p = Packet::read(&crate::testing::pack(&bbs, &conferences, &dat, None), None).unwrap();
        assert!(!p.damaged);
        assert_eq!(p.messages.len(), messages.len() - 1);
        // A length that runs past the end of the file (the last message,
        // which is only a header, and half the text before it are gone):
        // what's there is read.
        let cut = &dat[..dat.len() - BLOCK - 64];
        let p = Packet::read(&crate::testing::pack(&bbs, &conferences, cut, None), None).unwrap();
        assert_eq!(p.messages.len(), messages.len() - 2);
        assert_eq!(p.messages.last().unwrap().body, "x".repeat(64));
    }

    #[test]
    fn many_messages_without_numbers_join_quickly() {
        let (bbs, conferences, _) = crate::testing::sample();
        let lot = |from: u32| Packet {
            bbs: bbs.clone(),
            conferences: conferences.clone(),
            messages: (from..from + 30_000)
                .map(|i| Message {
                    subject: format!("Message {i}"),
                    ..Message::default()
                })
                .collect(),
            ..Packet::default()
        };
        let mut all = lot(0);
        let started = std::time::Instant::now();
        assert_eq!(all.absorb(lot(15_000)), 15_000);
        assert_eq!(all.messages.len(), 45_000);
        // Looking through them all for each one took far longer.
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    /// A packet that lists tens of thousands of conferences, with messages
    /// in as many more, is read and joined at once (MAIL-07).
    #[test]
    fn many_conferences_are_read_and_joined_quickly() {
        let quick = |what: &str, started: std::time::Instant| {
            let took = started.elapsed();
            assert!(took < std::time::Duration::from_secs(3), "{what}: {took:?}");
        };
        let (bbs, _, messages) = sample();
        let list = |from: u32| -> Vec<Conference> {
            (from..from + 60_000)
                .map(|number| Conference {
                    number,
                    name: format!("Area {number}"),
                })
                .collect()
        };
        let started = std::time::Instant::now();
        let control = super::control_dat(&crate::testing::control_dat(&bbs, &list(0)));
        assert_eq!(control.conferences.len(), 60_000);
        quick("CONTROL.DAT", started);

        let elsewhere: Vec<Message> = (0..60_000)
            .map(|i| Message {
                conference: i,
                number: i + 1,
                body: String::new(),
                ..messages[0].clone()
            })
            .collect();
        let packet = qwk(&bbs, &[], &elsewhere, Extras::None);
        let started = std::time::Instant::now();
        let mut all = Packet::read(&packet, None).unwrap();
        assert_eq!(all.conferences.len(), 60_000);
        quick("the messages' conferences", started);

        let newer = Packet {
            conferences: list(30_000),
            ..Packet::default()
        };
        let started = std::time::Instant::now();
        all.absorb(newer);
        assert_eq!(all.conferences.len(), 90_000);
        assert_eq!(all.conferences[40_000].name, "Area 40000");
        quick("joining", started);
    }

    #[test]
    fn a_later_packet_joins_an_earlier_one() {
        let (bbs, conferences, messages) = sample();
        let read = |c: &[Conference], m: &[Message]| {
            Packet::read(&qwk(&bbs, c, m, Extras::HeadersDat), None).unwrap()
        };
        let mut all = read(&conferences[..2], &messages[..3]);
        // The next packet repeats one message (edited since), brings two
        // new ones and a conference, and renames another.
        let mut later = messages[2..].to_vec();
        later[0].body = "A private word, corrected.".into();
        let mut renamed = conferences[1..].to_vec();
        renamed[0].name = "General Chat".into();
        assert_eq!(all.absorb(read(&renamed, &later)), 2);
        assert_eq!(all.messages.len(), 5);
        assert_eq!(all.messages[2].body, "A private word, corrected.");
        assert_eq!(all.messages[..2], messages[..2]);
        let names: Vec<&str> = all.conferences.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["E-mail", "General Chat", "Retro Computing"]);
        // The same packet again adds nothing.
        assert_eq!(all.absorb(read(&renamed, &later)), 0);
        assert_eq!(all.messages.len(), 5);
        // Messages without numbers: the same text once, another kept.
        let mut blank = messages[0].clone();
        blank.number = 0;
        let mut other = blank.clone();
        other.body = "Different".into();
        assert_eq!(all.absorb(read(&conferences, &[blank.clone(), other])), 2);
        assert_eq!(all.absorb(read(&conferences, &[blank])), 0);
        assert_eq!(all.messages.len(), 7);
    }

    #[test]
    fn dates_read_both_ways() {
        assert_eq!(when(b"12-26-2621:05"), "2026-12-26 21:05");
        assert_eq!(when(b"02-28-9503:22"), "1995-02-28 03:22");
        assert_eq!(when(b"13-40-2699:99"), "13-40-26 99:99");
        assert_eq!(
            when_written("20190807093601-0700  c1e0").as_deref(),
            Some("2019-08-07 09:36")
        );
        assert_eq!(when_written("soon"), None);
    }
}
