//! Opening a downloaded file in another program (XFER-13): a C64 disk in
//! VICE, an Atari program in atari800. Only ever when the user clicks: a
//! file from a board is never started by itself.

use std::path::{Path, PathBuf};

use nightcarrier_book::Config;

/// Files that open in the same program.
pub struct Group {
    /// Its key in the settings file.
    pub id: &'static str,
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    /// Programs looked for when none is chosen, best first: the command
    /// and what to call it.
    programs: &'static [(&'static str, &'static str)],
}

pub const GROUPS: &[Group] = &[
    Group {
        id: "c64",
        name: "C64 programs and disks",
        extensions: &[
            "prg", "p00", "d64", "d71", "d81", "g64", "x64", "t64", "tap", "crt",
        ],
        programs: &[("x64sc", "VICE"), ("x64", "VICE")],
    },
    Group {
        id: "c64Archives",
        name: "C64 archives",
        extensions: &["arc", "sda", "sfx", "lnx", "lbr", "lha", "lzh", "wr3"],
        programs: &[("sector64-gui", "Sector64")],
    },
    Group {
        id: "atari",
        name: "Atari programs and disks",
        extensions: &["atr", "xex", "xfd", "atx", "cas"],
        programs: &[("atari800", "atari800"), ("altirra", "Altirra")],
    },
];

/// A program to open files with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    pub name: String,
}

#[cfg(test)]
thread_local! {
    /// The folders tests look for programs in, instead of the real ones.
    pub static FOLDERS: std::cell::RefCell<Vec<PathBuf>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// What tests would have started: the program and the file.
    pub static STARTED: std::cell::RefCell<Vec<(PathBuf, PathBuf)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Can this copy start other programs? A Flatpak's sandbox can't.
pub fn available() -> bool {
    std::env::var_os("FLATPAK_ID").is_none()
}

/// The group `file` belongs to, by its extension.
pub fn group_of(file: &Path) -> Option<&'static Group> {
    let ext = file.extension()?.to_str()?.to_ascii_lowercase();
    GROUPS.iter().find(|g| g.extensions.contains(&ext.as_str()))
}

/// The program for a group: the one chosen in Settings, or else one found
/// on this computer.
pub fn program(group: &Group, config: &Config) -> Option<Program> {
    if let Some(path) = config.open_with.get(group.id) {
        return Some(Program {
            name: name_of(path),
            path: path.clone(),
        });
    }
    let folders = folders();
    group.programs.iter().find_map(|(command, name)| {
        let file = format!("{command}{}", std::env::consts::EXE_SUFFIX);
        let path = folders
            .iter()
            .map(|d| d.join(&file))
            .find(|p| p.is_file())?;
        Some(Program {
            path,
            name: name.to_string(),
        })
    })
}

/// What to call a chosen program: its usual name if it's one we know.
fn name_of(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    GROUPS
        .iter()
        .flat_map(|g| g.programs)
        .find(|(command, _)| stem.eq_ignore_ascii_case(command))
        .map_or(stem.to_string(), |(_, name)| name.to_string())
}

fn folders() -> Vec<PathBuf> {
    #[cfg(test)]
    return FOLDERS.with(|f| f.borrow().clone());
    #[cfg(not(test))]
    {
        let mut all: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        // Programs installed for one user; not every desktop has it in PATH.
        if !cfg!(windows)
            && let Some(home) = nightcarrier_core::paths::home()
        {
            all.push(home.join(".local/bin"));
        }
        // A relative one would mean whatever folder this was started in.
        all.retain(|p| p.is_absolute());
        all
    }
}

/// Open `file` in `program`. Returns why not, if it can't. Test-control
/// runs start nothing, so no window reaches the desktop.
pub fn open(program: &Program, file: &Path) -> Result<(), String> {
    // Whole, so a file's name can't be taken for an option.
    let file = std::path::absolute(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if !file.is_file() {
        return Err(format!("{} isn't there any more", file.display()));
    }
    #[cfg(test)]
    STARTED.with(|s| s.borrow_mut().push((program.path.clone(), file)));
    #[cfg(not(test))]
    if std::env::var_os("NIGHTCARRIER_CONTROL").is_none() {
        start(program, &file)?;
    }
    Ok(())
}

#[cfg_attr(test, allow(dead_code))]
fn start(program: &Program, file: &Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    // A Mac application is a folder, which `open` starts.
    let mut command = if cfg!(target_os = "macos") && program.path.is_dir() {
        let mut open = Command::new("open");
        open.arg("-a").arg(&program.path);
        open
    } else {
        Command::new(&program.path)
    };
    let mut child = command
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Couldn't start {}: {e}", program.path.display()))?;
    // Wait for it to end, or it stays in the process list until we do.
    let _ = std::thread::Builder::new()
        .name("open-with".into())
        .spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_by_their_extension() {
        let id = |f: &str| group_of(Path::new(f)).map(|g| g.id);
        assert_eq!(id("/d/GAME.PRG"), Some("c64"));
        assert_eq!(id("/d/game (1).d64"), Some("c64"));
        assert_eq!(id("tool.sda"), Some("c64Archives"));
        assert_eq!(id("STAR.XEX"), Some("atari"));
        for other in ["notes.txt", "README", ".prg", "a.prg.exe", "run.sh", "x."] {
            assert_eq!(id(other), None, "{other}");
        }
        // No extension in two groups.
        let mut all: Vec<_> = GROUPS.iter().flat_map(|g| g.extensions).collect();
        let count = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    #[test]
    fn a_chosen_program_beats_one_that_is_found() {
        let dir = std::env::temp_dir().join(format!("nc-openwith-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        FOLDERS.with(|f| *f.borrow_mut() = vec![dir.join("none"), dir.clone()]);
        let mut config = Config::default();
        assert_eq!(program(&GROUPS[0], &config), None);
        let exe = |n: &str| dir.join(format!("{n}{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(exe("x64"), "").unwrap();
        assert_eq!(program(&GROUPS[0], &config).unwrap().path, exe("x64"));
        std::fs::write(exe("x64sc"), "").unwrap();
        let found = program(&GROUPS[0], &config).unwrap();
        assert_eq!((found.path, found.name.as_str()), (exe("x64sc"), "VICE"));
        for (path, name) in [("/opt/My Emulator", "My Emulator"), ("/opt/x64sc", "VICE")] {
            config.open_with.insert("c64".into(), path.into());
            let chosen = program(&GROUPS[0], &config).unwrap();
            assert_eq!((chosen.path, chosen.name.as_str()), (path.into(), name));
        }
        assert_eq!(program(&GROUPS[2], &config), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The program really starts, with the whole path as its one argument.
    #[test]
    #[cfg(unix)]
    fn the_program_gets_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("nc-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("emulator");
        std::fs::write(
            &path,
            "#!/bin/sh\nprintf '%s|%s' $# \"$1\" >\"$1.tmp\" && mv \"$1.tmp\" \"$1.got\"\n",
        )
        .unwrap();
        let file = dir.join("-my $(game).prg");
        std::fs::write(&file, "").unwrap();
        let program = Program {
            path: path.clone(),
            name: "Emulator".into(),
        };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let why = start(&program, &file).unwrap_err();
        assert!(why.starts_with("Couldn't start "), "{why}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Another test starting a program can hold the script open for a moment.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while start(&program, &file).is_err() {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let got = dir.join("-my $(game).prg.got");
        while !got.exists() {
            assert!(std::time::Instant::now() < end, "never started");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let want = format!("1|{}", file.display());
        assert_eq!(std::fs::read_to_string(got).unwrap(), want);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
