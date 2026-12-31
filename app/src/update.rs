//! The update checker (SET-15): ask GitHub and itch.io for the newest
//! release, and say where to get it.
//!
//! Everything here except [`fetch_latest`] is plain logic with no network,
//! so tests drive it directly; [`fetch_latest`] is tested against a local
//! fake server. The windows and the background thread are in
//! `app/updates.rs`.

use std::path::Path;
use std::time::Duration;

pub mod install;

/// The GitHub API's answer for the newest release.
pub const GITHUB_LATEST: &str =
    "https://api.github.com/repos/gsargent70/nightcarrier/releases/latest";
/// The release people see, for "Open Download Page".
pub const RELEASES_PAGE: &str = "https://github.com/gsargent70/nightcarrier/releases/latest";
/// itch.io's keyless "latest build" answer; the channel name goes on the end.
pub const ITCH_LATEST: &str =
    "https://itch.io/api/1/x/wharf/latest?target=gsargent/night-carrier&channel_name=";
pub const ITCH_PAGE: &str = "https://gsargent.itch.io/night-carrier";

/// The version of this copy.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How often to look for a new version by itself. Off unless the user
/// turns it on (they're asked once, on the first run).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cadence {
    #[default]
    Off,
    AtStart,
    Daily,
    Weekly,
    Monthly,
}

impl Cadence {
    pub const ALL: [Cadence; 5] = [
        Cadence::Off,
        Cadence::AtStart,
        Cadence::Daily,
        Cadence::Weekly,
        Cadence::Monthly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Cadence::Off => "Never",
            Cadence::AtStart => "Each time it starts",
            Cadence::Daily => "Once a day",
            Cadence::Weekly => "Once a week",
            Cadence::Monthly => "Once a month",
        }
    }

    /// What's saved in the settings.
    pub fn code(self) -> u8 {
        self as u8
    }

    /// A saved code back; anything unknown is Off.
    pub fn from_code(code: u8) -> Self {
        Self::ALL
            .get(usize::from(code))
            .copied()
            .unwrap_or_default()
    }

    /// Whether a check is due at start-up, given when the last one was
    /// (seconds since 1970; 0 for never) and the time now. A clock that
    /// went backwards counts as due, so a wrong date can't stop checks.
    pub fn due(self, last: u64, now: u64) -> bool {
        let every = match self {
            Cadence::Off => return false,
            Cadence::AtStart => return true,
            Cadence::Daily => 86_400,
            Cadence::Weekly => 7 * 86_400,
            Cadence::Monthly => 30 * 86_400,
        };
        now < last || now - last >= every
    }
}

/// Seconds since 1970, now.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// How long ago `then` was, for "Last checked" ("never" for 0). Relative,
/// so there's no time zone to get wrong.
pub fn ago(then: u64, now: u64) -> String {
    if then == 0 {
        return "never".into();
    }
    let secs = now.saturating_sub(then);
    let (n, unit) = match secs {
        0..60 => return "just now".into(),
        60..3600 => (secs / 60, "minute"),
        3600..86_400 => (secs / 3600, "hour"),
        _ => (secs / 86_400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Release notes (Markdown) as plain text for the window: headings without
/// their `#`s, bullets as `•`, links as their text, no `**` or backticks.
pub fn notes_text(md: &str) -> String {
    let mut out = Vec::new();
    for line in md.lines() {
        let indent = line.len() - line.trim_start().len();
        let body = line.trim_start();
        let body = if body.starts_with('#') {
            body.trim_start_matches('#').trim_start().to_string()
        } else if let Some(rest) = body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")) {
            format!("• {rest}")
        } else {
            body.to_string()
        };
        // [text](url) → text
        let mut text = String::new();
        let mut rest = body.as_str();
        while let Some(open) = rest.find('[') {
            let tail = &rest[open..];
            match (tail.find("]("), tail.find(')')) {
                (Some(mid), Some(close)) if mid < close => {
                    text.push_str(&rest[..open]);
                    text.push_str(&tail[1..mid]);
                    rest = &tail[close + 1..];
                }
                _ => {
                    text.push_str(&rest[..open + 1]);
                    rest = &rest[open + 1..];
                }
            }
        }
        text.push_str(rest);
        let text = text.replace("**", "").replace('`', "");
        out.push(format!("{}{text}", " ".repeat(indent)));
    }
    out.join("\n").trim().to_string()
}

/// A version's numbers (`v1.0.4` → `[1, 0, 4]`), or `None` if it isn't one.
pub fn parse_version(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches('v');
    if v.is_empty() {
        return None;
    }
    v.split('.').map(|p| p.parse().ok()).collect()
}

/// Whether `latest` is newer than `current`. Anything that isn't a version
/// is never newer.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// The newest release, as GitHub describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    /// The tag (`v1.0.4`).
    pub tag: String,
    /// Its release notes (Markdown, shown as text).
    pub notes: String,
    /// Its page on GitHub.
    pub page: String,
    /// Each file attached to it: name and download address.
    pub assets: Vec<(String, String)>,
}

/// Read GitHub's answer for a release.
pub fn parse_github(json: &str) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|_| "GitHub's answer wasn't readable".to_string())?;
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let tag = text("tag_name");
    if parse_version(&tag).is_none() {
        return Err("GitHub's answer has no version in it".into());
    }
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    Some((
                        a.get("name")?.as_str()?.to_string(),
                        a.get("browser_download_url")?.as_str()?.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Release {
        tag,
        notes: text("body"),
        page: text("html_url"),
        assets,
    })
}

/// Read itch.io's answer: the version its newest build was pushed as.
pub fn parse_itch(json: &str) -> Result<String, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|_| "itch.io's answer wasn't readable".to_string())?;
    match v.get("latest").and_then(|x| x.as_str()) {
        Some(ver) if parse_version(ver).is_some() => Ok(ver.to_string()),
        _ => Err("itch.io's answer has no version in it".into()),
    }
}

/// The itch.io channel this copy's builds go to (`packaging/itch-publish.sh`;
/// there's no Mac channel, and every channel has the same version).
pub fn itch_channel() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

/// Where this copy runs from, and so how it's updated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallKind {
    /// Installed by the itch.io app, which does its own updates.
    Itch,
    /// A Flatpak: updated by the software centre or `flatpak update`.
    Flatpak,
    /// Installed by the system's package manager (the AUR packages).
    System,
    /// A release package or AppImage it can write to: it can replace
    /// itself (SET-16).
    Package(install::Target),
    /// A release package or AppImage it can't write to: the reason.
    ReadOnly(String),
    /// Anything else (built from source, say): the download page.
    Download,
}

impl InstallKind {
    /// How to get the new version, under the version found.
    pub fn how(&self) -> String {
        match self {
            InstallKind::Itch => "Update it from the itch app.".into(),
            InstallKind::Flatpak => {
                "Update it from your software centre, or with \"flatpak update\".".into()
            }
            InstallKind::System => "Update it with your system's package manager.".into(),
            InstallKind::Package(_) => "Download and Install fetches it from GitHub, checks \
                its signature and unpacks it beside this copy; it takes this copy's place \
                when NightCarrier quits."
                .into(),
            InstallKind::ReadOnly(why) => {
                format!("This copy can't update itself: {why}. Download it from the release page.")
            }
            InstallKind::Download => "Download it from the release page.".into(),
        }
    }
}

/// Work out how the copy at `exe` was installed. `flatpak` says whether
/// it runs in a Flatpak (`FLATPAK_ID` is set there), `appimage` is
/// the AppImage it runs from ([`install::own_appimage`]), and `writable` whether a folder can be written to (tests
/// say no).
pub fn detect(
    exe: &Path,
    flatpak: bool,
    appimage: Option<&Path>,
    writable: &dyn Fn(&Path) -> bool,
) -> InstallKind {
    if flatpak {
        return InstallKind::Flatpak;
    }
    // The itch app puts `.itch.toml` beside the program (Windows) or in
    // the folder above `bin/` (Linux).
    let dir = exe.parent();
    let up = dir.and_then(Path::parent);
    if [dir, up]
        .into_iter()
        .flatten()
        .any(|d| d.join(".itch.toml").is_file())
    {
        return InstallKind::Itch;
    }
    match install::find_target(exe, appimage, writable) {
        Ok(Some(t)) => return InstallKind::Package(t),
        Err(why) => return InstallKind::ReadOnly(why),
        Ok(None) => {}
    }
    if cfg!(unix) && exe.starts_with("/usr") {
        return InstallKind::System;
    }
    InstallKind::Download
}

/// The HTTP client: a User-Agent naming the app (GitHub requires one), and
/// timeouts so a dead connection can't hang the check.
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(&format!("NightCarrier/{VERSION}"))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
}

fn http_error(e: ureq::Error, what: &str) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("{what} answered with error {code}"),
        ureq::Error::Transport(t) => format!("couldn't reach {what} ({t})"),
    }
}

/// Where to ask: the real addresses, or the ones a hand check names in
/// `NIGHTCARRIER_UPDATE_URL` / `NIGHTCARRIER_ITCH_URL`.
pub fn github_url() -> String {
    std::env::var("NIGHTCARRIER_UPDATE_URL").unwrap_or_else(|_| GITHUB_LATEST.to_string())
}

pub fn itch_url() -> String {
    std::env::var("NIGHTCARRIER_ITCH_URL").unwrap_or_else(|_| ITCH_LATEST.to_string())
}

/// What a check found: the newest version either place has, with GitHub's
/// release when that's where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Without the `v`.
    pub version: String,
    /// GitHub's release for it (notes and files), if GitHub has it.
    pub release: Option<Release>,
}

fn get(url: &str, what: &str) -> Result<String, String> {
    agent()
        .get(url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| http_error(e, what))?
        .into_string()
        .map_err(|e| format!("{what}'s answer was cut short ({e})"))
}

/// Ask GitHub (at `github`) and itch.io (at `itch`, the channel name added)
/// for the newest version, at the same time; the newer answer wins. One
/// place failing is fine; both failing gives GitHub's reason. Runs on a
/// background thread.
pub fn fetch_latest(github: &str, itch: &str) -> Result<Found, String> {
    let itch_url = format!("{itch}{}", itch_channel());
    let (gh, it) = std::thread::scope(|s| {
        let it = s.spawn(|| get(&itch_url, "itch.io").and_then(|b| parse_itch(&b)));
        let gh = get(github, "GitHub").and_then(|b| parse_github(&b));
        let it = it
            .join()
            .unwrap_or_else(|_| Err("the itch.io check stopped".into()));
        (gh, it)
    });
    let gh_found = |r: Release| Found {
        version: r.tag.trim_start_matches('v').to_string(),
        release: Some(r),
    };
    let it_found = |v: String| Found {
        version: v.trim_start_matches('v').to_string(),
        release: None,
    };
    match (gh, it) {
        (Ok(r), Ok(v)) if is_newer(&v, &r.tag) => Ok(it_found(v)),
        (Ok(r), _) => Ok(gh_found(r)),
        (Err(_), Ok(v)) => Ok(it_found(v)),
        (Err(e), Err(_)) => Err(e),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};

    /// A fake server's answers: path (with query) to status and body.
    pub(crate) type Routes = HashMap<String, (u16, Vec<u8>)>;

    /// A tiny HTTP server for one test: each path answers with its status
    /// and body, anything else with 404. Returns its base address.
    pub(crate) fn serve(routes: Routes) -> String {
        serve_with(|_| routes)
    }

    /// [`serve`], with the routes made from the server's own address (for
    /// answers that link to its other paths).
    pub(crate) fn serve_with(routes: impl FnOnce(&str) -> Routes) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let routes = routes(&base);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                        break;
                    }
                }
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (status, body) = routes
                    .get(&path)
                    .cloned()
                    .unwrap_or((404, b"not found".to_vec()));
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        base
    }

    /// GitHub's answer for a release at `base` with these files.
    pub(crate) fn github_json(base: &str, tag: &str, files: &[&str]) -> String {
        let assets: Vec<String> = files
            .iter()
            .map(|f| format!(r#"{{"name":"{f}","browser_download_url":"{base}/dl/{f}","size":1}}"#))
            .collect();
        format!(
            r#"{{"tag_name":"{tag}","name":"NightCarrier {tag}","body":"What's new:\r\n- **Faster** calls","html_url":"{base}/page","assets":[{}]}}"#,
            assets.join(",")
        )
    }

    /// A fake GitHub and itch.io answering with these versions (`None`:
    /// that place fails). Returns (GitHub address, itch.io address).
    pub(crate) fn fake_release(github: Option<&str>, itch: Option<&str>) -> (String, String) {
        let mut routes = Routes::new();
        if let Some(tag) = github {
            routes.insert(
                "/latest".into(),
                (200, github_json("http://x", tag, &[]).into_bytes()),
            );
        }
        if let Some(v) = itch {
            routes.insert(
                format!("/itch?c={}", itch_channel()),
                (200, format!(r#"{{"latest":"{v}"}}"#).into_bytes()),
            );
        }
        let base = serve(routes);
        (format!("{base}/latest"), format!("{base}/itch?c="))
    }

    #[test]
    fn cadence_is_due_after_its_interval_and_off_never_is() {
        let day = 86_400;
        assert!(!Cadence::Off.due(0, 10 * day));
        assert!(Cadence::AtStart.due(10 * day, 10 * day));
        assert!(Cadence::Daily.due(0, day));
        assert!(!Cadence::Daily.due(day, 2 * day - 1));
        assert!(Cadence::Weekly.due(day, 8 * day));
        assert!(!Cadence::Weekly.due(day, 8 * day - 1));
        assert!(!Cadence::Monthly.due(day, 30 * day));
        assert!(Cadence::Monthly.due(day, 31 * day));
        // A clock set back counts as due.
        assert!(Cadence::Monthly.due(10 * day, 9 * day));
        for c in Cadence::ALL {
            assert_eq!(Cadence::from_code(c.code()), c);
        }
        assert_eq!(Cadence::from_code(200), Cadence::Off);
    }

    #[test]
    fn last_checked_reads_as_time_ago() {
        assert_eq!(ago(0, 100), "never");
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(100, 100 + 60), "1 minute ago");
        assert_eq!(ago(100, 100 + 7200), "2 hours ago");
        assert_eq!(ago(100, 100 + 86_400), "1 day ago");
        assert_eq!(ago(100, 100 + 9 * 86_400), "9 days ago");
        assert_eq!(ago(500, 100), "just now");
    }

    #[test]
    fn release_notes_lose_their_markdown() {
        let md = "## What's new\r\n\r\n- **Signed** releases: see [the manual](https://x/y#z).\n  * `ncctl` [sic]\n#No space";
        assert_eq!(
            notes_text(md),
            "What's new\n\n• Signed releases: see the manual.\n  • ncctl [sic]\nNo space"
        );
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("1.0.4", "1.0.3"));
        assert!(is_newer("v1.0.10", "1.0.9"));
        assert!(is_newer("1.1", "1.0.99"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("1.0.3", "1.0.3"));
        assert!(!is_newer("v1.0.3", "1.0.3.0"));
        assert!(!is_newer("1.0.2", "1.0.3"));
        assert!(!is_newer("nightly", "1.0.3"));
        assert!(!is_newer("", "1.0.3"));
        assert!(!is_newer("1.0.x", "1.0.3"));
    }

    #[test]
    fn github_and_itch_answers_are_read() {
        let r = parse_github(&github_json("http://h", "v1.0.4", &["a.zip"])).unwrap();
        assert_eq!(r.tag, "v1.0.4");
        assert_eq!(r.page, "http://h/page");
        assert!(r.notes.contains("Faster"));
        assert_eq!(r.assets, vec![("a.zip".into(), "http://h/dl/a.zip".into())]);
        assert!(parse_github("{}").is_err());
        assert!(parse_github("<html>rate limited</html>").is_err());
        assert_eq!(parse_itch(r#"{"latest":"1.0.4"}"#).unwrap(), "1.0.4");
        assert!(parse_itch(r#"{"errors":["not found"]}"#).is_err());
    }

    /// The real answers' shapes, as GitHub and itch.io gave them on
    /// 2026-12-13 (trimmed), and the itch channels the publish script uses.
    #[test]
    fn real_answer_shapes_and_channels() {
        let gh = r#"{"url":"u","html_url":"https://github.com/gsargent70/nightcarrier/releases/tag/v1.0.3","tag_name":"v1.0.3","name":"NightCarrier 1.0.3","body":"notes","assets":[{"name":"nightcarrier-1.0.3-x86_64-linux.tar.gz","browser_download_url":"https://github.com/gsargent70/nightcarrier/releases/download/v1.0.3/nightcarrier-1.0.3-x86_64-linux.tar.gz"}]}"#;
        let r = parse_github(gh).unwrap();
        assert_eq!(r.tag, "v1.0.3");
        assert_eq!(r.assets.len(), 1);
        assert_eq!(parse_itch(r#"{"latest":"1.0.3"}"#).unwrap(), "1.0.3");
        let script = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../packaging/itch-publish.sh"),
        )
        .unwrap();
        assert!(script.contains("gsargent/night-carrier"));
        for ch in ["linux", "windows"] {
            assert!(script.contains(&format!("$work/{ch}/.itch.toml")), "{ch}");
        }
        assert!(ITCH_LATEST.contains("target=gsargent/night-carrier&"));
    }

    #[test]
    fn install_kind_is_worked_out_from_the_programs_place() {
        let root = std::env::temp_dir().join(format!(
            "nightcarrier-update-detect-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("tar/bin")).unwrap();
        std::fs::create_dir_all(root.join("win")).unwrap();
        let tar_exe = root.join("tar/bin/nightcarrier");
        let win_exe = root.join("win/nightcarrier.exe");
        assert_eq!(
            detect(&tar_exe, false, None, &|_| true),
            InstallKind::Download
        );
        assert_eq!(
            detect(&win_exe, false, None, &|_| true),
            InstallKind::Download
        );
        assert_eq!(
            detect(&tar_exe, true, None, &|_| true),
            InstallKind::Flatpak
        );
        // A release folder: it can replace itself, if it can write there.
        std::fs::write(root.join("tar/INSTALL.txt"), "notes").unwrap();
        let target = install::Target {
            platform: install::Platform::Linux,
            path: root.join("tar"),
        };
        assert_eq!(
            detect(&tar_exe, false, None, &|_| true),
            InstallKind::Package(target)
        );
        assert!(matches!(
            detect(&tar_exe, false, None, &|_| false),
            InstallKind::ReadOnly(why) if why.contains("can't write")
        ));
        // The itch app's copy is the itch app's to update.
        std::fs::write(root.join("tar/.itch.toml"), "[[actions]]").unwrap();
        std::fs::write(root.join("win/.itch.toml"), "[[actions]]").unwrap();
        assert_eq!(detect(&tar_exe, false, None, &|_| true), InstallKind::Itch);
        assert_eq!(detect(&win_exe, false, None, &|_| true), InstallKind::Itch);
        if cfg!(unix) {
            assert_eq!(
                detect(Path::new("/usr/bin/nightcarrier"), false, None, &|_| true),
                InstallKind::System
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The real GitHub and itch.io answer with a version (on demand: it
    /// needs the internet). `cargo test -p nightcarrier live_update_check
    /// -- --ignored`
    #[test]
    #[ignore]
    fn live_update_check() {
        let f = fetch_latest(GITHUB_LATEST, ITCH_LATEST).unwrap();
        assert!(parse_version(&f.version).is_some(), "{f:?}");
        let r = f.release.expect("GitHub's release");
        assert!(
            r.assets
                .iter()
                .any(|(n, _)| n.ends_with("x86_64-linux.tar.gz"))
        );
        eprintln!("newest: {}", f.version);
    }

    /// Both places are asked; the newer answer wins, and one failing is
    /// fine.
    #[test]
    fn a_check_asks_github_and_itch_and_takes_the_newer() {
        let (gh, it) = fake_release(Some("v1.0.9"), Some("1.0.8"));
        let f = fetch_latest(&gh, &it).unwrap();
        assert_eq!(f.version, "1.0.9");
        assert!(f.release.unwrap().notes.contains("Faster"));

        let (gh, it) = fake_release(Some("v1.0.8"), Some("1.0.9"));
        let f = fetch_latest(&gh, &it).unwrap();
        assert_eq!((f.version.as_str(), f.release), ("1.0.9", None));

        let (gh, it) = fake_release(None, Some("1.0.9"));
        assert_eq!(fetch_latest(&gh, &it).unwrap().version, "1.0.9");

        let (gh, it) = fake_release(Some("v1.0.9"), None);
        assert_eq!(fetch_latest(&gh, &it).unwrap().version, "1.0.9");

        let (gh, it) = fake_release(None, None);
        let e = fetch_latest(&gh, &it).unwrap_err();
        assert!(e.contains("GitHub answered with error 404"), "{e}");
    }
}
