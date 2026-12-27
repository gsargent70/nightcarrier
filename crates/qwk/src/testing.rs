//! Packets made the way a board's mail door makes them, for tests here,
//! in the fuzzer and in the app. Not used by the program itself.

use nightcarrier_ansi::cp437;

use crate::text::encode;
use crate::{BLOCK, Bbs, Conference, Message, NEWLINE, Stamp, zip};

/// How a packet carries names and subjects of more than 25 characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extras {
    /// It doesn't: they're cut.
    None,
    /// On `To:` and `Subject:` lines before the text (QWKE).
    Kludges,
    /// In `HEADERS.DAT` (Synchronet), which also marks UTF-8 messages.
    HeadersDat,
}

const WHEN: Stamp = Stamp {
    year: 2026,
    month: 12,
    day: 26,
    hour: 21,
    minute: 5,
};

/// A board, its conferences and a few messages of every kind.
pub fn sample() -> (Bbs, Vec<Conference>, Vec<Message>) {
    let bbs = Bbs {
        name: "Vertrauen".into(),
        city: "Riverside, CA".into(),
        phone: "000-000-0000".into(),
        sysop: "Digital Man".into(),
        id: "VERT".into(),
        user: "GREG".into(),
        date: "12-26-2026,21:05:00".into(),
    };
    let conference = |number, name: &str| Conference {
        number,
        name: name.into(),
    };
    let conferences = vec![
        conference(0, "E-mail"),
        conference(1001, "General"),
        conference(2003, "Retro Computing"),
    ];
    let message = |conference, number, to: &str, from: &str, subject: &str, body: &str| Message {
        conference,
        number,
        to: to.into(),
        from: from.into(),
        subject: subject.into(),
        when: "2026-12-25 18:30".into(),
        private: false,
        reference: 0,
        body: body.into(),
    };
    let mut messages = vec![
        message(
            1001,
            4242,
            "All",
            "Digital Man",
            "Welcome",
            "Hello and welcome.\n\nThe café is open: ┌─┐ 50% off.\n\n---\n * Origin: Vertrauen",
        ),
        message(
            1001,
            4243,
            "Digital Man",
            "A Caller With A Rather Long Name",
            "Re: A subject line that runs well past twenty-five characters",
            "Thanks!",
        ),
        message(
            0,
            17,
            "Greg",
            "Digital Man",
            "Your account",
            "A private word.",
        ),
        // 127 characters and the line end fill one block exactly.
        message(2003, 9, "Greg", "Somebody", "Blocks", &"x".repeat(127)),
        message(2003, 10, "All", "Somebody", "Empty", ""),
    ];
    messages[1].reference = 4242;
    messages[1].when = "1999-01-02 03:04".into();
    messages[2].private = true;
    (bbs, conferences, messages)
}

fn field(text: &str, len: usize) -> Vec<u8> {
    let mut f = encode(text);
    f.resize(len, b' ');
    f
}

/// `MESSAGES.DAT` for `messages`, and the `HEADERS.DAT` that goes with it
/// (empty unless asked for).
pub fn messages_dat(messages: &[Message], extras: Extras) -> (Vec<u8>, String) {
    let mut out = field("Produced by a test mail door", BLOCK);
    let mut headers = String::new();
    for (i, m) in messages.iter().enumerate() {
        let utf8 = extras == Extras::HeadersDat
            && format!("{}{}{}{}", m.to, m.from, m.subject, m.body)
                .chars()
                .any(|c| c != '\n' && (cp437::from_char(c).is_none() || c == 'π'));
        let mut body = Vec::new();
        if extras == Extras::Kludges {
            let mut any = false;
            for (name, value) in [("To", &m.to), ("From", &m.from), ("Subject", &m.subject)] {
                if value.chars().count() > 25 {
                    body.extend(encode(&format!("{name}: {value}")));
                    body.push(NEWLINE);
                    any = true;
                }
            }
            if any {
                body.push(NEWLINE);
            }
        }
        if utf8 {
            body.extend(m.body.as_bytes());
            body.push(b'\n');
        } else if !m.body.is_empty() {
            for line in m.body.split('\n') {
                body.extend(encode(line));
                body.push(NEWLINE);
            }
        }
        body.resize(body.len().div_ceil(BLOCK) * BLOCK, b' ');
        if extras == Extras::HeadersDat {
            let digits: String = m.when.chars().filter(char::is_ascii_digit).collect();
            headers.push_str(&format!(
                "[{:x}]\r\nUtf8: {utf8}\r\nMessage-ID: <{i}.test@example.invalid>\r\n\
                 WhenWritten:  {digits}00-0800  41e0\r\nSender: {}\r\nSubject: {}\r\nTo: {}\r\n\
                 Conference: {}\r\n\r\n",
                out.len(),
                m.from,
                m.subject,
                m.to,
                m.conference
            ));
        }
        // "2026-12-25 18:30" as "12-25-2618:30".
        let w = &m.when;
        let date = format!("{}-{}-{}{}", &w[5..7], &w[8..10], &w[2..4], &w[11..16]);
        out.push(if m.private { b'*' } else { b' ' });
        out.extend(field(&m.number.to_string(), 7));
        out.extend(field(&date, 13));
        out.extend(field(&m.to, 25));
        out.extend(field(&m.from, 25));
        out.extend(field(&m.subject, 25));
        out.extend(field("", 12));
        out.extend(field(
            &(if m.reference == 0 {
                String::new()
            } else {
                m.reference.to_string()
            }),
            8,
        ));
        out.extend(field(&(1 + body.len() / BLOCK).to_string(), 6));
        out.push(225);
        out.extend((m.conference as u16).to_le_bytes());
        out.extend((i as u16 + 1).to_le_bytes());
        out.push(b' ');
        out.extend(body);
    }
    (out, headers)
}

/// `CONTROL.DAT` for a board and its conferences.
pub fn control_dat(bbs: &Bbs, conferences: &[Conference]) -> Vec<u8> {
    let serial = if bbs.id.is_empty() {
        "0".to_string()
    } else {
        format!("0,{}", bbs.id)
    };
    let mut lines: Vec<String> = [&bbs.name, &bbs.city, &bbs.phone, &bbs.sysop, &serial]
        .into_iter()
        .cloned()
        .collect();
    lines.extend([bbs.date.clone(), bbs.user.clone(), String::new()]);
    lines.extend(["0".to_string(), "0".to_string()]);
    lines.push(conferences.len().saturating_sub(1).to_string());
    for c in conferences {
        lines.extend([c.number.to_string(), c.name.clone()]);
    }
    lines.extend(["HELLO", "NEWS", "GOODBYE", ""].map(String::from));
    let lines: Vec<Vec<u8>> = lines.iter().map(|l| encode(l)).collect();
    lines.join(&b"\r\n"[..])
}

/// A packet around a ready `MESSAGES.DAT`.
pub fn pack(
    bbs: &Bbs,
    conferences: &[Conference],
    messages_dat: &[u8],
    headers_dat: Option<&str>,
) -> Vec<u8> {
    let control = control_dat(bbs, conferences);
    let mut members: Vec<(&str, &[u8])> = vec![
        ("CONTROL.DAT", &control),
        ("MESSAGES.DAT", messages_dat),
        ("DOOR.ID", b"DOOR = Test\r\nVERSION = 1\r\n"),
        ("HELLO", b"\x1b[1;36mWelcome to the board\x1b[0m\r\n"),
        ("BLT-1.1", b"Bulletin one\r\n"),
        ("001.NDX", b"\0\0\0\0\0"),
    ];
    if let Some(h) = headers_dat {
        members.push(("HEADERS.DAT", h.as_bytes()));
    }
    zip::write(&members, WHEN)
}

/// A whole packet.
pub fn qwk(bbs: &Bbs, conferences: &[Conference], messages: &[Message], extras: Extras) -> Vec<u8> {
    let (dat, headers) = messages_dat(messages, extras);
    pack(
        bbs,
        conferences,
        &dat,
        (extras == Extras::HeadersDat).then_some(headers.as_str()),
    )
}
