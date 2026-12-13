//! The update checker's windows and background check (SET-15): Help →
//! Check for Updates…, the one-time question on the first run, and the
//! check at start-up. The logic is in `crate::update`.
//!
//! Nothing here interrupts a call: the first-run question and an
//! automatic check's news wait until no call or transfer is running.

use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui;

use super::App;
use crate::update::{self, Cadence, Found, InstallKind};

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
}

impl Updates {
    pub(super) fn new() -> Self {
        let kind = std::env::current_exe()
            .map(|exe| {
                let exe = exe.canonicalize().unwrap_or(exe);
                update::detect(&exe, std::env::var_os("FLATPAK_ID").is_some())
            })
            .unwrap_or(InstallKind::Download);
        Updates {
            ask_now: false,
            show: false,
            offer_waiting: false,
            kind,
            checking: None,
            found: None,
            github_url: update::github_url(),
            itch_url: update::itch_url(),
        }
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
    /// It waits while a call or transfer is running.
    pub(super) fn update_question(&mut self, ctx: &egui::Context) {
        if !self.updates.ask_now || self.busy_for_updates() {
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
                        ui.label(u.kind.how());
                        ui.horizontal(|ui| {
                            let (label, url) = match u.kind {
                                InstallKind::Itch => ("Open itch.io Page", update::ITCH_PAGE),
                                _ => ("Open Download Page", update::RELEASES_PAGE),
                            };
                            if crate::theme::primary(ui, true, label).clicked() {
                                page = Some(url);
                            }
                            if ui
                                .button("Skip This Version")
                                .on_hover_text("Don't offer this version when checking by itself")
                                .clicked()
                            {
                                skip = Some(f.version.clone());
                            }
                        });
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
    }
}
