//! Writing a `.REP` packet: your replies and new messages, in the same
//! 128-byte blocks, for the board to take in.

use crate::text::encode;
use crate::{BLOCK, Message, NEWLINE, Stamp, zip};

/// The most characters of a name or subject a message block holds.
pub const SHORT_FIELD: usize = 25;
/// The longest line of a reply; longer ones are wrapped.
const WIDTH: usize = 79;

/// A message to send.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub conference: u32,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub private: bool,
    /// The number of the message it answers, 0 for a new one.
    pub reference: u32,
}

/// `text` in lines of at most `width` characters, broken at spaces where
/// there are any.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for line in text.split('\n') {
        let mut rest: Vec<char> = line.trim_end().chars().collect();
        while rest.len() > width {
            // The last space that leaves a line of `width` or less.
            let cut = (1..=width).rev().find(|&i| rest[i] == ' ');
            let (head, skip) = match cut {
                Some(i) => (i, i + 1),
                None => (width, width),
            };
            out.push(
                rest[..head]
                    .iter()
                    .collect::<String>()
                    .trim_end()
                    .to_string(),
            );
            rest.drain(..skip);
        }
        out.push(rest.into_iter().collect());
    }
    out
}

/// `message` as the start of a reply to it: who wrote it, then its text
/// with the writer's initials before each line.
pub fn quote(message: &Message) -> String {
    let initials: String = message
        .from
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect();
    let prefix = format!(" {initials}> ");
    let mut lines: Vec<&str> = message.body.split('\n').collect();
    // Without the board's tear line and what follows it.
    if let Some(tear) = lines
        .iter()
        .rposition(|l| *l == "---" || l.starts_with("--- "))
        && lines.len() - tear <= 4
    {
        lines.truncate(tear);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let mut out = format!(" -=> {} wrote to {} <=-\n\n", message.from, message.to);
    for line in wrap(&lines.join("\n"), WIDTH - prefix.chars().count()) {
        out.push_str(format!("{prefix}{line}").trim_end());
        out.push('\n');
    }
    out.push('\n');
    out
}

/// `text` in a field `len` bytes wide: cut to fit, spaces after it.
fn field(text: &str, len: usize) -> Vec<u8> {
    let mut f = encode(text.trim());
    f.resize(len, b' ');
    f
}

/// The `ID.MSG` file of a reply packet: a block naming the board, then
/// each reply. `long_fields` lets a name or subject of more than 25
/// characters go whole, on a line before the text (a board that sends
/// such lines reads them); otherwise it's cut.
pub fn rep_messages(
    id: &str,
    from: &str,
    replies: &[Reply],
    long_fields: bool,
    when: Stamp,
) -> Vec<u8> {
    let mut out = field(id, BLOCK);
    for (i, r) in replies.iter().enumerate() {
        let mut body = Vec::new();
        if long_fields {
            let mut kludge = false;
            for (name, value) in [("To", &r.to), ("Subject", &r.subject)] {
                if value.trim().chars().count() > SHORT_FIELD {
                    body.extend(encode(&format!("{name}: {}", value.trim())));
                    body.push(NEWLINE);
                    kludge = true;
                }
            }
            if kludge {
                body.push(NEWLINE);
            }
        }
        for line in wrap(r.body.trim_end(), WIDTH) {
            body.extend(encode(&line));
            body.push(NEWLINE);
        }
        body.resize(body.len().div_ceil(BLOCK) * BLOCK, b' ');
        let blocks = 1 + body.len() / BLOCK;
        let reference = match r.reference {
            0 => String::new(),
            n => n.to_string(),
        };
        let date = format!(
            "{:02}-{:02}-{:02}{:02}:{:02}",
            when.month,
            when.day,
            when.year % 100,
            when.hour,
            when.minute
        );
        out.push(if r.private { b'*' } else { b' ' });
        out.extend(field(&r.conference.to_string(), 7));
        out.extend(field(&date, 13));
        out.extend(field(&r.to, SHORT_FIELD));
        out.extend(field(from, SHORT_FIELD));
        out.extend(field(&r.subject, SHORT_FIELD));
        out.extend(field("", 12));
        out.extend(field(&reference, 8));
        out.extend(field(&blocks.to_string(), 6));
        out.push(225);
        out.extend((r.conference as u16).to_le_bytes());
        out.extend((i as u16 + 1).to_le_bytes());
        out.push(b' ');
        out.extend(body);
    }
    out
}

/// The reply packet for the board `id`: a ZIP file holding `ID.MSG`, to
/// be saved as `ID.REP`. `from` is your name there.
pub fn rep(
    id: &str,
    from: &str,
    replies: &[Reply],
    long_fields: bool,
    when: Stamp,
) -> Result<Vec<u8>, String> {
    let id = crate::board_id(id).ok_or_else(|| format!("{id:?} isn't a board's QWK id"))?;
    if replies.is_empty() {
        return Err("there are no replies to send".into());
    }
    if replies.len() > usize::from(u16::MAX) {
        return Err("too many replies for one packet".into());
    }
    // The header has seven digits for it.
    if let Some(r) = replies.iter().find(|r| r.conference > 9_999_999) {
        return Err(format!(
            "conference {} has too large a number for a reply packet",
            r.conference
        ));
    }
    let messages = rep_messages(&id, from, replies, long_fields, when);
    Ok(zip::write(&[(&format!("{id}.MSG"), &messages)], when))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEN: Stamp = Stamp {
        year: 2026,
        month: 12,
        day: 26,
        hour: 21,
        minute: 5,
    };

    fn reply() -> Reply {
        Reply {
            conference: 1001,
            to: "Digital Man".into(),
            subject: "Re: Hello".into(),
            body: "Thanks — it works.\n\nSee you.".into(),
            private: true,
            reference: 4242,
        }
    }

    /// Every byte of a reply's block, against the layout in docs/qwk.md.
    #[test]
    fn a_reply_block_is_laid_out_by_the_book() {
        let m = rep_messages("vert", "Greg", &[reply()], false, WHEN);
        assert_eq!(m.len(), 3 * BLOCK);
        assert_eq!(&m[..BLOCK], format!("{:<128}", "vert").as_bytes());
        let h = &m[BLOCK..2 * BLOCK];
        let mut want = Vec::new();
        want.extend_from_slice(b"*1001   12-26-2621:05");
        want.extend_from_slice(
            format!("{:<25}{:<25}{:<25}", "Digital Man", "Greg", "Re: Hello").as_bytes(),
        );
        want.extend_from_slice(format!("{:<12}{:<8}{:<6}", "", "4242", "2").as_bytes());
        want.extend_from_slice(&[225, 0xE9, 0x03, 1, 0, b' ']);
        assert_eq!(h, want.as_slice());
        let body = format!("{:<128}", "Thanks - it works.\u{3c0}\u{3c0}See you.\u{3c0}");
        let body: Vec<u8> = body
            .chars()
            .map(|c| if c == 'π' { NEWLINE } else { c as u8 })
            .collect();
        assert_eq!(&m[2 * BLOCK..], body.as_slice());
    }

    #[test]
    fn long_names_and_subjects_are_cut_or_go_on_their_own_lines() {
        let mut r = reply();
        r.subject = "A subject that is much longer than the block".into();
        r.reference = 0;
        let cut = rep_messages("VERT", "Greg", std::slice::from_ref(&r), false, WHEN);
        assert_eq!(&cut[BLOCK + 71..BLOCK + 96], b"A subject that is much lo");
        assert_eq!(&cut[BLOCK + 108..BLOCK + 116], b"        ");
        assert!(cut[2 * BLOCK..].starts_with(b"Thanks"));
        let whole = rep_messages("VERT", "Greg", &[r], true, WHEN);
        assert_eq!(&whole[BLOCK + 71..BLOCK + 96], b"A subject that is much lo");
        assert!(
            whole[2 * BLOCK..].starts_with(
                b"Subject: A subject that is much longer than the block\xE3\xE3Thanks"
            )
        );
    }

    #[test]
    fn a_body_that_fills_its_blocks_exactly_gets_no_more() {
        let mut r = reply();
        // 127 characters and the line end: one block.
        r.body = ["x".repeat(63), "y".repeat(63)].join("\n");
        let m = rep_messages("VERT", "Greg", &[r], false, WHEN);
        assert_eq!(m.len(), 3 * BLOCK);
        assert_eq!(&m[BLOCK + 116..BLOCK + 122], b"2     ");
        assert_eq!(m[3 * BLOCK - 1], NEWLINE);
    }

    #[test]
    fn long_lines_wrap_at_spaces() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("one  two   three", 8), ["one  two", "  three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\n\nb  ", 4), ["a", "", "b"]);
        assert_eq!(wrap("exactly8 next", 8), ["exactly8", "next"]);
        let long = "word ".repeat(40);
        assert!(wrap(&long, 79).iter().all(|l| l.chars().count() <= 79));
        assert_eq!(wrap(&long, 79).join(" "), long.trim_end());
    }

    #[test]
    fn a_quote_carries_initials_and_drops_the_tear_line() {
        let m = Message {
            from: "Digital Man".into(),
            to: "Greg".into(),
            body: "Hello there.\n\nHow is it going?\n\n---\n * Origin: Vertrauen".into(),
            ..Message::default()
        };
        assert_eq!(
            quote(&m),
            " -=> Digital Man wrote to Greg <=-\n\n DM> Hello there.\n DM>\n DM> How is it going?\n\n"
        );
    }

    #[test]
    fn a_conference_the_header_has_no_room_for_is_refused() {
        let mut far = reply();
        far.conference = 10_000_000;
        let why = rep("VERT", "Greg", &[reply(), far], false, WHEN).unwrap_err();
        assert_eq!(
            why,
            "conference 10000000 has too large a number for a reply packet"
        );
        let mut near = reply();
        near.conference = 9_999_999;
        assert!(rep("VERT", "Greg", &[near], false, WHEN).is_ok());
    }

    #[test]
    fn a_packet_needs_an_id_and_something_to_send() {
        assert!(rep("not an id!", "Greg", &[reply()], false, WHEN).is_err());
        assert!(rep("VERT", "Greg", &[], false, WHEN).is_err());
        let z = rep("vert", "Greg", &[reply()], false, WHEN).unwrap();
        let members = zip::read(&z).unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].name, "VERT.MSG");
        assert_eq!(members[0].data.len(), 3 * BLOCK);
    }
}
