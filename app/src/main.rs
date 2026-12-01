#![forbid(unsafe_code)]
// A release build on Windows opens no console window next to its own.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! NightCarrier — a multi-machine terminal for retro-computer BBSes.
//!
//! Usage:
//! * `nightcarrier` — start with the banner; open Terminal → Address Book.
//! * `nightcarrier host:port` — connect immediately, with the settings of
//!   the address-book entry for that board if there is one.
//! * `nightcarrier file.seq` — load the file into the buffer and replay it.

use eframe::egui;

mod app;
#[cfg(feature = "test-control")]
mod control;
#[cfg(all(feature = "test-control", not(unix)))]
compile_error!("the test-control feature needs UNIX sockets (Linux)");
mod dialogs;
mod downloads;
mod keys;
mod machines;
mod net;
mod paste;
mod probe;
mod render;
mod ssh;

fn main() -> eframe::Result {
    let replay = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("NightCarrier")
            // Matches packaging/nightcarrier.desktop, so the desktop shows
            // the launcher's name and icon for the window.
            .with_app_id("nightcarrier")
            .with_icon(window_icon())
            .with_inner_size([700.0, 500.0])
            .with_min_inner_size([360.0, 260.0]),
        ..Default::default()
    };
    // Direct3D 12 through wgpu (see Cargo.toml).
    #[cfg(windows)]
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        ..options
    };
    eframe::run_native(
        "NightCarrier",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, replay)))),
    )
}

/// The app icon (from `assets/icons`, via `tools/assets/make_assets.py`).
fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_icon_decodes() {
        let icon = super::window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
    }
}
