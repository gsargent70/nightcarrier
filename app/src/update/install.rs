//! Download and install (SET-16): fetch the release's package and its
//! minisign signature, check the signature against the key built into the
//! app, unpack it beside this copy at once, and swap the files in when
//! NightCarrier quits, putting everything back if any step fails.
//!
//! Only a copy that can replace itself does this: the Linux release
//! folder (`bin/nightcarrier` beside `INSTALL.txt`), an AppImage, the
//! Windows folder (`nightcarrier.exe` beside `doc/`) or a Mac app (SET-17;
//! the whole bundle is replaced, so its signature stays whole), in a place
//! it can write to. Everything else keeps the download page.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Release, agent, http_error, now_secs};

/// The public key releases are signed with (`packaging/minisign.pub`).
pub const PUBLIC_KEY: &str = include_str!("../../../packaging/minisign.pub");

/// Folders inside the install folder that an update uses while it works.
const NEW_DIR: &str = ".nightcarrier-update-new";
const OLD_DIR: &str = ".nightcarrier-update-old";
/// Beside an AppImage: the new one, until NightCarrier quits.
const NEW_SUFFIX: &str = ".nightcarrier-update-new";
const OLD_SUFFIX: &str = ".nightcarrier-update-old";

/// The most a download may be (the packages are around 15 MB).
const DOWNLOAD_LIMIT: u64 = 256 * 1024 * 1024;

/// The kinds of package a copy can update itself from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// The release tarball, unpacked.
    Linux,
    /// The AppImage: one file.
    AppImage,
    /// The Windows zip, unpacked.
    Windows,
    /// `NightCarrier.app` from the macOS zip, wherever it was moved and
    /// whatever it's called now.
    Mac,
}

impl Platform {
    /// The package's top folder (what's inside the archive).
    pub fn stem(self, version: &str) -> String {
        let v = version.trim_start_matches('v');
        match self {
            Platform::Linux | Platform::AppImage => format!("nightcarrier-{v}-x86_64-linux"),
            Platform::Windows => format!("nightcarrier-{v}-x86_64-windows"),
            Platform::Mac => format!("nightcarrier-{v}-universal-macos"),
        }
    }

    /// The package's file name on the release.
    pub fn asset(self, version: &str) -> String {
        let v = version.trim_start_matches('v');
        match self {
            Platform::Linux => format!("{}.tar.gz", self.stem(v)),
            Platform::AppImage => format!("nightcarrier-{v}-x86_64.AppImage"),
            Platform::Windows | Platform::Mac => format!("{}.zip", self.stem(v)),
        }
    }

    /// The program inside an unpacked package.
    fn program(self) -> &'static str {
        match self {
            Platform::Linux | Platform::AppImage => "bin/nightcarrier",
            Platform::Windows => "nightcarrier.exe",
            // Inside the app bundle.
            Platform::Mac => "Contents/MacOS/NightCarrier",
        }
    }
}

/// Where a copy that can replace itself lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub platform: Platform,
    /// The package folder, or for an AppImage the file itself.
    pub path: PathBuf,
}

/// The copy at `exe` as something an update can replace: `Ok(None)` when
/// it isn't a release package at all, `Err(why)` when it is but can't be
/// written to. `appimage` is the AppImage running this ([`own_appimage`]), and
/// `writable` says whether a folder can be written to (tests say no).
pub fn find_target(
    exe: &Path,
    appimage: Option<&Path>,
    writable: &dyn Fn(&Path) -> bool,
) -> Result<Option<Target>, String> {
    let found = if let Some(file) = appimage {
        Some(Target {
            platform: Platform::AppImage,
            path: file.to_path_buf(),
        })
    } else if let Some(app) = exe
        .parent()
        .filter(|d| d.ends_with("Contents/MacOS"))
        .and_then(Path::parent)
        .and_then(Path::parent)
        .filter(|a| a.extension().is_some_and(|e| e == "app"))
    {
        Some(Target {
            platform: Platform::Mac,
            path: app.to_path_buf(),
        })
    } else if exe
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        exe.parent()
            .filter(|root| {
                exe.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("nightcarrier.exe"))
                    && root.join("doc/LICENSE").is_file()
            })
            .map(|root| Target {
                platform: Platform::Windows,
                path: root.to_path_buf(),
            })
    } else {
        exe.parent()
            .filter(|bin| bin.file_name().is_some_and(|n| n == "bin"))
            .and_then(Path::parent)
            .filter(|root| root.join("INSTALL.txt").is_file())
            .map(|root| Target {
                platform: Platform::Linux,
                path: root.to_path_buf(),
            })
    };
    let Some(t) = found else { return Ok(None) };
    // Every folder an update writes to.
    let dirs: Vec<PathBuf> = match t.platform {
        Platform::AppImage => t.path.parent().map(Path::to_path_buf).into_iter().collect(),
        Platform::Mac => t.path.parent().map(Path::to_path_buf).into_iter().collect(),
        Platform::Linux => vec![t.path.clone(), t.path.join("bin")],
        Platform::Windows => vec![t.path.clone()],
    };
    if let Some(d) = dirs.iter().find(|d| !writable(d)) {
        return Err(format!(
            "NightCarrier can't write to its folder ({}), so it can't replace itself",
            d.display()
        ));
    }
    Ok(Some(t))
}

/// The AppImage `exe` runs from, given what `$APPIMAGE` and `$APPDIR` say.
/// A program started from another AppImage (a file manager, a terminal, an
/// editor) inherits both, and an update must never replace that one: only
/// believe them when `exe` is inside the folder they name.
pub fn own_appimage(exe: &Path, file: Option<PathBuf>, folder: Option<PathBuf>) -> Option<PathBuf> {
    let folder = folder.filter(|f| f.is_absolute())?;
    let folder = folder.canonicalize().unwrap_or(folder);
    // (An unpacked copy of everything, "/", would match any program.)
    file.filter(|_| folder.parent().is_some() && exe.starts_with(&folder))
}

/// Whether a folder can be written to: make and remove a file in it.
pub fn folder_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".nightcarrier-write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Check a download against its signature: signed by our key, and the
/// signed comment names exactly this version and file, so an older signed
/// package can't be passed off as the new one.
pub fn verify(
    data: &[u8],
    signature: &str,
    public_key: &str,
    tag: &str,
    file: &str,
) -> Result<(), String> {
    let key = minisign_verify::PublicKey::decode(public_key.trim())
        .or_else(|_| minisign_verify::PublicKey::from_base64(public_key.trim()))
        .map_err(|_| "the built-in public key isn't readable".to_string())?;
    let sig = minisign_verify::Signature::decode(signature)
        .map_err(|_| "its signature file isn't readable".to_string())?;
    key.verify(data, &sig, false)
        .map_err(|_| "its signature doesn't match: it may be damaged or not ours".to_string())?;
    let want = format!("nightcarrier {tag} {file}");
    if sig.trusted_comment() != want {
        return Err(format!(
            "its signature is for something else (\"{}\", not \"{want}\")",
            sig.trusted_comment()
        ));
    }
    Ok(())
}

/// One file of a package: its path inside the package folder, its bytes,
/// and whether it should be executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub path: String,
    pub data: Vec<u8>,
    pub exec: bool,
}

/// A path inside a package, made safe: forward slashes, no `..`, nothing
/// absolute. `None` for anything that could land outside the folder.
fn safe_path(p: &str) -> Option<String> {
    if p.starts_with('/') || p.contains('\\') || p.contains(':') {
        return None;
    }
    let parts: Vec<&str> = p
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    if parts.is_empty() || parts.contains(&"..") {
        return None;
    }
    Some(parts.join("/"))
}

/// Strip the package's top folder (`stem/`) from a member's path. Members
/// outside it are refused: a package has nothing else.
fn under_stem(name: &str, stem: &str) -> Result<Option<String>, String> {
    let safe = safe_path(name).ok_or_else(|| format!("it has an unsafe path ({name})"))?;
    if safe == stem {
        return Ok(None); // the folder itself
    }
    match safe.strip_prefix(stem).and_then(|r| r.strip_prefix('/')) {
        Some(rest) => Ok(Some(rest.to_string())),
        None => Err(format!("it has a file outside {stem}/ ({name})")),
    }
}

/// Unpack a downloaded package into its files, paths relative to the
/// package folder. An AppImage is one file, the program itself.
pub fn unpack(data: &[u8], platform: Platform, version: &str) -> Result<Vec<PackageFile>, String> {
    let stem = platform.stem(version);
    let files = match platform {
        Platform::AppImage => {
            // An AppImage is an ELF program.
            if !data.starts_with(b"\x7fELF") {
                return Err("the download isn't an AppImage".into());
            }
            return Ok(vec![PackageFile {
                path: String::new(),
                data: data.to_vec(),
                exec: true,
            }]);
        }
        Platform::Linux => untar(&gunzip(data)?, &stem)?,
        Platform::Windows => unzip(data, &stem)?,
        // Just the app, its paths inside the bundle. ZIP keeps no modes
        // that are read here, so the programs are made executable by where
        // they are.
        Platform::Mac => unzip(data, &stem)?
            .into_iter()
            .filter_map(|f| {
                let path = f.path.strip_prefix("NightCarrier.app/")?.to_string();
                let exec = path.starts_with("Contents/MacOS/");
                Some(PackageFile { path, exec, ..f })
            })
            .collect(),
    };
    let main = platform.program();
    if !files.iter().any(|f| f.path == main) {
        return Err(format!("the package has no {main}"));
    }
    Ok(files)
}

/// A gzip file's contents (checked against its CRC and size by flate2).
fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(data)
        .take(DOWNLOAD_LIMIT * 4)
        .read_to_end(&mut out)
        .map_err(|_| "the download isn't a readable .tar.gz".to_string())?;
    Ok(out)
}

/// The files of a tar archive (ustar and GNU long names), under `stem/`.
fn untar(data: &[u8], stem: &str) -> Result<Vec<PackageFile>, String> {
    let bad = || "the package's file list is damaged".to_string();
    let octal = |b: &[u8]| -> Result<u64, String> {
        let s = std::str::from_utf8(b).map_err(|_| bad())?;
        let s = s.trim_matches(|c: char| c == '\0' || c == ' ');
        if s.is_empty() {
            return Ok(0);
        }
        u64::from_str_radix(s, 8).map_err(|_| bad())
    };
    let cstr = |b: &[u8]| -> String {
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        String::from_utf8_lossy(&b[..end]).into_owned()
    };
    let mut files = Vec::new();
    let mut at = 0;
    let mut long_name: Option<String> = None;
    while at + 512 <= data.len() {
        let h = &data[at..at + 512];
        if h.iter().all(|&b| b == 0) {
            break; // the end
        }
        let size = usize::try_from(octal(&h[124..136])?).map_err(|_| bad())?;
        let mode = octal(&h[100..108])?;
        let kind = h[156];
        let end = at
            .checked_add(512)
            .and_then(|s| s.checked_add(size))
            .ok_or_else(bad)?;
        let body = data.get(at + 512..end).ok_or_else(bad)?;
        let mut name = cstr(&h[0..100]);
        if &h[257..262] == b"ustar" {
            let prefix = cstr(&h[345..500]);
            if !prefix.is_empty() {
                name = format!("{prefix}/{name}");
            }
        }
        if let Some(n) = long_name.take() {
            name = n;
        }
        match kind {
            b'L' => long_name = Some(cstr(body)),
            b'0' | 0 => {
                if let Some(path) = under_stem(&name, stem)? {
                    files.push(PackageFile {
                        path,
                        data: body.to_vec(),
                        exec: mode & 0o111 != 0,
                    });
                }
            }
            b'5' => {
                under_stem(&name, stem)?;
            }
            // pax headers say nothing we need; links aren't in packages.
            b'x' | b'g' => {}
            _ => return Err(format!("the package has a link or special file ({name})")),
        }
        at += 512 + size.div_ceil(512) * 512;
    }
    Ok(files)
}

/// The files of a ZIP package, under `stem/`: read from the central
/// directory (stored or deflated members, each checked against its CRC).
fn unzip(data: &[u8], stem: &str) -> Result<Vec<PackageFile>, String> {
    let bad = || "the download isn't a readable ZIP".to_string();
    let u16_at = |at: usize| -> Result<usize, String> {
        let b = data.get(at..at + 2).ok_or_else(bad)?;
        Ok(usize::from(u16::from_le_bytes([b[0], b[1]])))
    };
    let u32_at = |at: usize| -> Result<u32, String> {
        let b = data.get(at..at + 4).ok_or_else(bad)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    // The end record: the last "PK\5\6" (a comment may follow it).
    let eocd = (0..data.len().saturating_sub(21))
        .rev()
        .take(65_536 + 22)
        .find(|&i| data[i..].starts_with(b"PK\x05\x06"))
        .ok_or_else(bad)?;
    let count = u16_at(eocd + 10)?;
    let mut at = u32_at(eocd + 16)? as usize;
    let mut files = Vec::new();
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4B50 {
            return Err(bad());
        }
        let method = u16_at(at + 10)?;
        let crc = u32_at(at + 16)?;
        let packed = u32_at(at + 20)? as usize;
        let size = u32_at(at + 24)? as usize;
        let (name_len, extra_len, comment_len) =
            (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        let local = u32_at(at + 42)? as usize;
        let name = data.get(at + 46..at + 46 + name_len).ok_or_else(bad)?;
        let name = String::from_utf8_lossy(name).into_owned();
        at += 46 + name_len + extra_len + comment_len;
        let dir = name.ends_with('/');
        let Some(path) = under_stem(&name, stem)? else {
            continue;
        };
        if dir {
            continue;
        }
        if u32_at(local)? != 0x0403_4B50 {
            return Err(bad());
        }
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let raw = data.get(start..start + packed).ok_or_else(bad)?;
        let body = match method {
            0 => raw.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(size);
                flate2::read::DeflateDecoder::new(raw)
                    .take(DOWNLOAD_LIMIT * 4)
                    .read_to_end(&mut out)
                    .map_err(|_| format!("{name} can't be unpacked"))?;
                out
            }
            m => {
                return Err(format!(
                    "{name} is packed a way NightCarrier can't read ({m})"
                ));
            }
        };
        let mut sum = flate2::Crc::new();
        sum.update(&body);
        if body.len() != size || sum.sum() != crc {
            return Err(format!("{name} fails its checksum"));
        }
        files.push(PackageFile {
            path,
            data: body,
            exec: false,
        });
    }
    Ok(files)
}

/// A downloaded, checked update, unpacked beside the copy and waiting to
/// be swapped in when NightCarrier quits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub version: String,
    pub target: Target,
    /// The package's files, relative to the package folder ("" for an
    /// AppImage).
    pub files: Vec<String>,
}

/// Where a staged file waits, and where it goes.
fn places(target: &Target, file: &str) -> (PathBuf, PathBuf) {
    match target.platform {
        Platform::AppImage => (suffixed(&target.path, NEW_SUFFIX), target.path.clone()),
        // A whole new bundle beside the old one.
        Platform::Mac => (
            suffixed(&target.path, NEW_SUFFIX).join(file),
            target.path.join(file),
        ),
        _ => (target.path.join(NEW_DIR).join(file), target.path.join(file)),
    }
}

fn suffixed(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Write the package's files beside the copy, ready to swap in.
pub fn stage(files: &[PackageFile], target: &Target, version: &str) -> Result<Staged, String> {
    clean_up(target);
    let fail =
        |what: &str, p: &Path, e: std::io::Error| format!("couldn't {what} {}: {e}", p.display());
    for f in files {
        let (staged, _) = places(target, &f.path);
        if let Some(d) = staged.parent() {
            std::fs::create_dir_all(d).map_err(|e| fail("make", d, e))?;
        }
        std::fs::write(&staged, &f.data).map_err(|e| fail("write", &staged, e))?;
        set_exec(&staged, f.exec).map_err(|e| fail("set the permissions of", &staged, e))?;
    }
    Ok(Staged {
        version: version.trim_start_matches('v').to_string(),
        target: target.clone(),
        files: files.iter().map(|f| f.path.clone()).collect(),
    })
}

/// Swap the staged files in: each old file is moved aside and the new one
/// moved in. If any move fails, the ones already done are put back, so a
/// failed update leaves the copy as it was. Old files are deleted at the
/// end, or at the next start where the system won't let a running program
/// go (Windows). `rename` is `std::fs::rename` except in tests. Returns
/// the program to start.
pub fn swap(
    staged: &Staged,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<PathBuf, String> {
    let t = &staged.target;
    if t.platform == Platform::Mac {
        return swap_bundle(staged, rename);
    }
    let old_base = match t.platform {
        Platform::AppImage => suffixed(&t.path, OLD_SUFFIX),
        _ => {
            let o = t.path.join(OLD_DIR);
            // One the system still holds (Windows): use another.
            if o.exists() {
                t.path.join(format!("{OLD_DIR}-{}", now_secs()))
            } else {
                o
            }
        }
    };
    let backup_of = |file: &str| match t.platform {
        Platform::AppImage => old_base.clone(),
        _ => old_base.join(file),
    };
    let fail =
        |what: &str, p: &Path, e: std::io::Error| format!("couldn't {what} {}: {e}", p.display());
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut result = Ok(());
    for file in &staged.files {
        let (new, dest) = places(t, file);
        let backup = backup_of(file);
        let mut step = || {
            if !new.is_file() {
                return Err(format!("the staged {} has gone", new.display()));
            }
            let mut moved = None;
            if dest.exists() {
                if let Some(d) = backup.parent() {
                    std::fs::create_dir_all(d).map_err(|e| fail("make", d, e))?;
                }
                rename(&dest, &backup).map_err(|e| fail("move aside", &dest, e))?;
                moved = Some(backup.clone());
            }
            done.push((dest.clone(), moved));
            if let Some(d) = dest.parent() {
                std::fs::create_dir_all(d).map_err(|e| fail("make", d, e))?;
            }
            rename(&new, &dest).map_err(|e| fail("move in", &dest, e))
        };
        if let Err(e) = step() {
            result = Err(e);
            break;
        }
    }
    if let Err(e) = result {
        // Put back what was moved, newest first.
        for (dest, backup) in done.into_iter().rev() {
            if let Some(b) = backup {
                let _ = std::fs::remove_file(&dest);
                let _ = std::fs::rename(&b, &dest);
            } else {
                let _ = std::fs::remove_file(&dest);
            }
        }
        clean_up(t);
        return Err(format!("{e}. The installed copy wasn't changed."));
    }
    clean_up(t);
    Ok(match t.platform {
        Platform::AppImage => t.path.clone(),
        p => t.path.join(p.program()),
    })
}

/// A Mac app: the old bundle moved aside, the new one moved in, the old
/// one put back if that fails.
fn swap_bundle(
    staged: &Staged,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<PathBuf, String> {
    let app = &staged.target.path;
    let (new, old) = (suffixed(app, NEW_SUFFIX), suffixed(app, OLD_SUFFIX));
    let fail = |what: &str, p: &Path, e: std::io::Error| {
        format!(
            "couldn't {what} {}: {e}. The installed copy wasn't changed.",
            p.display()
        )
    };
    if !new.join(Platform::Mac.program()).is_file() {
        clean_up(&staged.target);
        return Err(format!(
            "the staged {} has gone. The installed copy wasn't changed.",
            new.display()
        ));
    }
    let _ = std::fs::remove_dir_all(&old);
    if let Err(e) = rename(app, &old) {
        clean_up(&staged.target);
        return Err(fail("move aside", app, e));
    }
    if let Err(e) = rename(&new, app) {
        let _ = std::fs::rename(&old, app);
        clean_up(&staged.target);
        return Err(fail("move in", app, e));
    }
    clean_up(&staged.target);
    Ok(app.clone())
}

/// Remove what an earlier update left behind (best effort): run at start,
/// and before and after each update.
pub fn clean_up(target: &Target) {
    if target.platform == Platform::Mac {
        let _ = std::fs::remove_dir_all(suffixed(&target.path, NEW_SUFFIX));
        let _ = std::fs::remove_dir_all(suffixed(&target.path, OLD_SUFFIX));
        return;
    }
    if target.platform == Platform::AppImage {
        let _ = std::fs::remove_file(suffixed(&target.path, NEW_SUFFIX));
        let _ = std::fs::remove_file(suffixed(&target.path, OLD_SUFFIX));
        return;
    }
    let Ok(list) = std::fs::read_dir(&target.path) else {
        return;
    };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == NEW_DIR || name.starts_with(OLD_DIR) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(unix)]
fn set_exec(p: &Path, exec: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        p,
        std::fs::Permissions::from_mode(if exec { 0o755 } else { 0o644 }),
    )
}

#[cfg(not(unix))]
fn set_exec(_: &Path, _: bool) -> std::io::Result<()> {
    Ok(())
}

/// The update to swap in once the window has closed, and whether to start
/// the new copy then (Restart Now). The app sets it; `main` takes it.
pub static ON_QUIT: std::sync::Mutex<Option<(Staged, bool)>> = std::sync::Mutex::new(None);

/// After the window has closed: swap in a staged update, and start the new
/// copy if asked. A failure leaves the old copy as it was; it's reported
/// on stderr (the window has gone) and the next check offers it again.
pub fn finish() {
    let pending = ON_QUIT.lock().ok().and_then(|mut p| p.take());
    let Some((staged, restart)) = pending else {
        return;
    };
    match swap(&staged, &|a, b| std::fs::rename(a, b)) {
        Ok(program) => {
            eprintln!("NightCarrier {} is installed.", staged.version);
            if restart && let Err(e) = launch(&program) {
                eprintln!("couldn't start {}: {e}", program.display());
            }
        }
        Err(e) => eprintln!("The update to {} didn't install: {e}", staged.version),
    }
}

/// Start the newly installed copy (after this one has closed).
pub fn launch(program: &Path) -> std::io::Result<()> {
    if program.extension().is_some_and(|e| e == "app") {
        std::process::Command::new("open")
            .arg("-n")
            .arg(program)
            .spawn()
            .map(drop)
    } else {
        std::process::Command::new(program).spawn().map(drop)
    }
}

/// Download a file, counting bytes into `got` and its size (once known)
/// into `total`. Runs on a background thread.
pub fn download(url: &str, got: &AtomicU64, total: &AtomicU64) -> Result<Vec<u8>, String> {
    let resp = agent()
        .get(url)
        .call()
        .map_err(|e| http_error(e, "the download server"))?;
    if let Some(n) = resp.header("Content-Length").and_then(|v| v.parse().ok()) {
        total.store(n, Ordering::Relaxed);
    }
    let mut reader = resp.into_reader().take(DOWNLOAD_LIMIT + 1);
    let mut data = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("the download stopped ({e})"))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        got.store(data.len() as u64, Ordering::Relaxed);
    }
    if data.len() as u64 > DOWNLOAD_LIMIT {
        return Err("the download is far bigger than a NightCarrier package".into());
    }
    let want = total.load(Ordering::Relaxed);
    if want != 0 && want != data.len() as u64 {
        return Err("the download was cut short".into());
    }
    Ok(data)
}

/// What a running download is doing, shared with the window.
#[derive(Default)]
pub struct Progress {
    pub got: AtomicU64,
    pub total: AtomicU64,
    checking: std::sync::atomic::AtomicBool,
}

impl Progress {
    /// Downloaded; checking and unpacking.
    pub fn checking(&self) -> bool {
        self.checking.load(Ordering::Relaxed)
    }
}

/// Download, check and stage `release` for `target`: the whole job of the
/// Download and Install button, on a background thread. `key` is the
/// public key (the built-in one, except in tests).
pub fn download_and_stage(
    release: &Release,
    target: &Target,
    key: &str,
    progress: &Progress,
) -> Result<Staged, String> {
    let version = release.tag.trim_start_matches('v');
    let name = target.platform.asset(version);
    let url = release
        .assets
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, u)| u.clone())
        .ok_or_else(|| format!("the release has no {name}"))?;
    let sig_name = format!("{name}.minisig");
    let sig_url = release
        .assets
        .iter()
        .find(|(n, _)| *n == sig_name)
        .map(|(_, u)| u.clone())
        .ok_or_else(|| {
            format!("the release has no signature for {name}, so it can't be checked")
        })?;
    let sig = download(&sig_url, &AtomicU64::new(0), &AtomicU64::new(0))?;
    let data = download(&url, &progress.got, &progress.total)?;
    progress.checking.store(true, Ordering::Relaxed);
    let sig =
        String::from_utf8(sig).map_err(|_| "its signature file isn't readable".to_string())?;
    verify(&data, &sig, key, &release.tag, &name).map_err(|e| format!("{name}: {e}"))?;
    let files = unpack(&data, target.platform, version)?;
    stage(&files, target, version)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::update::tests::{Routes, serve};
    use std::io::Write;

    /// A fresh, empty folder for one test.
    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "nightcarrier-install-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A key pair for signing test releases: (public key file text,
    /// secret key).
    pub(crate) fn test_key() -> (String, minisign::SecretKey) {
        let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        (kp.pk.to_box().unwrap().to_string(), kp.sk)
    }

    /// A signature file for `data`, with this trusted comment.
    pub(crate) fn sign(sk: &minisign::SecretKey, data: &[u8], comment: &str) -> String {
        minisign::sign(None, sk, std::io::Cursor::new(data), Some(comment), None)
            .unwrap()
            .to_string()
    }

    /// A tar archive of `(path, data, mode)`, ustar, written from the
    /// layout; a `kind` other than `0` (a link) for paths ending in `@`.
    pub(crate) fn tar(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
        fn header(name: &str, size: usize, mode: u32, kind: u8) -> [u8; 512] {
            let mut h = [0u8; 512];
            let n = name.as_bytes();
            h[..n.len().min(100)].copy_from_slice(&n[..n.len().min(100)]);
            h[100..107].copy_from_slice(format!("{mode:07o}").as_bytes());
            h[108..115].copy_from_slice(b"0000000");
            h[116..123].copy_from_slice(b"0000000");
            h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
            h[136..147].copy_from_slice(b"00000000000");
            h[156] = kind;
            h[257..263].copy_from_slice(b"ustar\0");
            h[263..265].copy_from_slice(b"00");
            h[148..156].copy_from_slice(b"        ");
            let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
            h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
            h
        }
        let mut out = Vec::new();
        let pad = |out: &mut Vec<u8>| out.resize(out.len().div_ceil(512) * 512, 0);
        for (name, data, mode) in files {
            if name.len() > 100 {
                let long = format!("{name}\0");
                out.extend_from_slice(&header("././@LongLink", long.len(), 0, b'L'));
                out.extend_from_slice(long.as_bytes());
                pad(&mut out);
            }
            let (name, kind) = if let Some(n) = name.strip_suffix('@') {
                (n, b'2')
            } else if name.ends_with('/') {
                (*name, b'5')
            } else {
                (*name, b'0')
            };
            out.extend_from_slice(&header(name, data.len(), *mode, kind));
            out.extend_from_slice(data);
            pad(&mut out);
        }
        out.extend_from_slice(&[0u8; 1024]);
        out
    }

    pub(crate) fn gzip(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    /// A ZIP written from the layout: each member stored, or deflated when
    /// its name ends in `.exe` or `.md` (7-Zip deflates them).
    pub(crate) fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let mut crc = flate2::Crc::new();
            crc.update(data);
            let deflate = name.ends_with(".exe") || name.ends_with(".md");
            let packed = if deflate {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let at = out.len() as u32;
            let mut fixed = Vec::new();
            fixed.extend_from_slice(&[20, 0, 0, 0, if deflate { 8 } else { 0 }, 0, 0, 0, 0, 0]);
            fixed.extend_from_slice(&crc.sum().to_le_bytes());
            fixed.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            fixed.extend_from_slice(&(data.len() as u32).to_le_bytes());
            fixed.extend_from_slice(&(name.len() as u16).to_le_bytes());
            fixed.extend_from_slice(&[0, 0]);
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&fixed);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&packed);
            central.extend_from_slice(b"PK\x01\x02\x14\x00");
            central.extend_from_slice(&fixed);
            central.extend_from_slice(&[0; 10]);
            central.extend_from_slice(&at.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let (cd_at, cd_len) = (out.len() as u32, central.len() as u32);
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        let n = (files.len() as u16).to_le_bytes();
        out.extend_from_slice(&[n[0], n[1], n[0], n[1]]);
        out.extend_from_slice(&cd_len.to_le_bytes());
        out.extend_from_slice(&cd_at.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    /// A Linux package for `version`, laid out as `build-linux.sh` does.
    pub(crate) fn linux_package(version: &str, program: &[u8]) -> Vec<u8> {
        let stem = Platform::Linux.stem(version);
        let p = |s: &str| format!("{stem}/{s}");
        let names = [
            p(""),
            p("bin/"),
            p("bin/nightcarrier"),
            p("doc/manual.md"),
            p("INSTALL.txt"),
            p("install.sh"),
        ];
        gzip(&tar(&[
            (&names[0], b"", 0o755),
            (&names[1], b"", 0o755),
            (&names[2], program, 0o755),
            (&names[3], b"new manual", 0o644),
            (&names[4], b"new install notes", 0o644),
            (&names[5], b"new install.sh", 0o755),
        ]))
    }

    /// An installed Linux package in a new folder, with a file of the
    /// user's own.
    pub(crate) fn installed_linux(name: &str) -> PathBuf {
        let root = temp_dir(name);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("doc")).unwrap();
        std::fs::write(root.join("bin/nightcarrier"), b"old program").unwrap();
        std::fs::write(root.join("doc/manual.md"), b"old manual").unwrap();
        std::fs::write(root.join("INSTALL.txt"), b"old install notes").unwrap();
        std::fs::write(root.join("install.sh"), b"old install.sh").unwrap();
        std::fs::write(root.join("my-notes.txt"), b"mine").unwrap();
        root
    }

    fn linux_target(root: &Path) -> Target {
        Target {
            platform: Platform::Linux,
            path: root.to_path_buf(),
        }
    }

    fn read(p: impl AsRef<Path>) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    #[test]
    fn asset_names_match_the_build_scripts() {
        assert_eq!(
            Platform::Linux.asset("v1.0.4"),
            "nightcarrier-1.0.4-x86_64-linux.tar.gz"
        );
        assert_eq!(
            Platform::Windows.asset("1.0.4"),
            "nightcarrier-1.0.4-x86_64-windows.zip"
        );
        assert_eq!(
            Platform::AppImage.asset("1.0.4"),
            "nightcarrier-1.0.4-x86_64.AppImage"
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packaging");
        for (script, line) in [
            ("build-linux.sh", "NAME=\"nightcarrier-$VER-x86_64-linux\""),
            (
                "build-windows.sh",
                "NAME=\"nightcarrier-$VERSION-x86_64-windows\"",
            ),
            (
                "build-appimage.sh",
                "OUT=\"dist/nightcarrier-$VERSION-x86_64.AppImage\"",
            ),
            (
                "build-macos.sh",
                "NAME=\"nightcarrier-$VER-universal-macos\"",
            ),
        ] {
            assert!(read(root.join(script)).contains(line), "{script}");
        }
        // And what the release folders hold that find_target looks for.
        assert!(read(root.join("build-linux.sh")).contains("$OUT/INSTALL.txt"));
        assert!(read(root.join("build-windows.sh")).contains("cp README.md LICENSE"));
    }

    /// A copy started from inside another AppImage isn't that AppImage.
    /// (AppImages are Linux's, and so are these paths.)
    #[cfg(unix)]
    #[test]
    fn only_its_own_appimage_counts() {
        let own = |exe: &str, folder: Option<&str>| {
            let file = Some(PathBuf::from("/home/me/Apps/Some.AppImage"));
            own_appimage(Path::new(exe), file, folder.map(PathBuf::from)).is_some()
        };
        let inside = "/tmp/.mount_nightcX1/usr/bin/nightcarrier";
        assert!(own(inside, Some("/tmp/.mount_nightcX1")));
        assert!(own(inside, Some("/tmp/.mount_nightcX1/")));
        assert!(!own(inside, Some("/tmp/.mount_nightc")));
        assert!(!own(
            "/opt/nc/bin/nightcarrier",
            Some("/tmp/.mount_editor2")
        ));
        assert!(!own("/opt/nc/bin/nightcarrier", None));
        assert!(!own("/opt/nc/bin/nightcarrier", Some("")));
        assert!(!own("/opt/nc/bin/nightcarrier", Some("/")));
        let exe = Path::new(inside);
        let folder = Some(PathBuf::from("/tmp/.mount_nightcX1"));
        assert_eq!(own_appimage(exe, None, folder), None);
    }

    #[test]
    fn a_copy_that_can_replace_itself_is_found() {
        let yes = |_: &Path| true;
        let no = |_: &Path| false;
        let root = installed_linux("find");
        let exe = root.join("bin/nightcarrier");
        assert_eq!(find_target(&exe, None, &yes), Ok(Some(linux_target(&root))));
        let e = find_target(&exe, None, &no).unwrap_err();
        assert!(e.contains("can't write to its folder"), "{e}");
        // Built from source: no INSTALL.txt above bin/.
        std::fs::remove_file(root.join("INSTALL.txt")).unwrap();
        assert_eq!(find_target(&exe, None, &yes), Ok(None));
        // An AppImage, wherever it is.
        let app = root.join("Apps/nightcarrier.AppImage");
        assert_eq!(
            find_target(
                Path::new("/tmp/.mount_x/usr/bin/nightcarrier"),
                Some(&app),
                &yes
            ),
            Ok(Some(Target {
                platform: Platform::AppImage,
                path: app.clone()
            }))
        );
        // The Windows folder.
        let win = temp_dir("find-win");
        std::fs::create_dir_all(win.join("doc")).unwrap();
        std::fs::write(win.join("doc/LICENSE"), b"MIT").unwrap();
        assert_eq!(
            find_target(&win.join("nightcarrier.exe"), None, &yes),
            Ok(Some(Target {
                platform: Platform::Windows,
                path: win.clone()
            }))
        );
        assert_eq!(find_target(&win.join("other.exe"), None, &yes), Ok(None));
    }

    #[test]
    fn signatures_must_be_ours_and_name_the_file() {
        let (pk, sk) = test_key();
        let (other_pk, _) = test_key();
        let data = b"package bytes";
        let name = "nightcarrier-1.0.4-x86_64-linux.tar.gz";
        let good = sign(&sk, data, &format!("nightcarrier v1.0.4 {name}"));
        assert_eq!(verify(data, &good, &pk, "v1.0.4", name), Ok(()));
        let e = verify(data, &good, &other_pk, "v1.0.4", name).unwrap_err();
        assert!(e.contains("doesn't match"), "{e}");
        let e = verify(b"package bytez", &good, &pk, "v1.0.4", name).unwrap_err();
        assert!(e.contains("doesn't match"), "{e}");
        // An older release's signature, or another file's.
        let old = sign(&sk, data, &format!("nightcarrier v1.0.3 {name}"));
        let e = verify(data, &old, &pk, "v1.0.4", name).unwrap_err();
        assert!(e.contains("for something else"), "{e}");
        assert!(verify(data, "junk", &pk, "v1.0.4", name).is_err());
        // The built-in key reads.
        assert!(minisign_verify::PublicKey::decode(PUBLIC_KEY.trim()).is_ok());
    }

    /// A signature made by `packaging/sign-release.sh` with the real
    /// minisign program (as CI makes them) passes the app's check, and the
    /// script refuses a key that isn't the public one it's given. Skipped
    /// without `minisign`.
    #[test]
    fn the_signing_script_and_the_app_agree() {
        let run = |cmd: &mut std::process::Command| cmd.output().map(|o| o.status.success()).ok();
        if !matches!(
            run(std::process::Command::new("minisign").arg("-v")),
            Some(true)
        ) {
            eprintln!("skipped: no minisign");
            return;
        }
        let dir = temp_dir("signscript");
        let (pub_file, key) = (dir.join("try.pub"), dir.join("try.key"));
        assert_eq!(
            run(std::process::Command::new("minisign")
                .args(["-G", "-W", "-p"])
                .arg(&pub_file)
                .arg("-s")
                .arg(&key)),
            Some(true)
        );
        let dist = dir.join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        let name = Platform::Linux.asset("1.0.4");
        let pkg = linux_package("1.0.4", b"new program");
        std::fs::write(dist.join(&name), &pkg).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packaging/sign-release.sh");
        let sign = |public: &Path| {
            run(std::process::Command::new("sh")
                .arg(&script)
                .arg(&dist)
                .arg("v1.0.4")
                .arg(&key)
                .arg(public))
        };
        assert_eq!(sign(&pub_file), Some(true));
        let sig = read(dist.join(format!("{name}.minisig")));
        let pk = read(&pub_file);
        assert_eq!(verify(&pkg, &sig, &pk, "v1.0.4", &name), Ok(()));
        assert!(verify(&pkg, &sig, &pk, "v1.0.5", &name).is_err());
        let (other, _) = test_key();
        std::fs::write(dir.join("other.pub"), other).unwrap();
        assert_eq!(
            sign(&dir.join("other.pub")),
            Some(false),
            "a wrong key passed"
        );
    }

    #[test]
    fn packages_unpack_and_odd_ones_are_refused() {
        let files = unpack(
            &linux_package("1.0.4", b"new program"),
            Platform::Linux,
            "1.0.4",
        )
        .unwrap();
        let names: Vec<_> = files.iter().map(|f| (f.path.as_str(), f.exec)).collect();
        assert_eq!(
            names,
            [
                ("bin/nightcarrier", true),
                ("doc/manual.md", false),
                ("INSTALL.txt", false),
                ("install.sh", true)
            ]
        );
        // A long name.
        let long = format!("nightcarrier-1.0.4-x86_64-linux/doc/{}.md", "x".repeat(120));
        let files = untar(
            &tar(&[(&long, b"long", 0o644)]),
            "nightcarrier-1.0.4-x86_64-linux",
        )
        .unwrap();
        assert_eq!(files[0].path.len(), 4 + 120 + 3);
        let stem = "nightcarrier-1.0.4-x86_64-linux";
        for (bad, why) in [
            (format!("{stem}/../evil"), "unsafe path"),
            ("/etc/evil".to_string(), "unsafe path"),
            ("other/file".to_string(), "outside"),
            (format!("{stem}/bin/link@"), "link"),
        ] {
            let e = untar(&tar(&[(&bad, b"x", 0o644)]), stem).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
        let e = unpack(
            &gzip(&tar(&[(&format!("{stem}/doc/a.md"), b"x", 0o644)])),
            Platform::Linux,
            "1.0.4",
        )
        .unwrap_err();
        assert!(e.contains("no bin/nightcarrier"), "{e}");
        assert!(unpack(b"not gzip", Platform::Linux, "1.0.4").is_err());
        // A tar cut short.
        let mut cut = tar(&[(&format!("{stem}/bin/nightcarrier"), &[1u8; 2000], 0o755)]);
        cut.truncate(1024);
        assert!(untar(&cut, stem).is_err());

        // Windows: stored and deflated members, checked.
        let w = "nightcarrier-1.0.4-x86_64-windows";
        let z = zip(&[
            (&format!("{w}/"), b""),
            (&format!("{w}/nightcarrier.exe"), b"new exe new exe new exe"),
            (&format!("{w}/doc/manual.md"), b"new manual"),
            (&format!("{w}/doc/LICENSE"), b"MIT"),
        ]);
        let files = unpack(&z, Platform::Windows, "1.0.4").unwrap();
        let got: Vec<_> = files
            .iter()
            .map(|f| (f.path.as_str(), f.data.as_slice()))
            .collect();
        assert_eq!(
            got,
            [
                ("nightcarrier.exe", &b"new exe new exe new exe"[..]),
                ("doc/manual.md", b"new manual"),
                ("doc/LICENSE", b"MIT"),
            ]
        );
        // A damaged member fails its checksum.
        let mut bad = z.clone();
        let at = bad.windows(3).position(|w| w == b"MIT").unwrap();
        bad[at] = b'X';
        let e = unpack(&bad, Platform::Windows, "1.0.4").unwrap_err();
        assert!(e.contains("checksum"), "{e}");
        assert!(unpack(b"PK junk", Platform::Windows, "1.0.4").is_err());

        // An AppImage is the program itself.
        assert!(unpack(b"\x7fELF rest", Platform::AppImage, "1.0.4").is_ok());
        assert!(unpack(b"<html>", Platform::AppImage, "1.0.4").is_err());
    }

    /// Staged beside the copy, then swapped in: the package's files are
    /// new, the user's own file is untouched, nothing is left over.
    #[test]
    fn an_update_stages_then_swaps_in() {
        let root = installed_linux("swap");
        // A portable copy's settings (SET-19) live in the install folder.
        std::fs::write(root.join("portable"), b"").unwrap();
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::write(root.join("data/config.json"), b"my settings").unwrap();
        let t = linux_target(&root);
        let files = unpack(
            &linux_package("1.0.4", b"new program"),
            Platform::Linux,
            "1.0.4",
        )
        .unwrap();
        let staged = stage(&files, &t, "v1.0.4").unwrap();
        assert_eq!(staged.version, "1.0.4");
        // Nothing changed yet.
        assert_eq!(read(root.join("bin/nightcarrier")), "old program");
        assert_eq!(
            read(root.join(NEW_DIR).join("bin/nightcarrier")),
            "new program"
        );
        let program = swap(&staged, &|a, b| std::fs::rename(a, b)).unwrap();
        assert_eq!(program, root.join("bin/nightcarrier"));
        assert_eq!(read(root.join("bin/nightcarrier")), "new program");
        assert_eq!(read(root.join("doc/manual.md")), "new manual");
        assert_eq!(read(root.join("install.sh")), "new install.sh");
        assert_eq!(read(root.join("my-notes.txt")), "mine");
        assert_eq!(read(root.join("data/config.json")), "my settings");
        assert!(root.join("portable").is_file());
        assert!(!root.join(NEW_DIR).exists() && !root.join(OLD_DIR).exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &str| {
                std::fs::metadata(root.join(p))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777
            };
            assert_eq!(
                (mode("bin/nightcarrier"), mode("doc/manual.md")),
                (0o755, 0o644)
            );
        }
    }

    /// A move failing halfway puts everything back as it was.
    #[test]
    fn a_failed_swap_changes_nothing() {
        for fail_at in 1..=6 {
            let root = installed_linux("rollback");
            let t = linux_target(&root);
            let files = unpack(
                &linux_package("1.0.4", b"new program"),
                Platform::Linux,
                "1.0.4",
            )
            .unwrap();
            let staged = stage(&files, &t, "1.0.4").unwrap();
            let calls = std::cell::Cell::new(0);
            let flaky = |a: &Path, b: &Path| {
                calls.set(calls.get() + 1);
                if calls.get() == fail_at {
                    Err(std::io::Error::other("disk full"))
                } else {
                    std::fs::rename(a, b)
                }
            };
            let e = swap(&staged, &flaky).unwrap_err();
            assert!(
                e.contains("disk full") && e.contains("wasn't changed"),
                "{e}"
            );
            assert_eq!(
                read(root.join("bin/nightcarrier")),
                "old program",
                "{fail_at}"
            );
            assert_eq!(read(root.join("doc/manual.md")), "old manual", "{fail_at}");
            assert_eq!(
                read(root.join("INSTALL.txt")),
                "old install notes",
                "{fail_at}"
            );
            assert_eq!(read(root.join("install.sh")), "old install.sh", "{fail_at}");
            assert!(!root.join(NEW_DIR).exists() && !root.join(OLD_DIR).exists());
        }
    }

    #[test]
    fn an_appimage_swaps_itself() {
        let dir = temp_dir("appimage");
        let app = dir.join("NightCarrier.AppImage");
        std::fs::write(&app, b"\x7fELF old").unwrap();
        let t = Target {
            platform: Platform::AppImage,
            path: app.clone(),
        };
        let files = unpack(b"\x7fELF new", Platform::AppImage, "1.0.4").unwrap();
        let staged = stage(&files, &t, "1.0.4").unwrap();
        assert_eq!(read(&app), "\x7fELF old");
        assert_eq!(swap(&staged, &|a, b| std::fs::rename(a, b)).unwrap(), app);
        assert_eq!(read(&app), "\x7fELF new");
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "leftovers: {left:?}");
    }

    /// The macOS zip as `build-macos.sh` lays it out.
    fn mac_package(version: &str, program: &[u8]) -> Vec<u8> {
        let stem = Platform::Mac.stem(version);
        let p = |s: &str| format!("{stem}/{s}");
        zip(&[
            (&p("NightCarrier.app/Contents/MacOS/NightCarrier"), program),
            (&p("NightCarrier.app/Contents/Info.plist"), b"new plist"),
            (
                &p("NightCarrier.app/Contents/_CodeSignature/CodeResources"),
                b"new seal",
            ),
            (&p("README-MACOS.txt"), b"readme"),
            (&p("doc/manual.md"), b"manual"),
        ])
    }

    /// A Mac app, renamed and moved to its own Applications folder, with a
    /// file the new version doesn't have.
    fn installed_mac(name: &str) -> PathBuf {
        let apps = temp_dir(name);
        let app = apps.join("My NightCarrier.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::create_dir_all(app.join("Contents/Resources")).unwrap();
        std::fs::write(app.join("Contents/MacOS/NightCarrier"), b"old program").unwrap();
        std::fs::write(app.join("Contents/Info.plist"), b"old plist").unwrap();
        std::fs::write(app.join("Contents/Resources/stale.txt"), b"stale").unwrap();
        std::fs::write(apps.join("Other.app"), b"another app").unwrap();
        app
    }

    #[test]
    fn a_mac_app_is_replaced_whole() {
        let app = installed_mac("mac");
        let exe = app.join("Contents/MacOS/NightCarrier");
        let target = Target {
            platform: Platform::Mac,
            path: app.clone(),
        };
        assert_eq!(find_target(&exe, None, &|_| true), Ok(Some(target.clone())));
        assert!(find_target(&exe, None, &|_| false).is_err());
        let files = unpack(
            &mac_package("1.0.4", b"new program"),
            Platform::Mac,
            "1.0.4",
        )
        .unwrap();
        let got: Vec<_> = files.iter().map(|f| (f.path.as_str(), f.exec)).collect();
        assert_eq!(
            got,
            [
                ("Contents/MacOS/NightCarrier", true),
                ("Contents/Info.plist", false),
                ("Contents/_CodeSignature/CodeResources", false),
            ]
        );
        let staged = stage(&files, &target, "1.0.4").unwrap();
        assert_eq!(read(&exe), "old program", "swapped too soon");
        assert_eq!(swap(&staged, &|a, b| std::fs::rename(a, b)).unwrap(), app);
        assert_eq!(read(&exe), "new program");
        assert_eq!(
            read(app.join("Contents/_CodeSignature/CodeResources")),
            "new seal"
        );
        assert!(
            !app.join("Contents/Resources/stale.txt").exists(),
            "an old file stayed"
        );
        let mut left: Vec<_> = std::fs::read_dir(app.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["My NightCarrier.app", "Other.app"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&exe).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o755);
        }

        // Either rename failing leaves the old app as it was.
        for fail_at in 1..=2 {
            let app = installed_mac("macfail");
            let target = Target {
                platform: Platform::Mac,
                path: app.clone(),
            };
            let staged = stage(&files, &target, "1.0.4").unwrap();
            let calls = std::cell::Cell::new(0);
            let flaky = |a: &Path, b: &Path| {
                calls.set(calls.get() + 1);
                if calls.get() == fail_at {
                    Err(std::io::Error::other("busy"))
                } else {
                    std::fs::rename(a, b)
                }
            };
            let e = swap(&staged, &flaky).unwrap_err();
            assert!(e.contains("wasn't changed"), "{e}");
            assert_eq!(read(app.join("Contents/MacOS/NightCarrier")), "old program");
            assert_eq!(read(app.join("Contents/Resources/stale.txt")), "stale");
            assert_eq!(std::fs::read_dir(app.parent().unwrap()).unwrap().count(), 2);
        }
    }

    /// The whole job against a fake GitHub: download, check, stage. A
    /// package with a wrong or missing signature is never staged.
    #[test]
    fn download_and_stage_checks_before_staging() {
        let (pk, sk) = test_key();
        let (_, other) = test_key();
        let name = Platform::Linux.asset("1.0.4");
        let pkg = linux_package("1.0.4", b"new program");
        for (sig, ok) in [
            (
                Some(sign(&sk, &pkg, &format!("nightcarrier v1.0.4 {name}"))),
                true,
            ),
            (
                Some(sign(&other, &pkg, &format!("nightcarrier v1.0.4 {name}"))),
                false,
            ),
            (None, false),
        ] {
            let mut routes = Routes::new();
            routes.insert(format!("/dl/{name}"), (200, pkg.clone()));
            let mut assets = vec![name.clone()];
            if let Some(s) = &sig {
                routes.insert(format!("/dl/{name}.minisig"), (200, s.clone().into_bytes()));
                assets.push(format!("{name}.minisig"));
            }
            let base = serve(routes);
            let release = Release {
                tag: "v1.0.4".into(),
                assets: assets
                    .iter()
                    .map(|a| (a.clone(), format!("{base}/dl/{a}")))
                    .collect(),
                ..Default::default()
            };
            let root = installed_linux("job");
            let p = Progress::default();
            let r = download_and_stage(&release, &linux_target(&root), &pk, &p);
            assert_eq!(r.is_ok(), ok, "{r:?}");
            assert_eq!(root.join(NEW_DIR).exists(), ok);
            assert_eq!(read(root.join("bin/nightcarrier")), "old program");
            if ok {
                assert_eq!(p.got.load(Ordering::Relaxed), pkg.len() as u64);
            } else if sig.is_none() {
                assert!(r.unwrap_err().contains("no signature"));
            }
        }
    }
}
