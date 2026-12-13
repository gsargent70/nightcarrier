//! Open a folder in the desktop's file manager (the download and log
//! folders, from the Transfer menu and Settings).

use std::path::Path;

#[cfg(test)]
thread_local! {
    /// What tests would have opened, instead of a file manager.
    pub static OPENED: std::cell::RefCell<Vec<std::path::PathBuf>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Open `dir`, making it first if need be. Returns why not, if it can't.
/// Test-control runs open nothing, so no window reaches the desktop.
pub fn open(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
    #[cfg(test)]
    OPENED.with(|o| o.borrow_mut().push(dir.to_path_buf()));
    #[cfg(not(test))]
    if std::env::var_os("NIGHTCARRIER_CONTROL").is_none() {
        let program = if cfg!(windows) {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Couldn't open {}: {e}", dir.display()))?;
    }
    Ok(())
}
