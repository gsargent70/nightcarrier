//! The command line (SET-20): `--version` and `--help`, answered without
//! opening a window, and the one board or file to open.

use std::ffi::OsString;
use std::path::PathBuf;

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// Start, opening this board or file if one was given.
    Start(Option<PathBuf>),
    /// Print this and end.
    Print(String),
    /// Say what's wrong and end with exit code 2.
    Refuse(String),
}

pub const HELP: &str = "\
NightCarrier: a terminal for retro-computer bulletin boards.

Usage: nightcarrier [BOARD | FILE]

  BOARD    call a board straight away, with its address-book settings if
           it has an entry:
             host:port
             ssh://user@host:port
             telnets://host:port     (Telnet over TLS)
             ws://host:port/  wss://host:port/
  FILE     show an art file (.ans, .seq, .vdt, .ata and their kin) or
           replay a saved session; a .qwk mail packet opens in Offline
           Mail

Options:
  -h, --help       show this help
  -V, --version    show the version
  --               what follows is a board or a file, even if it starts
                   with a dash

Manual: https://github.com/gsargent70/nightcarrier/blob/main/docs/manual.md";

/// Read the arguments after the program's name.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Action {
    let mut open = None;
    let mut options = true;
    for arg in args {
        let text = arg.to_string_lossy();
        if options && text.starts_with('-') && text.len() > 1 {
            match &*text {
                "-h" | "--help" => return Action::Print(HELP.into()),
                "-V" | "--version" => {
                    return Action::Print(format!("NightCarrier {}", env!("CARGO_PKG_VERSION")));
                }
                "--" => options = false,
                // Older versions of macOS add this to a program opened
                // from the Finder.
                t if t.starts_with("-psn_") => {}
                t => {
                    return Action::Refuse(format!(
                        "nightcarrier: unknown option '{t}'\nTry 'nightcarrier --help'."
                    ));
                }
            }
        } else if open.is_none() {
            open = Some(PathBuf::from(arg));
        } else {
            return Action::Refuse(format!(
                "nightcarrier: only one board or file at a time ('{text}' is the second)\n\
                 Try 'nightcarrier --help'."
            ));
        }
    }
    Action::Start(open)
}

/// Print `text` and give the exit code. A closed pipe (`| head`) isn't a
/// failure. A release build on Windows has no console to print to, so
/// there the text is shown in a message box too.
pub fn say(text: &str, refused: bool) -> i32 {
    use std::io::Write;
    if refused {
        let _ = writeln!(std::io::stderr(), "{text}");
    } else {
        let _ = writeln!(std::io::stdout(), "{text}");
    }
    #[cfg(all(windows, not(debug_assertions)))]
    rfd::MessageDialog::new()
        .set_title("NightCarrier")
        .set_description(text)
        .show();
    if refused { 2 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Action {
        parse(args.iter().map(OsString::from))
    }

    fn start(s: &str) -> Action {
        Action::Start(Some(PathBuf::from(s)))
    }

    #[test]
    fn boards_and_files_open() {
        assert_eq!(p(&[]), Action::Start(None));
        for one in [
            "bbs.example:6400",
            "ssh://me@bbs.example:22",
            "telnets://bbs.example",
            "/home/me/art file.ans",
            // A lone dash and an empty name are names like any other.
            "-",
            "",
        ] {
            assert_eq!(p(&[one]), start(one), "{one}");
        }
        assert_eq!(p(&["-psn_0_12345"]), Action::Start(None));
    }

    #[test]
    fn version_and_help_print() {
        let version = Action::Print(format!("NightCarrier {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(p(&["--version"]), version);
        assert_eq!(p(&["-V"]), version);
        // After a board too: nothing is called.
        assert_eq!(p(&["bbs.example:23", "--version"]), version);
        for h in ["-h", "--help"] {
            let Action::Print(text) = p(&[h]) else {
                panic!("{h} prints")
            };
            assert!(text.contains("ssh://") && text.contains("--version"));
            assert!(text.lines().all(|l| l.len() <= 80), "fits 80 columns");
        }
    }

    #[test]
    fn mistakes_are_refused_by_name() {
        let Action::Refuse(why) = p(&["--verison"]) else {
            panic!("refused")
        };
        assert!(why.contains("'--verison'"), "{why}");
        let Action::Refuse(why) = p(&["a.ans", "b.ans"]) else {
            panic!("refused")
        };
        assert!(why.contains("'b.ans'"), "{why}");
    }

    #[test]
    fn a_double_dash_ends_the_options() {
        assert_eq!(p(&["--", "--version"]), start("--version"));
        assert_eq!(p(&["--", "-odd name.seq"]), start("-odd name.seq"));
        assert_eq!(p(&["--"]), Action::Start(None));
    }
}
