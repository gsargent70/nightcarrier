//! The update checker's windows and background check (SET-15): Help →
//! Check for Updates…, the one-time question on the first run, and the
//! check at start-up. The logic is in `crate::update`.
//!
//! Nothing here interrupts a call: the first-run question and an
//! automatic check's news wait until no call or transfer is running, and
//! Download and Install (SET-16) and Restart Now are off until then.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui;

use super::App;
use crate::update::install::{self, Progress, Staged};
use crate::update::{self, Cadence, Found, InstallKind};

/// A download running: its progress, and its result to come.
type Job = (Arc<Progress>, Receiver<Result<Staged, String>>);

/// What the update checker keeps while running (its settings are in
/// `Config`).
pub(super) struct Updates {
    /// The first-run question is waiting to be asked.
    pub(super) ask_now: bool,
    /// The Check for Updates window is open.
    pub(super) show: bool,
    /// An automatic check found a version to offer: the window opens once
    /// no call or transfer is running.
    pub(super) offer_waiting: bool,
    /// How this copy was installed; worked out once, at start-up.
    pub(super) kind: InstallKind,
    /// A check running in the background, and whether it was automatic.
    checking: Option<(Receiver<Result<Found, String>>, bool)>,
    /// What the last check found.
    pub(super) found: Option<Result<Found, String>>,
    /// Where to ask: GitHub's and itch.io's addresses, or a test's.
    pub(super) github_url: String,
    pub(super) itch_url: String,
    /// The public key downloads are checked with: the built-in one, except
    /// in tests.
    pub(super) key: String,
    /// A download running in the background.
    job: Option<Job>,
    /// How the last download went: the update waiting to go in when
    /// NightCarrier quits, or why not.
    pub(super) staged: Option<Result<Staged, String>>,
    /// Restart Now was pressed: quit, then start the new copy.
    pub(super) restart: bool,
}

impl Updates {
    pub(super) fn new() -> Self {
        let kind = std::env::current_exe()
            .map(|exe| {
                let exe = exe.canonicalize().unwrap_or(exe);
                let var = |name| std::env::var_os(name).map(std::path::PathBuf::from);
                let appimage = install::own_appimage(&exe, var("APPIMAGE"), var("APPDIR"));
                update::detect(
                    &exe,
                    std::env::var_os("FLATPAK_ID").is_some(),
                    appimage.as_deref(),
                    &install::folder_writable,
                )
            })
            .unwrap_or(InstallKind::Download);
        // Tidy up after an earlier update (a Windows program the system
        // still held, or one staged but never swapped in).
        if let InstallKind::Package(t) = &kind {
            install::clean_up(t);
        }
        Updates {
            ask_now: false,
            show: false,
            offer_waiting: false,
            kind,
            checking: None,
            found: None,
            github_url: update::github_url(),
            itch_url: update::itch_url(),
            key: install::PUBLIC_KEY.to_string(),
            job: None,
            staged: None,
            restart: false,
        }
    }

    /// The download running, if any.
    #[cfg(test)]
    pub(super) fn downloading(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn checking(&self) -> bool {
        self.checking.is_some()
    }
}

impl App {
    /// At start-up: ask the first-run question, or start an automatic
    /// check if one is due. Not called in tests or under test control,
    /// which never ask or check by themselves.
    pub(super) fn start_updates(&mut self, ctx: &egui::Context) {
        self.updates.ask_now = !self.config.update_asked;
        let cadence = Cadence::from_code(self.config.update_cadence);
        if cadence.due(self.config.update_last_check, update::now_secs()) {
            self.start_update_check(ctx, true);
        }
    }

    /// Ask for the newest version in the background. An automatic check
    /// stays quiet unless there's a version to offer.
    pub(super) fn start_update_check(&mut self, ctx: &egui::Context, automatic: bool) {
        if self.updates.checking.is_some() {
            return;
        }
        let (github, itch) = (
            self.updates.github_url.clone(),
            self.updates.itch_url.clone(),
        );
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::fetch_latest(&github, &itch));
            ctx.request_repaint();
        });
        self.updates.checking = Some((rx, automatic));
        if !automatic {
            self.updates.found = None;
        }
    }

    /// Download, check and stage the release found, in the background.
    pub(super) fn start_update_install(&mut self, ctx: &egui::Context) {
        let u = &mut self.updates;
        let InstallKind::Package(target) = u.kind.clone() else {
            return;
        };
        let Some(Ok(Found {
            release: Some(release),
            ..
        })) = u.found.clone()
        else {
            return;
        };
        if u.job.is_some() {
            return;
        }
        let progress = Arc::new(Progress::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let (p, key, ctx) = (progress.clone(), u.key.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(install::download_and_stage(&release, &target, &key, &p));
            ctx.request_repaint();
        });
        u.staged = None;
        u.job = Some((progress, rx));
    }

    /// Take a finished check's answer, and open the window for an
    /// automatic check's news once nothing is running.
    pub(super) fn poll_updates(&mut self) {
        let u = &mut self.updates;
        if let Some((rx, automatic)) = &u.checking {
            let automatic = *automatic;
            let result = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("the check stopped".into())),
            };
            if let Some(result) = result {
                u.checking = None;
                if result.is_ok() {
                    self.config.update_last_check = update::now_secs();
                    self.save_config();
                }
                let u = &mut self.updates;
                // An automatic check only speaks up for a new version the
                // user hasn't skipped.
                let offer = matches!(&result, Ok(f)
                    if update::is_newer(&f.version, update::VERSION)
                        && f.version != self.config.update_skip);
                if !automatic || offer {
                    u.found = Some(result);
                }
                if automatic && offer {
                    u.offer_waiting = true;
                }
            }
        }
        if let Some((_, rx)) = &self.updates.job {
            let result = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("the download stopped".into())),
            };
            if let Some(result) = result {
                self.updates.job = None;
                // main() swaps it in once the window has closed; tests
                // never hand it over.
                if let Ok(s) = &result
                    && !cfg!(test)
                    && let Ok(mut q) = install::ON_QUIT.lock()
                {
                    *q = Some((s.clone(), false));
                }
                self.updates.staged = Some(result);
            }
        }
        if self.updates.offer_waiting && !self.busy_for_updates() {
            self.updates.offer_waiting = false;
            self.updates.show = true;
        }
    }

    /// A call or transfer is running: nothing about updates pops up.
    pub(super) fn busy_for_updates(&self) -> bool {
        self.session.is_some() || self.transfer.is_some() || self.dial.is_some()
    }

    /// Help → Check for Updates…
    pub(super) fn open_updates(&mut self, ctx: &egui::Context) {
        self.updates.show = true;
        self.updates.ask_now = false;
        if !self.config.update_asked {
            self.config.update_asked = true;
            self.save_config();
        }
        if self.updates.found.is_none() {
            self.start_update_check(ctx, false);
        }
    }

    /// The question on the first run: check for updates by itself or not.
    /// It waits while a call or transfer is running, or while there is
    /// something to say about the settings file.
    pub(super) fn update_question(&mut self, ctx: &egui::Context) {
        if !self.updates.ask_now || self.busy_for_updates() || self.windows.rescue.is_some() {
            return;
        }
        let mut answer = None;
        egui::Window::new("Check for updates?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .max_width(440.0)
            .show(ctx, |ui| {
                ui.label(
                    "NightCarrier can look for a new version once a week and tell \
                     you when there is one. It asks GitHub and itch.io for the \
                     newest version number; nothing about you or your boards is \
                     sent.",
                );
                ui.add_space(2.0);
                ui.weak("You can change this, or check now, in Help > Check for Updates…");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if crate::theme::primary(ui, true, "Check weekly").clicked() {
                        answer = Some(Cadence::Weekly);
                    }
                    if ui.button("Don't check").clicked() {
                        answer = Some(Cadence::Off);
                    }
                });
            });
        if let Some(c) = answer {
            self.updates.ask_now = false;
            self.config.update_cadence = c.code();
            self.config.update_asked = true;
            // The week starts now: the first check is a week away.
            self.config.update_last_check = update::now_secs();
            self.save_config();
        }
    }

    /// Help → Check for Updates…: the setting, the check and what it found.
    pub(super) fn update_window(&mut self, ctx: &egui::Context) {
        if !self.updates.show {
            return;
        }
        let mut open = true;
        let mut check = false;
        let mut cadence = Cadence::from_code(self.config.update_cadence);
        let mut skip = None;
        let mut page = None;
        let mut install = false;
        let mut restart = false;
        let busy = self.busy_for_updates();
        egui::Window::new("Check for Updates")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                let width = 480.0f32.min(ctx.content_rect().width() - 60.0);
                ui.set_min_width(width);
                ui.set_max_width(width);
                let u = &self.updates;
                ui.label(format!("This is NightCarrier {}.", update::VERSION));
                ui.horizontal(|ui| {
                    ui.label("Check by itself:");
                    egui::ComboBox::from_id_salt("update_cadence")
                        .selected_text(cadence.label())
                        .show_ui(ui, |ui| {
                            for c in Cadence::ALL {
                                ui.selectable_value(&mut cadence, c, c.label());
                            }
                        });
                });
                let last = update::ago(self.config.update_last_check, update::now_secs());
                ui.weak(format!(
                    "Last checked: {last}. It asks GitHub and itch.io for the newest \
                     version number; nothing about you or your boards is sent."
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!u.checking(), egui::Button::new("Check Now"))
                        .clicked()
                    {
                        check = true;
                    }
                    if u.checking() {
                        ui.spinner();
                        ui.label("Checking…");
                    }
                });
                ui.add_space(6.0);
                match &u.found {
                    None => {}
                    Some(Err(why)) => {
                        ui.label(format!("The check didn't work: {why}."));
                        ui.weak("Check your connection and try again.");
                    }
                    Some(Ok(f)) if !update::is_newer(&f.version, update::VERSION) => {
                        ui.label(format!(
                            "You have the newest version ({}).",
                            update::VERSION
                        ));
                    }
                    Some(Ok(f)) => {
                        ui.label(crate::theme::heading(format!(
                            "NightCarrier {} is out.",
                            f.version
                        )));
                        if let Some(r) = &f.release
                            && !r.notes.trim().is_empty()
                        {
                            egui::ScrollArea::vertical()
                                .max_height(220.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(update::notes_text(&r.notes));
                                });
                        }
                        ui.add_space(6.0);
                        let can_install =
                            matches!(u.kind, InstallKind::Package(_)) && f.release.is_some();
                        if can_install {
                            install_actions(ui, u, f, busy, &mut install, &mut restart, &mut skip);
                        } else {
                            ui.label(u.kind.how());
                            ui.horizontal(|ui| {
                                let (label, url) = match u.kind {
                                    InstallKind::Itch => ("Open itch.io Page", update::ITCH_PAGE),
                                    _ => ("Open Download Page", update::RELEASES_PAGE),
                                };
                                if crate::theme::primary(ui, true, label).clicked() {
                                    page = Some(url);
                                }
                                skip_button(ui, f, &mut skip);
                            });
                        }
                    }
                }
            });
        if cadence.code() != self.config.update_cadence {
            self.config.update_cadence = cadence.code();
            self.save_config();
        }
        if let Some(url) = page {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        if let Some(v) = skip {
            self.config.update_skip = v;
            self.save_config();
            open = false;
        }
        if !open {
            self.updates.show = false;
        }
        if check {
            self.start_update_check(ctx, false);
        }
        if install {
            self.start_update_install(ctx);
        }
        if restart {
            self.updates.restart = true;
            if !cfg!(test)
                && let Ok(mut q) = install::ON_QUIT.lock()
                && let Some((_, r)) = q.as_mut()
            {
                *r = true;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn skip_button(ui: &mut egui::Ui, f: &Found, skip: &mut Option<String>) {
    if ui
        .button("Skip This Version")
        .on_hover_text("Don't offer this version when checking by itself")
        .clicked()
    {
        *skip = Some(f.version.clone());
    }
}

/// Under a new version, for a copy that can replace itself: Download and
/// Install, its progress, then Restart Now. Both buttons wait for the call
/// or transfer to end.
fn install_actions(
    ui: &mut egui::Ui,
    u: &Updates,
    f: &Found,
    busy: bool,
    install: &mut bool,
    restart: &mut bool,
    skip: &mut Option<String>,
) {
    const AFTER: &str = "After the call or transfer";
    if let Some((p, _)) = &u.job {
        let (got, total) = (
            p.got.load(std::sync::atomic::Ordering::Relaxed),
            p.total.load(std::sync::atomic::Ordering::Relaxed),
        );
        let text = if p.checking() {
            "Checking its signature and unpacking…".to_string()
        } else if total > 0 {
            format!(
                "Downloading… {:.1} of {:.1} MB",
                got as f64 / 1e6,
                total as f64 / 1e6
            )
        } else {
            format!("Downloading… {:.1} MB", got as f64 / 1e6)
        };
        ui.weak(text);
        let frac = if total > 0 {
            got as f32 / total as f32
        } else {
            0.0
        };
        ui.add(egui::ProgressBar::new(frac).animate(p.checking()));
        return;
    }
    match &u.staged {
        Some(Ok(s)) => {
            ui.label(format!(
                "NightCarrier {} is ready. It takes this copy's place when NightCarrier quits.",
                s.version
            ));
            ui.horizontal(|ui| {
                if crate::theme::primary(ui, !busy, "Restart Now")
                    .on_disabled_hover_text(AFTER)
                    .on_hover_text("Quit, put the new version in place and start it")
                    .clicked()
                {
                    *restart = true;
                }
            });
            return;
        }
        Some(Err(why)) => {
            ui.label(format!("The update didn't download: {why}."));
        }
        None => {
            ui.label(u.kind.how());
        }
    }
    ui.horizontal(|ui| {
        if crate::theme::primary(ui, !busy, "Download and Install")
            .on_disabled_hover_text(AFTER)
            .clicked()
        {
            *install = true;
        }
        skip_button(ui, f, skip);
    });
}
