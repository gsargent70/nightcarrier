//! NightCarrier's own address-book file (`.ncbook`, BOOK-10 / BOOK-11):
//! any number of entries, for any machine, in one JSON file.
//!
//! ```json
//! {
//!   "nightcarrierAddressBook": 1,
//!   "entries": [ { "name": "…", "address": "…", "port": 23, … } ]
//! }
//! ```
//!
//! Each entry has the same fields as a `.ccgbbs` file, so screenshots,
//! colours, machine, protocol and character set all travel with it.
//! `.ccgbbs` stays the format for exchanging one C64 entry with other C64
//! terminal programs.

use serde::{Deserialize, Serialize};

use crate::{Entry, board_key};

/// The file extension, without the dot.
pub const EXTENSION: &str = "ncbook";

/// The newest file version this build writes and reads.
pub const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookFile {
    nightcarrier_address_book: u32,
    entries: Vec<Entry>,
}

/// `entries` as an `.ncbook` file.
pub fn to_ncbook(entries: &[Entry]) -> String {
    let file = BookFile {
        nightcarrier_address_book: VERSION,
        entries: entries.to_vec(),
    };
    let mut text = serde_json::to_string_pretty(&file).expect("book serialises");
    text.push('\n');
    text
}

/// The entries in an `.ncbook` file or a single `.ccgbbs` entry. The
/// error is a user-facing message.
pub fn read_entries(text: &str) -> Result<Vec<Entry>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("not a JSON file ({e})"))?;
    match value.get("nightcarrierAddressBook") {
        Some(version) => {
            let version = version.as_u64().unwrap_or(0);
            if version > u64::from(VERSION) {
                return Err(format!(
                    "made by a newer NightCarrier (file version {version}); \
                     update NightCarrier to read it"
                ));
            }
            let file: BookFile = serde_json::from_value(value)
                .map_err(|e| format!("not a valid address-book file ({e})"))?;
            Ok(file.entries)
        }
        None => serde_json::from_value::<Entry>(value)
            .map(|e| vec![e])
            .map_err(|e| format!("not an address-book file or .ccgbbs entry ({e})")),
    }
}

/// What adding entries to the address book did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// Entries added, at the end of the book.
    pub added: usize,
    /// Entries left out because a board with the same address and port was
    /// already in the book (or earlier in the same file).
    pub duplicates: usize,
    /// Entries left out because they can't be connected to (no name or
    /// address, port 0).
    pub invalid: usize,
}

impl Added {
    /// A status-bar summary, e.g. "Added 12 boards (3 already in the
    /// address book)".
    pub fn describe(&self) -> String {
        let boards = |n: usize| format!("{n} board{}", if n == 1 { "" } else { "s" });
        let mut skipped = Vec::new();
        if self.duplicates > 0 {
            skipped.push(format!("{} already in the address book", self.duplicates));
        }
        if self.invalid > 0 {
            skipped.push(format!("{} incomplete", self.invalid));
        }
        let head = match self.added {
            0 => "No boards added".to_string(),
            n => format!("Added {}", boards(n)),
        };
        if skipped.is_empty() {
            head
        } else {
            format!("{head} ({})", skipped.join(", "))
        }
    }
}

/// Append `entries` to `book`, leaving out boards (same address and port)
/// it already has and entries that couldn't connect.
pub fn add_entries(book: &mut Vec<Entry>, entries: Vec<Entry>) -> Added {
    let mut have: std::collections::HashSet<String> =
        book.iter().map(|e| board_key(&e.address, e.port)).collect();
    let mut result = Added::default();
    for mut entry in entries {
        if entry.validate().is_err() {
            result.invalid += 1;
        } else if !have.insert(board_key(&entry.address, entry.port)) {
            result.duplicates += 1;
        } else {
            entry.address = entry.address.trim().to_string();
            book.push(entry);
            result.added += 1;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(name: &str, address: &str, port: u16, machine: &str) -> Entry {
        let mut e = Entry::new(name, address, port);
        e.machine = machine.into();
        e
    }

    #[test]
    fn round_trip_keeps_every_field() {
        let mut a = board("Apple", "apple.example.org", 6502, "apple2-80");
        a.set_screenshot(&[0xC1, 0x0D, 0x0F]);
        a.foreground = 3;
        a.columns = 80;
        a.ssh = true;
        a.ssh_user = "guest".into();
        let mut b = board("Amiga", "amiga.example.org", 23, "amiga");
        b.telnet = true;
        b.charset = "pc".into();
        let c = board("C64", "c64.example.org", 64128, "c64");
        let text = to_ncbook(&[a.clone(), b.clone(), c.clone()]);
        assert!(text.starts_with("{\n  \"nightcarrierAddressBook\": 1,"));
        assert_eq!(read_entries(&text).unwrap(), [a, b, c]);
    }

    #[test]
    fn reads_a_single_ccgbbs_entry() {
        let e = board("Board", "bbs.example.org", 6400, "c64");
        assert_eq!(read_entries(&e.to_ccgbbs()).unwrap(), [e]);
    }

    #[test]
    fn empty_book_is_fine() {
        assert!(read_entries(&to_ncbook(&[])).unwrap().is_empty());
    }

    #[test]
    fn refuses_other_files() {
        assert!(read_entries("hello").unwrap_err().starts_with("not a JSON"));
        assert!(read_entries("[1, 2]").unwrap_err().contains(".ccgbbs"));
        let newer = r#"{"nightcarrierAddressBook": 2, "entries": []}"#;
        assert!(
            read_entries(newer)
                .unwrap_err()
                .contains("newer NightCarrier")
        );
        let broken = r#"{"nightcarrierAddressBook": 1, "entries": [{"name": 5}]}"#;
        assert!(read_entries(broken).unwrap_err().contains("not a valid"));
    }

    #[test]
    fn adding_skips_duplicates_and_incomplete_entries() {
        let mut book = vec![board("Old", "BBS.example.org", 23, "ansi")];
        let added = add_entries(
            &mut book,
            vec![
                board("Same board", "bbs.example.org ", 23, "c64"),
                board("New", " new.example.org ", 23, "ansi"),
                board("New again", "new.example.org", 23, "ansi"),
                board("Other port", "bbs.example.org", 2323, "ansi"),
                board("", "x.example.org", 23, "ansi"),
                board("No port", "y.example.org", 0, "ansi"),
            ],
        );
        assert_eq!(
            added,
            Added {
                added: 2,
                duplicates: 2,
                invalid: 2
            }
        );
        let names: Vec<_> = book.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Old", "New", "Other port"]);
        assert_eq!(book[1].address, "new.example.org");
        assert_eq!(
            added.describe(),
            "Added 2 boards (2 already in the address book, 2 incomplete)"
        );
    }

    #[test]
    fn descriptions() {
        let one = Added {
            added: 1,
            ..Added::default()
        };
        assert_eq!(one.describe(), "Added 1 board");
        let none = Added {
            duplicates: 1,
            ..Added::default()
        };
        assert_eq!(
            none.describe(),
            "No boards added (1 already in the address book)"
        );
    }
}
