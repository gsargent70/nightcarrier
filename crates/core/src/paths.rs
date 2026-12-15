//! Where NightCarrier keeps its files, on Linux, Windows and macOS.
//!
//! | | Linux | Windows | macOS |
//! |---|---|---|---|
//! | [`home`] | `$HOME` | `%USERPROFILE%` | `$HOME` |
//! | [`config_dir`] (settings, address book) | `$XDG_CONFIG_HOME/nightcarrier`, else `~/.config/nightcarrier` | `%APPDATA%\NightCarrier` | `~/Library/Application Support/NightCarrier` |
//! | [`data_dir`] (the user's ROMs and fonts) | `$XDG_DATA_HOME/nightcarrier`, else `~/.local/share/nightcarrier` | `%APPDATA%\NightCarrier` | `~/Library/Application Support/NightCarrier` |
//!
//! Each function has a `*_in` twin that takes the platform and the
//! environment, so both platforms' rules are tested everywhere.
//!
//! **Portable mode** (SET-19): a file named `portable` beside the program
//! (or, for the Linux release's `bin/nightcarrier`, in the release folder)
//! puts settings and data in a `data` folder beside it instead, for a copy
//! carried on a USB stick. Saved passwords stay in each computer's own
//! password store.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The file that turns portable mode on.
pub const PORTABLE_FILE: &str = "portable";
/// The folder settings and data go in, in portable mode.
pub const PORTABLE_DATA: &str = "data";

/// Where settings and data go in portable mode, if this copy is portable.
pub fn portable_dir() -> Option<PathBuf> {
    // Not on the Mac: the app bundle is replaced whole on update (with
    // anything put inside it), and changing it breaks its signature.
    if cfg!(target_os = "macos") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    portable_dir_in(exe.parent()?)
}

/// [`portable_dir`] for a program in `program_dir`.
pub fn portable_dir_in(program_dir: &Path) -> Option<PathBuf> {
    let mut places = vec![program_dir];
    if program_dir.file_name().is_some_and(|n| n == "bin")
        && let Some(release) = program_dir.parent()
    {
        places.push(release);
    }
    places
        .into_iter()
        .find(|p| p.join(PORTABLE_FILE).is_file())
        .map(|p| p.join(PORTABLE_DATA))
}

/// The platform whose conventions to follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// Linux and other Unix-like systems (XDG folders).
    Unix,
    /// Windows (`%APPDATA%`, `%USERPROFILE%`).
    Windows,
    /// macOS (`~/Library/Application Support`).
    Mac,
}

impl Platform {
    /// The platform this program was built for.
    pub const fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::Mac
        } else {
            Platform::Unix
        }
    }
}

/// An environment lookup: a variable's value, if set and not empty.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

fn real_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

fn var(env: Env, name: &str) -> Option<PathBuf> {
    env(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The user's home folder.
pub fn home() -> Option<PathBuf> {
    home_in(Platform::current(), &real_env)
}

/// [`home`] for `platform`, reading `env`.
pub fn home_in(platform: Platform, env: Env) -> Option<PathBuf> {
    match platform {
        Platform::Unix | Platform::Mac => var(env, "HOME"),
        Platform::Windows => var(env, "USERPROFILE").or_else(|| var(env, "HOME")),
    }
}

/// NightCarrier's settings folder (it holds `config.json`).
pub fn config_dir() -> Option<PathBuf> {
    portable_dir().or_else(|| config_dir_in(Platform::current(), &real_env))
}

/// [`config_dir`] for `platform`, reading `env`.
pub fn config_dir_in(platform: Platform, env: Env) -> Option<PathBuf> {
    match platform {
        Platform::Unix => var(env, "XDG_CONFIG_HOME")
            .or_else(|| Some(home_in(platform, env)?.join(".config")))
            .map(|d| d.join("nightcarrier")),
        Platform::Windows => appdata(env),
        Platform::Mac => application_support(env),
    }
}

/// NightCarrier's data folder, where the user can put ROMs and fonts.
pub fn data_dir() -> Option<PathBuf> {
    portable_dir().or_else(|| data_dir_in(Platform::current(), &real_env))
}

/// [`data_dir`] for `platform`, reading `env`.
pub fn data_dir_in(platform: Platform, env: Env) -> Option<PathBuf> {
    match platform {
        Platform::Unix => var(env, "XDG_DATA_HOME")
            .or_else(|| Some(home_in(platform, env)?.join(".local").join("share")))
            .map(|d| d.join("nightcarrier")),
        Platform::Windows => appdata(env),
        Platform::Mac => application_support(env),
    }
}

/// `~/Library/Application Support/NightCarrier` (settings and data both).
fn application_support(env: Env) -> Option<PathBuf> {
    Some(
        home_in(Platform::Mac, env)?
            .join("Library")
            .join("Application Support")
            .join("NightCarrier"),
    )
}

/// `%APPDATA%\NightCarrier`, else the same under the home folder.
fn appdata(env: Env) -> Option<PathBuf> {
    var(env, "APPDATA")
        .or_else(|| {
            Some(
                home_in(Platform::Windows, env)?
                    .join("AppData")
                    .join("Roaming"),
            )
        })
        .map(|d| d.join("NightCarrier"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn unix_follows_xdg() {
        let env = env_of(&[("HOME", "/home/u")]);
        assert_eq!(home_in(Platform::Unix, &env), Some("/home/u".into()));
        assert_eq!(
            config_dir_in(Platform::Unix, &env),
            Some("/home/u/.config/nightcarrier".into())
        );
        assert_eq!(
            data_dir_in(Platform::Unix, &env),
            Some("/home/u/.local/share/nightcarrier".into())
        );
        let env = env_of(&[
            ("HOME", "/home/u"),
            ("XDG_CONFIG_HOME", "/c"),
            ("XDG_DATA_HOME", "/d"),
        ]);
        assert_eq!(
            config_dir_in(Platform::Unix, &env),
            Some("/c/nightcarrier".into())
        );
        assert_eq!(
            data_dir_in(Platform::Unix, &env),
            Some("/d/nightcarrier".into())
        );
    }

    #[test]
    fn empty_variables_are_unset() {
        let env = env_of(&[("HOME", "/home/u"), ("XDG_CONFIG_HOME", "")]);
        assert_eq!(
            config_dir_in(Platform::Unix, &env),
            Some("/home/u/.config/nightcarrier".into())
        );
        assert_eq!(config_dir_in(Platform::Unix, &env_of(&[])), None);
    }

    #[test]
    fn mac_uses_application_support() {
        let env = env_of(&[("HOME", "/Users/u"), ("XDG_CONFIG_HOME", "/ignored")]);
        let want = PathBuf::from("/Users/u/Library/Application Support/NightCarrier");
        assert_eq!(config_dir_in(Platform::Mac, &env), Some(want.clone()));
        assert_eq!(data_dir_in(Platform::Mac, &env), Some(want));
        assert_eq!(config_dir_in(Platform::Mac, &env_of(&[])), None);
    }

    #[test]
    fn windows_uses_appdata() {
        let env = env_of(&[
            ("USERPROFILE", r"C:\Users\u"),
            ("APPDATA", r"C:\Users\u\AppData\Roaming"),
        ]);
        assert_eq!(home_in(Platform::Windows, &env), Some(r"C:\Users\u".into()));
        let app = PathBuf::from(r"C:\Users\u\AppData\Roaming").join("NightCarrier");
        assert_eq!(config_dir_in(Platform::Windows, &env), Some(app.clone()));
        assert_eq!(data_dir_in(Platform::Windows, &env), Some(app));
        // No APPDATA: the usual place under the profile.
        let env = env_of(&[("USERPROFILE", r"C:\Users\u")]);
        assert_eq!(
            config_dir_in(Platform::Windows, &env),
            Some(
                PathBuf::from(r"C:\Users\u")
                    .join("AppData")
                    .join("Roaming")
                    .join("NightCarrier")
            )
        );
    }

    #[test]
    fn portable_mode_needs_the_file() {
        let root = std::env::temp_dir().join(format!("nc-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        // No file: not portable.
        assert_eq!(portable_dir_in(&root), None);
        assert_eq!(portable_dir_in(&bin), None);
        // A folder of that name doesn't count.
        std::fs::create_dir(root.join(PORTABLE_FILE)).unwrap();
        assert_eq!(portable_dir_in(&root), None);
        std::fs::remove_dir(root.join(PORTABLE_FILE)).unwrap();
        // Beside the program (the Windows zip)...
        std::fs::write(root.join(PORTABLE_FILE), "").unwrap();
        assert_eq!(portable_dir_in(&root), Some(root.join("data")));
        // ...or in the release folder above bin/ (the Linux tarball).
        assert_eq!(portable_dir_in(&bin), Some(root.join("data")));
        // But only above a folder called bin.
        let other = root.join("other");
        std::fs::create_dir(&other).unwrap();
        assert_eq!(portable_dir_in(&other), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
