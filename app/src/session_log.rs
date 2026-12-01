//! Session logs (EDIT-08): every byte a board sends to the screen, saved
//! to a file named after the board and the time, so the session can be
//! replayed later (Buffer → Load…, then Replay).

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct SessionLog {
    file: File,
    path: PathBuf,
    bytes: u64,
}

/// `Board_Name_2026-11-30_140105.seq`: the board's name made safe for a
/// file name, the UTC time and the machine's file extension.
pub fn file_name(board: &str, ext: &str, unix_secs: u64) -> String {
    let stem: String = board
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim_matches('_');
    let stem = if stem.is_empty() { "session" } else { stem };
    format!("{stem}_{}.{ext}", nightcarrier_book::file_time(unix_secs))
}

impl SessionLog {
    /// Start a new log in `dir`, never overwriting an existing file.
    pub fn start(dir: &Path, board: &str, ext: &str, unix_secs: u64) -> io::Result<SessionLog> {
        std::fs::create_dir_all(dir)?;
        let name = file_name(board, ext, unix_secs);
        let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
        for n in 1.. {
            let path = if n == 1 {
                dir.join(&name)
            } else {
                dir.join(format!("{stem}-{n}.{ext}"))
            };
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    return Ok(SessionLog {
                        file,
                        path,
                        bytes: 0,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 1000 => continue,
                Err(e) => return Err(e),
            }
        }
        unreachable!("the loop returns")
    }

    pub fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.file.write_all(data)?;
        self.bytes += data.len() as u64;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            file_name("Boar's Head Tavern", "seq", 1_764_460_800),
            "Boar_s_Head_Tavern_2025-11-30_000000.seq"
        );
        assert_eq!(file_name("../", "ans", 0), "session_1970-01-01_000000.ans");
    }

    #[test]
    fn writes_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("nc-log-test-{}", std::process::id()));
        let mut a = SessionLog::start(&dir, "B", "seq", 0).unwrap();
        a.write(b"hello").unwrap();
        let mut b = SessionLog::start(&dir, "B", "seq", 0).unwrap();
        b.write(b"x").unwrap();
        assert_ne!(a.path(), b.path());
        assert!(b.path().ends_with("B_1970-01-01_000000-2.seq"));
        assert_eq!(std::fs::read(a.path()).unwrap(), b"hello");
        assert_eq!(a.bytes(), 5);
        std::fs::remove_dir_all(dir).ok();
    }
}
