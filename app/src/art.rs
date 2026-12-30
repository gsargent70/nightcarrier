//! Opening BBS art files (EDIT-11): the machine follows the extension,
//! and ANSI art's SAUCE record (title, author, group, date, width, iCE
//! colours) is read and kept off the screen.
//!
//! SAUCE: a 128-byte record at the end of the file starting `SAUCE00`,
//! optionally preceded by a `COMNT` block of 64-byte comment lines, and by
//! an end-of-file mark (`$1A`) that ends the art itself.

use std::path::Path;

/// What a SAUCE record says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sauce {
    pub title: String,
    pub author: String,
    pub group: String,
    /// `CCYYMMDD`, as written.
    pub date: String,
    /// Columns, for character art that says.
    pub width: Option<u16>,
    /// Blink means bright backgrounds (iCE colours).
    pub ice: bool,
    pub comments: Vec<String>,
}

impl Sauce {
    /// "Title by Author (Group, 1996-04-01)", leaving out what's blank.
    pub fn summary(&self) -> String {
        let mut s = if self.title.is_empty() {
            "Untitled".to_string()
        } else {
            self.title.clone()
        };
        if !self.author.is_empty() {
            s.push_str(&format!(" by {}", self.author));
        }
        let date = self.date_text();
        let extra: Vec<&str> = [self.group.as_str(), date.as_str()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect();
        if !extra.is_empty() {
            s.push_str(&format!(" ({})", extra.join(", ")));
        }
        s
    }

    /// `1996-04-01`, or the date as written if it isn't 8 digits.
    pub fn date_text(&self) -> String {
        let d = &self.date;
        if d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) {
            format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])
        } else {
            d.clone()
        }
    }
}

/// CP437 text from a SAUCE field, trimmed.
fn field(bytes: &[u8]) -> String {
    let table = &nightcarrier_ansi::cp437::TABLE;
    let s: String = bytes
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| table[usize::from(b)])
        .collect();
    s.trim().to_string()
}

/// The art without its SAUCE record, and the record if there is one.
pub fn split_sauce(data: &[u8]) -> (&[u8], Option<Sauce>) {
    let Some(start) = data.len().checked_sub(128) else {
        return (data, None);
    };
    let rec = &data[start..];
    if !rec.starts_with(b"SAUCE00") {
        return (data, None);
    }
    let le16 = |at: usize| u16::from_le_bytes([rec[at], rec[at + 1]]);
    let data_type = rec[94];
    let comment_lines = usize::from(rec[104]);
    let flags = rec[105];
    // Character (1) or binary-text-like (5) art: TInfo1 is the width.
    let width = (matches!(data_type, 1 | 5) && le16(96) > 0).then(|| le16(96));
    let mut end = start;
    let mut comments = Vec::new();
    let block = 5 + 64 * comment_lines;
    if comment_lines > 0
        && let Some(c) = start.checked_sub(block)
        && data[c..].starts_with(b"COMNT")
    {
        comments = data[c + 5..start]
            .chunks(64)
            .map(field)
            .filter(|l| !l.is_empty())
            .collect();
        end = c;
    }
    // The art ends at the EOF mark before the record.
    if end > 0 && data[end - 1] == 0x1A {
        end -= 1;
    }
    let sauce = Sauce {
        title: field(&rec[7..42]),
        author: field(&rec[42..62]),
        group: field(&rec[62..82]),
        date: field(&rec[82..90]),
        width,
        ice: data_type == 1 && flags & 1 != 0,
        comments,
    };
    (&data[..end], Some(sauce))
}

/// The machine a file's extension says, if any.
pub fn machine_for(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    Some(match ext.as_str() {
        "seq" | "pet" | "petscii" => "c64",
        "ans" | "asc" | "ice" | "diz" | "nfo" | "pcb" => "ansi",
        "vdt" | "vtx" | "tt" => "viewdata",
        "ata" | "atascii" => "atari",
        _ => return None,
    })
}

/// The machine for a file with these contents: its extension's, except
/// that Viewdata and Minitel pages share theirs.
pub fn machine_for_file(path: &Path, data: &[u8]) -> Option<&'static str> {
    match machine_for(path) {
        Some("viewdata") if nightcarrier_minitel::looks_like(data) => Some("minitel"),
        m => m,
    }
}

/// Extensions the open dialog offers.
pub const EXTENSIONS: &[&str] = &[
    "seq", "pet", "petscii", "ans", "asc", "ice", "diz", "nfo", "vdt", "vtx", "tt", "ata",
    "atascii",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn record(title: &str, data_type: u8, width: u16, flags: u8, comments: u8) -> Vec<u8> {
        let mut r = vec![b' '; 128];
        r[..7].copy_from_slice(b"SAUCE00");
        r[7..7 + title.len()].copy_from_slice(title.as_bytes());
        r[42..46].copy_from_slice(b"Zeus");
        r[62..66].copy_from_slice(b"ACiD");
        r[82..90].copy_from_slice(b"19960401");
        r[94] = data_type;
        r[95] = 1;
        r[96..98].copy_from_slice(&width.to_le_bytes());
        r[104] = comments;
        r[105] = flags;
        r
    }

    #[test]
    fn reads_sauce_and_trims_the_art() {
        let mut file = b"\x1b[0mart".to_vec();
        file.push(0x1A);
        file.extend(record("Sunset", 1, 80, 1, 0));
        let (art, sauce) = split_sauce(&file);
        assert_eq!(art, b"\x1b[0mart");
        let s = sauce.unwrap();
        assert_eq!(
            (s.title.as_str(), s.width, s.ice),
            ("Sunset", Some(80), true)
        );
        assert_eq!(s.summary(), "Sunset by Zeus (ACiD, 1996-04-01)");
    }

    #[test]
    fn comments_are_read() {
        let mut file = b"x\x1aCOMNT".to_vec();
        let mut line = b"Greets to everyone".to_vec();
        line.resize(64, b' ');
        file.extend(line);
        file.extend(record("", 1, 160, 0, 1));
        let (art, sauce) = split_sauce(&file);
        assert_eq!(art, b"x");
        let s = sauce.unwrap();
        assert_eq!(s.comments, ["Greets to everyone"]);
        assert_eq!((s.width, s.ice), (Some(160), false));
        assert!(s.summary().starts_with("Untitled by Zeus"));
    }

    #[test]
    fn files_without_sauce_are_left_alone() {
        assert_eq!(split_sauce(b"plain"), (&b"plain"[..], None));
        let long = vec![b'a'; 300];
        assert_eq!(split_sauce(&long).0.len(), 300);
    }

    #[test]
    fn machines_by_extension() {
        assert_eq!(machine_for(Path::new("a/B.SEQ")), Some("c64"));
        assert_eq!(machine_for(Path::new("logo.ans")), Some("ansi"));
        assert_eq!(machine_for(Path::new("page.vdt")), Some("viewdata"));
        assert_eq!(machine_for(Path::new("notes.txt")), None);
        // `.vdt` is Viewdata's or the Minitel's; the bytes tell.
        let vdt = Path::new("page.vdt");
        assert_eq!(machine_for_file(vdt, b"\x0c\x1bAPAGE"), Some("viewdata"));
        assert_eq!(machine_for_file(vdt, b"\x0c\x1fBCPAGE"), Some("minitel"));
        assert_eq!(machine_for_file(Path::new("a.seq"), b"\x1fBC"), Some("c64"));
        assert_eq!(machine_for(Path::new("noext")), None);
    }
}
