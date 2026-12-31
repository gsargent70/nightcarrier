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
//! * `nightcarrier board.qwk` — take in the mail packet and show it.
//! * `nightcarrier --version`, `--help` — print and end (see `cli.rs`).

use eframe::egui;

mod app;
mod art;
mod audio;
mod cli;
#[cfg(feature = "test-control")]
mod control;
#[cfg(all(feature = "test-control", not(unix)))]
compile_error!("the test-control feature needs UNIX sockets (Linux)");
mod desktop;
mod dialogs;
mod downloads;
mod keys;
mod line;
mod machines;
mod mail;
mod net;
mod notify;
mod open_folder;
mod open_with;
mod paste;
mod probe;
mod render;
mod saver;
mod secrets;
mod session_log;
mod snapshot;
mod ssh;
mod theme;
mod tls;
mod update;
mod watch;
mod websocket;

fn main() -> eframe::Result {
    let replay = match cli::parse(std::env::args_os().skip(1)) {
        cli::Action::Start(open) => open,
        cli::Action::Print(text) => std::process::exit(cli::say(&text, false)),
        cli::Action::Refuse(text) => std::process::exit(cli::say(&text, true)),
    };
    // The window opens at the size it had last time (TERM-13).
    let saved =
        nightcarrier_book::Config::default_path().map(|p| nightcarrier_book::Config::open(&p).0);
    let (size, maximized) = saved.map_or((None, false), |c| {
        (c.window_size, cfg!(windows) && c.window_maximized)
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("NightCarrier")
            // Matches packaging/nightcarrier.desktop, so the desktop shows
            // the launcher's name and icon for the window.
            .with_app_id("nightcarrier")
            .with_icon(window_icon())
            .with_inner_size(window_size(size))
            .with_min_inner_size(MIN_SIZE),
        // Without this, NVIDIA's Wayland driver blocks every frame while
        // the window is covered, and the terminal stops reading the
        // connection (transfers stall). egui only redraws when something
        // changed, so this costs nothing.
        vsync: !cfg!(target_os = "linux"),
        ..Default::default()
    };
    // Direct3D 12 through wgpu (see Cargo.toml).
    #[cfg(windows)]
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        ..options
    };
    let result = eframe::run_native(
        "NightCarrier",
        options,
        Box::new(move |cc| {
            // Not in the options above: there Windows applies the size after
            // it, and the window is "maximised" at its old size (TERM-29).
            if maximized {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            Ok(Box::new(app::App::new(cc, replay)))
        }),
    );
    // A downloaded update goes in now the window has closed (SET-16).
    update::install::finish();
    result
}

const MIN_SIZE: [f32; 2] = [360.0, 260.0];

/// The size to open at: the saved one, kept within sensible bounds, else
/// 700 × 500.
fn window_size(saved: Option<[f32; 2]>) -> [f32; 2] {
    match saved {
        Some([w, h]) if w.is_finite() && h.is_finite() => [
            w.clamp(MIN_SIZE[0], 10_000.0),
            h.clamp(MIN_SIZE[1], 10_000.0),
        ],
        _ => [700.0, 500.0],
    }
}

/// The app icon (from `assets/icons`, via `tools/assets/make_assets.py`).
fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_size_is_bounded() {
        use super::window_size;
        assert_eq!(window_size(None), [700.0, 500.0]);
        assert_eq!(window_size(Some([1024.0, 768.0])), [1024.0, 768.0]);
        assert_eq!(window_size(Some([10.0, 1e9])), [360.0, 10_000.0]);
        assert_eq!(window_size(Some([f32::NAN, 400.0])), [700.0, 500.0]);
    }

    #[test]
    fn window_icon_decodes() {
        let icon = super::window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
    }
}
