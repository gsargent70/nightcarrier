//! The Telnet BBS Guide's full listing (`full_<Mon>_<YY>.txt` in its
//! monthly zip), read for what `syncterm.lst` leaves out: the software each
//! board runs and its own description. From those, [`machine_for`] guesses
//! the machine (BOOK-16): the December 2026 `syncterm.lst` gives no screen
//! modes at all, so without this every board came in as ANSI.
//!
//! A record looks like this, between lines of dashes:
//!
//! ```text
//!    PARTICLES! BBS
//!    Last Updated: May 2, 2026
//!
//!    Telnet: particlesbbs.dyndns.org:6400
//!       SSH:
//!  Software: Centipede 128 BBS   Total Nodes: 1     Login: New
//!
//! Particles! BBS is a retro-themed BBS ...
//! ```

use crate::board_key;

/// One board from the guide's full listing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuideBoard {
    pub name: String,
    /// `address:port` keys ([`board_key`]) for its Telnet and SSH addresses.
    pub keys: Vec<String>,
    pub software: String,
    pub description: String,
}

impl GuideBoard {
    /// The machine this board is for, if its details say.
    pub fn machine(&self) -> Option<&'static str> {
        machine_for(&self.software, &self.name, &self.description)
    }
}

/// Read the full listing. Records without a name are left out.
pub fn parse_full(text: &str) -> Vec<GuideBoard> {
    let mut boards = Vec::new();
    let mut lines = Vec::new();
    for line in text.lines().chain(std::iter::once("-".repeat(40).as_str())) {
        if line.trim().len() >= 40 && line.trim().chars().all(|c| c == '-') {
            if let Some(b) = record(&lines) {
                boards.push(b);
            }
            lines.clear();
        } else {
            lines.push(line);
        }
    }
    boards
}

fn record(lines: &[&str]) -> Option<GuideBoard> {
    let mut b = GuideBoard::default();
    let mut description = Vec::new();
    let mut in_description = false;
    let mut saw_field = false;
    for line in lines {
        let trimmed = line.trim();
        if in_description {
            description.push(trimmed);
            continue;
        }
        let field = |name: &str| {
            trimmed
                .strip_prefix(name)
                .and_then(|r| r.strip_prefix(':'))
                .map(str::trim)
        };
        if b.name.is_empty() {
            if !trimmed.is_empty() && !trimmed.starts_with('=') {
                b.name = decode(trimmed.trim_start_matches('*').trim());
            }
        } else if let Some(v) = field("Telnet") {
            saw_field = true;
            push_key(&mut b.keys, v, 23);
        } else if let Some(v) = field("SSH") {
            push_key(&mut b.keys, v, 22);
        } else if let Some(v) = field("Software") {
            let v = v.split("Total Nodes:").next().unwrap_or("");
            b.software = decode(v.trim());
            in_description = true;
        }
    }
    // The header and footer have no address lines.
    if b.name.is_empty() || !saw_field {
        return None;
    }
    b.description = decode(
        description
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .as_str(),
    );
    Some(b)
}

/// `host` or `host:port`, as a [`board_key`].
fn push_key(keys: &mut Vec<String>, value: &str, default_port: u16) {
    let value = value.split_whitespace().next().unwrap_or("");
    if value.is_empty() {
        return;
    }
    let (host, port) = match value.rsplit_once(':') {
        Some((h, p)) => match p.parse() {
            Ok(p) => (h, p),
            Err(_) => (value, default_port),
        },
        None => (value, default_port),
    };
    keys.push(board_key(host, port));
}

/// The few HTML entities the guide leaves in its text.
fn decode(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Software written for one machine, by its name in the guide
/// (lowercase).
const SOFTWARE: &[(&str, &str)] = &[
    // Commodore 64 and 128 (a C128 board's 40 columns are the C64's
    // PETSCII; most ask at logon).
    ("image bbs", "c64"),
    ("color 64", "c64"),
    ("c-base", "c64"),
    ("cbase", "c64"),
    ("commodore", "c64"),
    ("centipede bbs", "c64"),
    ("centipede 128 bbs", "c64"),
    ("petscii bbs", "c64"),
    ("supra 128 bbs", "c64"),
    ("ebbs 128", "c64"),
    ("ratsoft", "c64"),
    ("vic-bbs", "vic20"),
    // Atari 8-bit.
    ("atari", "atari"),
    ("forem xe", "atari"),
    ("phorem xe", "atari"),
    ("bbs express pro", "atari"),
    ("bbs express!", "atari"),
    ("fuji amis", "atari"),
    // Atari ST.
    ("bbs express! st", "atarist"),
    ("forem st", "atarist"),
    // Apple II.
    ("gbbs pro", "apple2"),
    ("apple ii", "apple2"),
    ("proline", "apple2"),
    ("warp six", "apple2"),
    ("diversi-dial", "apple2"),
    // Amiga.
    ("amiexpress", "amiga"),
    ("cnet pro", "amiga"),
    ("cnet ds2", "amiga"),
    ("cnet", "amiga"),
    ("nikom", "amiga"),
    ("dlg pro", "amiga"),
    ("dlg professional", "amiga"),
    ("abbs", "amiga"),
    ("excelsior bbs", "amiga"),
    ("amiga cbm", "amiga"),
    ("trapdoor", "amiga"),
];

/// Software that ran on more than one machine (C-Net on the C64 and the
/// Amiga, UltimateBoard on the C64 and the PC): the board's own words decide.
const EITHER: &[&str] = &["c-net", "ultimateboard"];

/// Software that serves ANSI to everyone, whatever else it can send: a
/// board running it that mentions PETSCII still answers an ANSI caller.
const ANSI: &[&str] = &[
    "synchronet",
    "mystic",
    "enigma 1/2",
    "worldgroup",
    "majorbbs",
    "wildcat",
    "wwiv",
    "renegade",
    "twgs",
    "maplebbs",
    "mbse",
    "maximus",
    "elebbs",
    "daydream",
    "remoteaccess",
    "pcboard",
    "telegard",
    "searchlight",
    "iniquity",
    "proboard",
    "virtual advanced",
];

/// Guess the machine from a board's software, name and description.
pub fn machine_for(software: &str, name: &str, description: &str) -> Option<&'static str> {
    let software = software.to_lowercase();
    let parts: Vec<&str> = software
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    // A package written for one machine settles it.
    for part in &parts {
        if let Some((_, m)) = SOFTWARE.iter().find(|(s, _)| s == part) {
            return Some(m);
        }
    }
    let name = name.to_lowercase();
    let description = description.to_lowercase();
    if parts.iter().any(|p| EITHER.contains(p)) {
        return machine_in(&name).or_else(|| {
            let amiga = description.contains("amiga");
            let c64 = [
                "c64",
                "commodore 64",
                "c-64",
                "petscii",
                "c128",
                "commodore 128",
            ]
            .iter()
            .any(|w| description.contains(w));
            match (c64, amiga) {
                (true, false) => Some("c64"),
                (false, true) => Some("amiga"),
                _ => None,
            }
        });
    }
    if parts
        .iter()
        .any(|p| ANSI.iter().any(|a| a.eq_ignore_ascii_case(p)))
    {
        return None;
    }
    // Custom or unknown software: the name, then the character set the
    // description names (a board that names both serves both).
    machine_in(&name).or_else(|| {
        match (
            description.contains("petscii"),
            description.contains("atascii"),
        ) {
            (true, false) => Some("c64"),
            (false, true) => Some("atari"),
            _ => None,
        }
    })
}

/// A machine a board's (lowercase) name says it's for.
fn machine_in(name: &str) -> Option<&'static str> {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |w: &str| words.contains(&w);
    if has("c64") || has("petscii") || has("commodore") {
        Some("c64")
    } else if has("amiga") {
        Some("amiga")
    } else if has("atascii") || (has("atari") && has("8")) {
        Some("atari")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = "              The BBS Corner TELNET BBS GUIDE - December 2026\n\
        ===========================================================================\n\
        This file can be downloaded from our website\n\
        ============================================================================\n\
        --------------------------------------------------------------------------\n\
        \n\
        \x20  PARTICLES! BBS\n\
        \x20  Last Updated: May 2, 2026 \n\
        \n\
        \x20  Telnet: particlesbbs.dyndns.org:6400\n\
        \x20     SSH: \n\
        \x20 Software: Centipede 128 BBS   Total Nodes: 1     Login: New\n\
        \n\
        Particles! BBS is a retro-themed BBS, running on a\n\
        Commodore 128D.\n\
        --------------------------------------------------------------------------\n\
        \n\
        \x20  * WORD BBS\n\
        \x20  Telnet: word.example.org\n\
        \x20     SSH: word.example.org:2222\n\
        \x20 Software: Custom              Total Nodes:       Login: NEW\n\
        \n\
        Best viewed in PETSCII &amp; 40 columns.\n\
        --------------------------------------------------------------------------\n\
        \n\
        \x20  ELEVENSES\n\
        \x20  Telnet: eleven.example.org:23\n\
        \x20 Software: Synchronet          Total Nodes: 4\n\
        ANSI, PETSCII and ATASCII callers welcome.\n\
        --------------------------------------------------------------------------\n\
        \n\
        \x20  THANK YOU FOR READING\n";

    #[test]
    fn reads_records() {
        let boards = parse_full(FULL);
        let names: Vec<_> = boards.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["PARTICLES! BBS", "WORD BBS", "ELEVENSES"]);
        let p = &boards[0];
        assert_eq!(p.keys, ["particlesbbs.dyndns.org:6400"]);
        assert_eq!(p.software, "Centipede 128 BBS");
        assert_eq!(
            p.description,
            "Particles! BBS is a retro-themed BBS, running on a Commodore 128D."
        );
        assert_eq!(p.machine(), Some("c64"));
        let w = &boards[1];
        assert_eq!(w.keys, ["word.example.org:23", "word.example.org:2222"]);
        assert_eq!(w.description, "Best viewed in PETSCII & 40 columns.");
        assert_eq!(w.machine(), Some("c64"), "custom software, PETSCII");
        assert_eq!(boards[2].machine(), None, "Synchronet serves ANSI too");
    }

    #[test]
    fn machines() {
        let m = |s, n, d| machine_for(s, n, d);
        assert_eq!(m("Image BBS", "X", ""), Some("c64"));
        assert_eq!(m("BBS Express! ST", "X", ""), Some("atarist"));
        assert_eq!(m("BBS Express!", "X", ""), Some("atari"));
        assert_eq!(m("GBBS Pro", "X", ""), Some("apple2"));
        assert_eq!(m("VIC-BBS", "X", ""), Some("vic20"));
        assert_eq!(m("C-Net, Trapdoor", "X", ""), Some("amiga"));
        assert_eq!(m("Atari, Custom", "X", "ATASCII"), Some("atari"));
        // C-Net and UltimateBoard: the board's own words.
        assert_eq!(
            m("C-Net", "The Golden Temple (Amiga C-Net BBS)", ""),
            Some("amiga")
        );
        assert_eq!(
            m("UltimateBoard", "Golden Temple (C64 Ultimate Board)", ""),
            Some("c64")
        );
        assert_eq!(m("C-Net", "Retrolair", "an Amiga 4000"), Some("amiga"));
        assert_eq!(m("C-Net", "X", "a C64 with a CMD HD"), Some("c64"));
        assert_eq!(m("C-Net", "X", "Commodore 64 and Amiga files"), None);
        // ANSI software never goes by the description.
        assert_eq!(m("Synchronet", "Commodore Archive", "PETSCII"), None);
        assert_eq!(m("Mystic", "X", "PETSCII only"), None);
        // Custom: the name, then the character set.
        assert_eq!(m("Custom", "HLS BBS C64", ""), Some("c64"));
        assert_eq!(m("Oasis", "Hawaii BBS Atari 8 bit", ""), Some("atari"));
        assert_eq!(m("Custom", "X", "PETSCII and ATASCII"), None);
        assert_eq!(m("", "X", "ATASCII menus"), Some("atari"));
        assert_eq!(m("Custom", "X", "A fun board"), None);
    }

    #[test]
    fn odd_input_doesnt_panic() {
        assert!(parse_full("").is_empty());
        assert!(parse_full("----------------------------------------\nTelnet:\n").is_empty());
        let b = parse_full("-----------------------------------------\nX\nTelnet: h:notaport\n");
        assert_eq!(b[0].keys, ["h:notaport:23"]);
    }
}
