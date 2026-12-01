//! Where ZMODEM downloads go, and spotting a BBS starting a ZMODEM
//! transfer in the terminal stream.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use nightcarrier_transfer::zmodem::{ZRINIT_SIGNATURE, ZRQINIT_SIGNATURE};

/// The desktop's Downloads folder: on Linux `$XDG_DOWNLOAD_DIR`, then
/// `user-dirs.dirs`, then `~/Downloads`, then home; on Windows the
/// profile's `Downloads`, then the profile.
pub fn default_dir() -> PathBuf {
    let home = nightcarrier_core::paths::home().unwrap_or_else(|| PathBuf::from("."));
    if cfg!(windows) {
        let d = home.join("Downloads");
        return if d.is_dir() { d } else { home };
    }
    if let Some(d) = std::env::var_os("XDG_DOWNLOAD_DIR") {
        return PathBuf::from(d);
    }
    let config =
        std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    if let Ok(text) = std::fs::read_to_string(config.join("user-dirs.dirs"))
        && let Some(d) = user_dirs_download(&text, &home)
    {
        return d;
    }
    let d = home.join("Downloads");
    if d.is_dir() { d } else { home }
}

/// `XDG_DOWNLOAD_DIR="$HOME/Downloads"` from a `user-dirs.dirs` file.
fn user_dirs_download(text: &str, home: &Path) -> Option<PathBuf> {
    let line = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?;
    let value = line.trim().trim_matches('"');
    Some(match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    })
}

/// A file name for a Multi-Punter download: its PETSCII name in ASCII
/// (unshifted letters lower case, as the C64 shows them in its lower/upper
/// case set), made safe, with `.prg`, `.seq` or `.usr` for its type.
pub fn petscii_file_name(name: &[u8], kind: u8) -> String {
    let ascii: String = name
        .iter()
        .map(|&b| match b {
            b'A'..=b'Z' => (b + 32) as char,
            0xC1..=0xDA => (b - 0x80) as char,
            0x20..=0x40 | 0x5B..=0x5F => b as char,
            _ => '_',
        })
        .collect();
    let ext = match kind {
        b'S' => "seq",
        b'U' => "usr",
        _ => "prg",
    };
    let stem = nightcarrier_transfer::zmodem::safe_name(ascii.trim());
    if stem.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
        stem
    } else {
        format!("{stem}.{ext}")
    }
}

/// The name and type letter a file is sent with by Multi-Punter: its name
/// in capitals (unshifted PETSCII), without a `.prg` / `.seq` / `.usr`
/// extension, which sets the type (PRG otherwise), cut to 16 characters.
pub fn punter_name(path: &Path) -> (Vec<u8>, u8) {
    let file = path
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let lower = file.to_ascii_lowercase();
    let (stem, kind) = match lower.rsplit_once('.') {
        Some((_, "seq")) => (&file[..file.len() - 4], b'S'),
        Some((_, "usr")) => (&file[..file.len() - 4], b'U'),
        Some((_, "prg")) => (&file[..file.len() - 4], b'P'),
        _ => (file.as_str(), b'P'),
    };
    let mut name: Vec<u8> = stem
        .chars()
        .filter_map(|c| match c {
            'a'..='z' => Some(c.to_ascii_uppercase() as u8),
            ',' | ':' | '*' | '?' | '=' | '"' => None,
            ' '..='~' => Some(c as u8),
            _ => None,
        })
        .take(nightcarrier_transfer::multi::MAX_NAME)
        .collect();
    if name.is_empty() {
        name = b"FILE".to_vec();
    }
    (name, kind)
}

/// Save `data` as `name` in `dir` without overwriting anything: an
/// existing name becomes `name (1).ext`, `name (2).ext`, …
/// `name` must already be a bare file name.
pub fn save_unique(dir: &Path, name: &str, data: &[u8]) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 0..10_000 {
        let candidate = if n == 0 {
            name.to_string()
        } else {
            format!("{stem} ({n}){ext}")
        };
        let path = dir.join(candidate);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(data)?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("too many files with that name"))
}

/// What the BBS just started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Autostart {
    /// It's sending (ZRQINIT): start a ZMODEM receive.
    Download,
    /// It's waiting for a file (ZRINIT): offer a ZMODEM upload.
    Upload,
}

/// Watches terminal data for the start of a ZMODEM transfer, even when
/// the header is split across reads.
#[derive(Debug, Default)]
pub struct Detector {
    tail: Vec<u8>,
}

impl Detector {
    /// Look at the next chunk. On a match, returns what started and where
    /// in `bytes` its header begins (0 if it began in an earlier chunk).
    pub fn scan(&mut self, bytes: &[u8]) -> Option<(Autostart, usize)> {
        let keep = ZRQINIT_SIGNATURE.len() - 1;
        let mut joined = std::mem::take(&mut self.tail);
        let carried = joined.len();
        joined.extend_from_slice(bytes);
        let found = joined
            .windows(ZRQINIT_SIGNATURE.len())
            .position(|w| w == ZRQINIT_SIGNATURE || w == ZRINIT_SIGNATURE)
            .map(|i| {
                let what = if joined[i..].starts_with(ZRQINIT_SIGNATURE) {
                    Autostart::Download
                } else {
                    Autostart::Upload
                };
                (what, i.saturating_sub(carried))
            });
        if found.is_none() {
            let from = joined.len().saturating_sub(keep);
            self.tail = joined[from..].to_vec();
        }
        found
    }

    pub fn reset(&mut self) {
        self.tail.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_punter_names() {
        assert_eq!(petscii_file_name(b"GAME", b'P'), "game.prg");
        assert_eq!(petscii_file_name(b"\xC1NSI ART", b'S'), "Ansi art.seq");
        assert_eq!(petscii_file_name(b"../PASSWD", b'U'), "passwd.usr");
        assert_eq!(petscii_file_name(b"DEMO.PRG", b'P'), "demo.prg");
        assert_eq!(
            punter_name(Path::new("/x/Game.prg")),
            (b"GAME".to_vec(), b'P')
        );
        assert_eq!(
            punter_name(Path::new("notes.SEQ")),
            (b"NOTES".to_vec(), b'S')
        );
        assert_eq!(
            punter_name(Path::new("a very long file name.txt")),
            (b"A VERY LONG FILE".to_vec(), b'P')
        );
        assert_eq!(punter_name(Path::new("é,*.usr")), (b"FILE".to_vec(), b'U'));
    }

    #[test]
    #[cfg(unix)]
    fn reads_user_dirs() {
        let home = Path::new("/home/u");
        let text =
            "# comment\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/Down loads\"\n";
        assert_eq!(
            user_dirs_download(text, home),
            Some(PathBuf::from("/home/u/Down loads"))
        );
        assert_eq!(
            user_dirs_download("XDG_DOWNLOAD_DIR=\"/data/dl\"", home),
            Some(PathBuf::from("/data/dl"))
        );
        assert_eq!(user_dirs_download("", home), None);
    }

    #[test]
    fn never_overwrites() {
        let dir = std::env::temp_dir().join(format!("nc-dl-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = save_unique(&dir, "GAME.ZIP", b"1").unwrap();
        let b = save_unique(&dir, "GAME.ZIP", b"2").unwrap();
        let c = save_unique(&dir, "README", b"3").unwrap();
        let d = save_unique(&dir, "README", b"4").unwrap();
        assert_eq!(a.file_name().unwrap(), "GAME.ZIP");
        assert_eq!(b.file_name().unwrap(), "GAME (1).ZIP");
        assert_eq!(d.file_name().unwrap(), "README (1)");
        assert_eq!(std::fs::read(&a).unwrap(), b"1");
        assert_eq!(std::fs::read(&c).unwrap(), b"3");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn detects_split_headers() {
        let mut d = Detector::default();
        assert_eq!(
            d.scan(b"Ready to send...\r\nrz\r**\x18B0000"),
            Some((Autostart::Download, 21))
        );
        let mut d = Detector::default();
        assert_eq!(d.scan(b"hello **\x18"), None);
        assert_eq!(d.scan(b"B00000000"), Some((Autostart::Download, 0)));
        let mut d = Detector::default();
        assert_eq!(
            d.scan(b"**\x18B0100000023be50\r\n"),
            Some((Autostart::Upload, 0))
        );
        assert_eq!(Detector::default().scan(b"** not zmodem **"), None);
    }
}
