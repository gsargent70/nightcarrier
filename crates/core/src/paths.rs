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

use std::ffi::OsString;
use std::path::PathBuf;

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
    config_dir_in(Platform::current(), &real_env)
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
    data_dir_in(Platform::current(), &real_env)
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
}
