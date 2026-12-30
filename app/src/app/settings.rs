//! Settings window: everything in `config.json` apart from the address book.
//!
//! Changes apply at once and are saved straight away, like the menu
//! toggles. Font files are checked before they are accepted.

use nightcarrier_book::FontChoice;

use super::*;

/// Paste pacing limits offered in the window (milliseconds).
const MAX_CHAR_DELAY: u32 = 200;
const MAX_LINE_DELAY: u32 = 3000;

impl App {
    pub(super) fn settings(&mut self, ctx: &egui::Context) {
        let mut open = self.windows.show_settings;
        let mut changed = false;
        let mut pick_font = None;
        let mut pick_dir = false;
        let mut pick_log_dir = false;
        let mut pick_program = None;
        egui::Window::new("Settings")
            .open(&mut open)
            .min_width(480.0)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                // As tall as the window allows, with a scroll bar that
                // shows there's more below (egui's floating one only
                // appears on hover).
                let tall = (ctx.content_rect().height() - 120.0).max(200.0);
                ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                egui::ScrollArea::vertical()
                    .max_height(tall)
                    .min_scrolled_height(tall)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        section(ui, "Display", |ui| changed |= self.display_settings(ui));
                        section(ui, "Sound", |ui| changed |= self.sound_settings(ui));
                        section(ui, "Calls", |ui| changed |= self.call_settings(ui));
                        section(ui, "Machine", |ui| {
                            pick_font = self.machine_settings(ui, &mut changed)
                        });
                        section(ui, "Transfers", |ui| {
                            changed |= self.transfer_settings(ui, &mut pick_dir);
                            pick_program = self.open_with_settings(ui, &mut changed);
                        });
                        section(ui, "Paste to BBS", |ui| changed |= self.paste_settings(ui));
                        section(ui, "Macros", |ui| {
                            changed |= super::login::macro_settings(ui, &mut self.config.macros)
                        });
                        section(ui, "Notifications", |ui| {
                            changed |= self.notify_settings(ui)
                        });
                        section(ui, "Session logs", |ui| {
                            changed |= self.log_settings(ui, &mut pick_log_dir)
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui
                                .button("Reset to defaults")
                                .on_hover_text("Keeps the address book and keyboard choices")
                                .clicked()
                            {
                                self.reset_settings();
                                changed = true;
                            }
                            ui.weak("Changes are saved immediately.");
                        });
                    });
            });
        if changed {
            self.save_config();
        }
        if let Some(id) = pick_font {
            self.open_dialog(ctx, Purpose::PickFont(id));
        }
        if pick_dir {
            self.open_dialog(ctx, Purpose::PickDownloadDir);
        }
        if pick_log_dir {
            self.open_dialog(ctx, Purpose::PickLogDir);
        }
        if let Some(group) = pick_program {
            self.open_dialog(ctx, Purpose::PickProgram(group));
        }
        self.windows.show_settings = open;
        if !open {
            self.open_with.look_again(); // one may be installed by next time
            self.settings_machine = None; // next time, start at the current one
        }
    }

    /// Beeps and how loud they are (TERM-28).
    fn sound_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.label("Volume");
        ui.horizontal(|ui| {
            let slider =
                ui.add(egui::Slider::new(&mut self.config.sound_volume, 0..=100).show_value(false));
            let slider = crate::theme::named(slider, "Sound volume");
            if slider.changed() {
                self.audio.set_volume(self.config.sound_volume);
            }
            ui.label(format!("{}%", self.config.sound_volume));
            // Saved when a drag ends, not at each step of it.
            changed |= slider.drag_stopped() || (slider.changed() && !slider.dragged());
            if ui
                .button("Test")
                .on_hover_text("Play the beep at this volume")
                .clicked()
                && !self.audio.playing(Channel::Bell)
            {
                self.audio.play(Channel::Bell, nightcarrier_sound::bell());
            }
        });
        ui.end_row();
        ui.label("Bell");
        let off = self.config.bell == "off";
        changed |= ui
            .add_enabled(
                !off,
                egui::Checkbox::new(&mut self.config.bell_sound, "Beep when the board rings it"),
            )
            .on_disabled_hover_text("The bell is off, under Display")
            .changed();
        ui.end_row();
        ui.label("Music");
        let music = ui
            .checkbox(&mut self.config.ansi_music, "Play the tunes boards send")
            .on_hover_text("ANSI music, from some PC boards and their games");
        if music.changed() {
            changed = true;
            if !self.config.ansi_music {
                self.stop_music();
            }
        }
        ui.end_row();
        ui.label("Modem");
        let modem = ui
            .checkbox(&mut self.config.modem_sounds, "Sound like a modem")
            .on_hover_text("A dial tone, ringing and a handshake while connecting");
        if modem.changed() {
            changed = true;
            if !self.config.modem_sounds {
                self.stop_modem();
            }
        }
        ui.end_row();
        if let Some(why) = self.audio.problem() {
            ui.label("");
            ui.weak(format!("No sound just now: {why}."));
            ui.end_row();
        }
        changed
    }

    fn display_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.label("Theme");
        ui.horizontal(|ui| {
            for (value, label) in [("system", "System"), ("dark", "Dark"), ("light", "Light")] {
                changed |= ui
                    .radio_value(&mut self.config.theme, value.to_string(), label)
                    .changed();
            }
        });
        ui.end_row();
        ui.label("Text size");
        ui.horizontal(|ui| {
            for (value, label) in crate::theme::TEXT_SIZES {
                changed |= ui
                    .radio_value(&mut self.config.text_size, value, label)
                    .on_hover_text("Menus and windows; the terminal has its own Scale")
                    .changed();
            }
        });
        ui.end_row();
        ui.label("Screen");
        let g = self.machine.geometry();
        if ui
            .checkbox(
                &mut self.config.fixed_screen,
                format!("Fixed {}×{} screen (no scrollback)", g.cols, g.rows),
            )
            .changed()
        {
            self.rerender_active();
            changed = true;
        }
        ui.end_row();
        ui.label("CRT look");
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut self.config.crt_scanlines, "Scanlines")
                .on_hover_text("Dark lines between pixel rows (at 2× and up)")
                .changed();
            changed |= ui
                .checkbox(&mut self.config.crt_glow, "Glow")
                .on_hover_text("A soft phosphor halo around text")
                .changed();
            changed |= ui
                .checkbox(&mut self.config.crt_vignette, "Darker edges")
                .on_hover_text("The picture darkens towards the corners, like a curved tube")
                .changed();
        });
        ui.end_row();
        ui.label("Modem speed");
        let speed = egui::ComboBox::from_id_salt("baud")
            .selected_text(baud_label(self.config.baud))
            .show_ui(ui, |ui| {
                for b in [0u32, 300, 1200, 2400, 9600, 19200] {
                    changed |= ui
                        .selectable_value(&mut self.config.baud, b, baud_label(b))
                        .changed();
                }
            })
            .response;
        crate::theme::named(speed, "Modem speed")
            .on_hover_text("Show incoming text at a modem's speed, for the original feel");
        ui.end_row();
        ui.label("Cursor");
        changed |= ui
            .checkbox(&mut self.config.cursor_blink, "Blinking")
            .changed();
        ui.end_row();
        ui.label("Bell");
        ui.horizontal(|ui| {
            for (value, label, tip) in [
                (
                    "flash",
                    "Flash the screen",
                    "When the board rings the bell, the screen flashes (with reduced \
                     motion, a bell shows in the status bar); in the background, \
                     the taskbar asks for attention",
                ),
                ("off", "Off", "Ignore the bell"),
            ] {
                changed |= ui
                    .radio_value(&mut self.config.bell, value.to_string(), label)
                    .on_hover_text(tip)
                    .changed();
            }
        });
        ui.end_row();
        ui.label("Motion");
        ui.horizontal(|ui| {
            for (value, label, tip) in [
                (
                    "system",
                    "Follow desktop",
                    "Keep things still when your desktop asks for reduced motion",
                ),
                (
                    "reduce",
                    "Reduce",
                    "Flashing text and the cursor stay steady, the bell shows a \
                     symbol in the status bar instead of flashing the screen, and \
                     windows don't animate",
                ),
                ("full", "Full", "Flashing, blinking and animations as usual"),
            ] {
                changed |= ui
                    .radio_value(&mut self.config.motion, value.to_string(), label)
                    .on_hover_text(tip)
                    .changed();
            }
        });
        ui.end_row();
        ui.label("");
        if ui
            .button("Reset appearance")
            .on_hover_text(
                "Theme, text size, scales, CRT look, modem speed, cursor, bell and motion. \
                 Keeps the address book, folders, transfers, macros and fonts.",
            )
            .clicked()
        {
            reset_appearance(&mut self.config);
            changed = true;
        }
        ui.end_row();
        changed
    }

    fn notify_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.label("Downloads");
        changed |= ui
            .checkbox(
                &mut self.config.notify_downloads,
                "Notify when a download finishes",
            )
            .on_hover_text("Only while NightCarrier is in the background")
            .changed();
        ui.end_row();
        ui.label("Words");
        let words = ui.add(
            egui::TextEdit::singleline(&mut self.config.notify_words)
                .hint_text("your name, page, chat")
                .desired_width(280.0),
        );
        changed |= crate::theme::named(words, "Notify on words")
            .on_hover_text(
                "Notify when a board sends any of these (separate them with commas; \
                 case doesn't matter). Only while NightCarrier is in the background.",
            )
            .changed();
        ui.end_row();
        changed
    }

    fn log_settings(&mut self, ui: &mut egui::Ui, pick_dir: &mut bool) -> bool {
        let mut changed = false;
        ui.label("Logging");
        changed |= ui
            .checkbox(
                &mut self.config.log_sessions,
                "Save everything each board sends to a file",
            )
            .on_hover_text(
                "One file per session, named after the board and the time (UTC). \
                 Replay it with Buffer > Load… and Replay.",
            )
            .changed();
        ui.end_row();
        ui.label("Log folder");
        ui.horizontal(|ui| {
            let dir = self.log_dir();
            ui.label(short_path(&dir, 40))
                .on_hover_text(dir.display().to_string());
            if ui.button("Choose…").clicked() {
                *pick_dir = true;
            }
            if ui.button("Open").clicked() {
                self.open_folder(&dir);
            }
            if self.config.log_dir.is_some() && ui.button("Use default").clicked() {
                self.config.log_dir = None;
                changed = true;
            }
        });
        ui.end_row();
        changed
    }

    pub(super) fn choose_log_dir(&mut self, path: &std::path::Path) {
        self.config.log_dir = Some(path.to_path_buf());
        self.save_config();
        self.status = format!("Session logs will be saved in {}", path.display());
    }

    /// The machine whose settings are shown: the one in use, unless
    /// another was picked.
    fn shown_machine(&self) -> &'static str {
        self.settings_machine
            .unwrap_or_else(|| machines::resolve(&self.machine_id))
    }

    /// One machine's scale, keyboard map and font, with a menu to pick the
    /// machine. Returns the machine whose "Choose…" font was clicked.
    fn machine_settings(&mut self, ui: &mut egui::Ui, changed: &mut bool) -> Option<&'static str> {
        let id = self.shown_machine();
        ui.label("Settings for");
        let pick = egui::ComboBox::from_id_salt("settings-machine")
            .selected_text(machines::display_name(id))
            .width(260.0)
            .show_ui(ui, |ui| {
                for &(m, name) in machines::AVAILABLE {
                    let label = if m == machines::resolve(&self.machine_id) {
                        format!("{name} (in use)")
                    } else {
                        name.to_string()
                    };
                    if ui.selectable_label(m == id, label).clicked() {
                        self.settings_machine = Some(m);
                    }
                }
            });
        crate::theme::named(pick.response, "Settings for");
        ui.end_row();
        let id = self.shown_machine();

        ui.label("Scale");
        ui.horizontal(|ui| {
            let mut scale = self.config.scale_for(id);
            for s in [1u8, 2, 3, 4, 5, 8] {
                if ui.radio_value(&mut scale, s, format!("{s}×")).clicked() {
                    self.config.set_scale(id, s);
                    *changed = true;
                }
            }
        });
        ui.end_row();

        ui.label("Keyboard");
        let maps = machines::new_machine(id).keymaps();
        if maps.len() > 1 {
            ui.horizontal(|ui| {
                let mut current = self.config.keymaps.get(id).copied().unwrap_or(0);
                for (i, map) in maps.iter().enumerate() {
                    if ui.radio_value(&mut current, i, *map).clicked() {
                        self.config.keymaps.insert(id.to_string(), i);
                        if id == self.machine_id {
                            self.machine.set_keymap(i);
                        }
                        *changed = true;
                    }
                }
            });
        } else {
            ui.weak("One layout (see Help > Keyboard)");
        }
        ui.end_row();

        self.font_row(ui, id, changed)
    }

    /// Radio buttons for the current machine's keymaps (also in the
    /// Terminal menu). Returns whether the choice changed.
    pub(super) fn keymap_radios(&mut self, ui: &mut egui::Ui) -> bool {
        let maps = self.machine.keymaps();
        let mut current = self
            .config
            .keymaps
            .get(&self.machine_id)
            .copied()
            .unwrap_or(0);
        let mut changed = false;
        for (i, name) in maps.iter().enumerate() {
            if ui.radio_value(&mut current, i, *name).clicked() {
                self.machine.set_keymap(i);
                self.config.keymaps.insert(self.machine_id.clone(), i);
                changed = true;
            }
        }
        changed
    }

    /// Machine `id`'s font choice (both PETs share one). Returns `id` if its
    /// "Choose…" was clicked.
    fn font_row(
        &mut self,
        ui: &mut egui::Ui,
        id: &'static str,
        changed: &mut bool,
    ) -> Option<&'static str> {
        let mut pick = None;
        if let Some(name) = machines::builtin_only(id) {
            ui.label("Font");
            ui.weak(format!("{} uses its {name}", machines::display_name(id)));
            ui.end_row();
            return None;
        }
        // Both PETs share one font setting.
        let owner = machines::font_owner(id);
        let shared = (owner != id).then(|| machines::display_name(owner));
        let id = owner;
        {
            let info = self.font_info_for(id);
            ui.label(capitalise(info.kind));
            ui.vertical(|ui| {
                if let Some(name) = shared {
                    ui.weak(format!("Shared with {name}"));
                }
                let choice = self.config.font_choice(id);
                let custom = matches!(choice, FontChoice::File(_));
                let auto = choice == FontChoice::Auto;
                let builtin = choice == FontChoice::Builtin;
                ui.horizontal(|ui| {
                    if ui
                        .radio(auto, "Find automatically")
                        .on_hover_text(search_list(id))
                        .clicked()
                        && !auto
                    {
                        self.use_font_search(id);
                        *changed = true;
                    }
                    if machines::builtin_font(id).is_some()
                        && ui
                            .radio(builtin, "Built-in")
                            .on_hover_text("NightCarrier's own font; no ROM or font file needed")
                            .clicked()
                        && !builtin
                    {
                        self.use_builtin_font(id);
                        *changed = true;
                    }
                    if ui.radio(custom, "Specific file").clicked() && !custom {
                        pick = Some(id);
                    }
                    if ui
                        .add_enabled(self.dialog.is_none(), egui::Button::new("Choose…"))
                        .clicked()
                    {
                        pick = Some(id);
                    }
                });
                match (&info.path, info.builtin) {
                    (Some(path), _) => {
                        ui.horizontal(|ui| {
                            ui.label("Using");
                            ui.monospace(path.display().to_string());
                        });
                    }
                    (None, Some(name)) => {
                        let why = if builtin { "" } else { " (no font file found)" };
                        ui.weak(format!("Using the built-in font: {name}{why}"));
                    }
                    (None, None) => {
                        ui.colored_label(ui.visuals().warn_fg_color, missing_font_help(id));
                    }
                }
                if let Some(why) = &info.problem {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("Can't use the chosen file: {why}"),
                    );
                }
                if let Some(e) = self.font_errors.get(id) {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
            ui.end_row();
        }
        pick
    }

    /// The font machine `id` would use (cached for machines not loaded).
    fn font_info_for(&mut self, id: &'static str) -> machines::FontInfo {
        if id == self.machine_id {
            return self.font_info.clone();
        }
        let choice = self.config.font_choice(id);
        self.font_cache
            .entry(id.to_string())
            .or_insert_with(|| machines::load_font(id, choice))
            .clone()
    }

    /// How long a call may take to get through (CONN-11).
    fn call_settings(&mut self, ui: &mut egui::Ui) -> bool {
        ui.label("Give up after");
        let field = ui.add(
            egui::DragValue::new(&mut self.config.connect_timeout)
                .range(nightcarrier_book::CONNECT_TIMEOUT_RANGE)
                .suffix(" seconds"),
        );
        let changed = crate::theme::named(field, "Give up after")
            .on_hover_text(
                "How long to wait for a board to answer before saying it didn't. \
                 Raise it for boards on slow or distant links.",
            )
            .changed();
        ui.end_row();
        changed
    }

    fn transfer_settings(&mut self, ui: &mut egui::Ui, pick_dir: &mut bool) -> bool {
        let mut changed = false;
        ui.label("Zmodem");
        changed |= ui
            .checkbox(
                &mut self.config.zmodem_auto,
                "Start automatically when the BBS sends or asks for a file",
            )
            .changed();
        ui.end_row();
        ui.label("Kermit");
        changed |= ui
            .checkbox(
                &mut self.config.kermit_auto,
                "Start downloads automatically",
            )
            .on_hover_text(
                "When the board starts sending with Kermit, receive the files \
                 straight into the download folder",
            )
            .changed();
        ui.end_row();
        ui.label("Download folder");
        ui.horizontal(|ui| {
            let dir = self.download_dir();
            ui.label(short_path(&dir, 40)).on_hover_text(format!(
                "Zmodem, Ymodem, Kermit and Multi-Punter downloads are saved here, \
                 never overwriting a file:\n{}",
                dir.display()
            ));
            if ui.button("Choose…").clicked() {
                *pick_dir = true;
            }
            if ui.button("Open").clicked() {
                self.open_folder(&dir);
            }
            if self.config.download_dir.is_some() && ui.button("Use Downloads").clicked() {
                self.config.download_dir = None;
                changed = true;
            }
        });
        ui.end_row();
        ui.label("Xmodem / Punter");
        let changed_rx = ui
            .vertical(|ui| {
                let a = ui
                    .checkbox(
                        &mut self.config.prompt_after_receive,
                        "Ask where to save after a download",
                    )
                    .changed();
                let b = ui
                    .checkbox(
                        &mut self.config.strip_xmodem_padding,
                        "Strip XMODEM $1A padding",
                    )
                    .changed();
                let c = ui
                    .checkbox(
                        &mut self.config.multi_punter_auto,
                        "Start Multi-Punter downloads automatically (C64)",
                    )
                    .on_hover_text(
                        "When a C64 board offers a batch, receive it straight into the \
                         download folder",
                    )
                    .changed();
                a || b || c
            })
            .inner;
        ui.end_row();
        changed || changed_rx
    }

    pub(super) fn choose_download_dir(&mut self, path: &std::path::Path) {
        self.config.download_dir = Some(path.to_path_buf());
        self.save_config();
        self.status = format!("Downloads will be saved in {}", path.display());
    }

    fn paste_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.label("Per character");
        changed |= delay(
            ui,
            &mut self.config.paste_char_delay_ms,
            MAX_CHAR_DELAY,
            "Paste delay per character",
        );
        ui.end_row();
        ui.label("After each RETURN");
        changed |= delay(
            ui,
            &mut self.config.paste_line_delay_ms,
            MAX_LINE_DELAY,
            "Paste delay after each RETURN",
        );
        ui.end_row();
        changed
    }

    fn reset_settings(&mut self) {
        let d = Config::default();
        let fixed_changed = self.config.fixed_screen != d.fixed_screen;
        self.config.scale = d.scale;
        self.config.scales = d.scales;
        self.config.fixed_screen = d.fixed_screen;
        self.config.prompt_after_receive = d.prompt_after_receive;
        self.config.strip_xmodem_padding = d.strip_xmodem_padding;
        self.config.zmodem_auto = d.zmodem_auto;
        self.config.multi_punter_auto = d.multi_punter_auto;
        self.config.kermit_auto = d.kermit_auto;
        self.config.download_dir = d.download_dir;
        self.config.connect_timeout = d.connect_timeout;
        self.config.paste_char_delay_ms = d.paste_char_delay_ms;
        self.config.paste_line_delay_ms = d.paste_line_delay_ms;
        self.config.theme = d.theme;
        self.config.text_size = d.text_size;
        self.config.cursor_blink = d.cursor_blink;
        self.config.baud = d.baud;
        self.config.crt_scanlines = d.crt_scanlines;
        self.config.crt_glow = d.crt_glow;
        self.config.crt_vignette = d.crt_vignette;
        self.config.bell = d.bell;
        self.config.motion = d.motion;
        self.config.bell_sound = d.bell_sound;
        self.config.ansi_music = d.ansi_music;
        self.config.modem_sounds = d.modem_sounds;
        self.config.sound_volume = d.sound_volume;
        self.audio.set_volume(d.sound_volume);
        self.config.log_sessions = d.log_sessions;
        self.config.log_dir = d.log_dir;
        self.config.open_with = d.open_with;
        self.open_with.look_again();
        self.config.notify_downloads = d.notify_downloads;
        for &(id, _) in machines::AVAILABLE {
            if self.config.font_choice(id) != FontChoice::Auto {
                self.use_font_search(id);
            }
        }
        if fixed_changed {
            self.rerender_active();
        }
    }

    /// Go back to searching for machine `id`'s font.
    pub(super) fn use_font_search(&mut self, id: &'static str) {
        self.config.set_font_path(id, None);
        self.font_errors.remove(id);
        self.save_config();
        self.reload_font(id);
    }

    /// Use machine `id`'s built-in font.
    pub(super) fn use_builtin_font(&mut self, id: &'static str) {
        self.config.set_builtin_font(id);
        self.font_errors.remove(id);
        self.save_config();
        self.reload_font(id);
    }

    /// Use the font file chosen in the file dialog, if it is a valid one.
    pub(super) fn choose_font(&mut self, id: &'static str, path: &std::path::Path) {
        match machines::check_font(id, path) {
            Ok(()) => {
                self.config.set_font_path(id, Some(path.to_path_buf()));
                self.font_errors.remove(id);
                self.save_config();
                self.reload_font(id);
                self.status = format!("{}: {}", machines::display_name(id), path.display());
            }
            Err(e) => {
                self.status = format!("Font not changed: {e}");
                self.font_errors.insert(id.to_string(), e);
            }
        }
    }

    /// Reload machine `id`'s font after its setting changed.
    /// Machines sharing the font (both PETs) are reloaded too.
    pub(super) fn reload_font(&mut self, id: &str) {
        let owner = machines::font_owner(id);
        for &(m, _) in machines::AVAILABLE {
            if machines::font_owner(m) != owner {
                continue;
            }
            self.font_cache.remove(m);
            let prefix = format!("{m}|");
            self.textures.retain(|k, _| !k.starts_with(&prefix));
            if m == self.machine_id {
                let info = machines::load_font(m, self.config.font_choice(m));
                self.machine.set_font(info.font.clone());
                self.font_info = info;
            }
        }
    }
}

/// "Off" or "2400 baud".
fn baud_label(baud: u32) -> String {
    if baud == 0 {
        "Off (as fast as it arrives)".into()
    } else {
        format!("{baud} baud")
    }
}

/// A millisecond delay field. Returns whether the value changed.
fn delay(ui: &mut egui::Ui, value: &mut u32, max: u32, name: &str) -> bool {
    let field = ui.add(
        egui::DragValue::new(value)
            .range(0..=max)
            .suffix(" ms")
            .speed(1.0),
    );
    crate::theme::named(field, name).changed()
}

fn search_list(id: &str) -> String {
    let mut s = String::from("Looks in, in order:");
    for p in machines::font_search_paths(id) {
        s.push_str("\n  ");
        s.push_str(&p.display().to_string());
    }
    s
}

fn missing_font_help(_id: &str) -> &'static str {
    // Every machine has a built-in font, so this shows only if that fails.
    "No font found, so text is drawn with approximate characters."
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Put the look back to how it starts, leaving data and workflow choices
/// alone.
/// `path` as at most about `max` characters: its last folders after "…",
/// so a deep folder doesn't make Settings wider than the screen (SET-14).
fn short_path(path: &std::path::Path, max: usize) -> String {
    let full = path.display().to_string();
    if full.chars().count() <= max {
        return full;
    }
    let sep = std::path::MAIN_SEPARATOR;
    let mut tail = String::new();
    for part in path.iter().rev() {
        let part = part.to_string_lossy();
        let next = if tail.is_empty() {
            part.into_owned()
        } else {
            format!("{part}{sep}{tail}")
        };
        if !tail.is_empty() && next.chars().count() + 2 > max {
            break;
        }
        tail = next;
    }
    // One folder that is itself too long: keep its end.
    let n = tail.chars().count();
    if n + 2 > max {
        tail = tail.chars().skip(n + 2 - max).collect();
    }
    format!("…{sep}{tail}")
}

fn reset_appearance(config: &mut Config) {
    let d = Config::default();
    config.theme = d.theme;
    config.text_size = d.text_size;
    config.scale = d.scale;
    config.scales = d.scales;
    config.crt_scanlines = d.crt_scanlines;
    config.crt_glow = d.crt_glow;
    config.crt_vignette = d.crt_vignette;
    config.baud = d.baud;
    config.cursor_blink = d.cursor_blink;
    config.bell = d.bell;
    config.motion = d.motion;
}

/// A titled settings section: heading, rule, and a two-column grid whose
/// label column lines up across sections.
fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).strong().size(15.0));
    ui.separator();
    egui::Grid::new(("settings", title))
        .num_columns(2)
        .min_col_width(150.0)
        .spacing([16.0, 8.0])
        .show(ui, add);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn long_paths_are_shortened_to_their_last_folders() {
        let p = |s: &str| short_path(std::path::Path::new(s), 40);
        assert_eq!(p("/home/me/Downloads"), "/home/me/Downloads");
        assert_eq!(
            p("/var/folders/x8/abcdefghijklmnop/T/nc-test/downloads/c64"),
            "…/T/nc-test/downloads/c64"
        );
        let one = p(&format!("/{}", "x".repeat(60)));
        assert_eq!(one.chars().count(), 40);
        assert!(one.starts_with("…/xxx"));
    }

    #[test]
    fn reset_appearance_keeps_data_and_workflow() {
        let mut c = Config {
            theme: "light".into(),
            text_size: 130,
            scale: 5,
            crt_glow: true,
            baud: 1200,
            cursor_blink: false,
            bell: "off".into(),
            download_dir: Some(PathBuf::from("/somewhere")),
            log_sessions: true,
            fixed_screen: true,
            ..Config::default()
        };
        c.scales.insert("ansi".into(), 3);
        c.macros = vec!["hello".into()];
        let book = c.address_book.clone();
        reset_appearance(&mut c);
        let d = Config::default();
        assert_eq!(
            (c.theme.as_str(), c.text_size, c.scale),
            (d.theme.as_str(), 100, d.scale)
        );
        assert!(c.scales.is_empty() && !c.crt_glow && c.baud == 0);
        assert_eq!(
            (c.cursor_blink, c.bell.as_str()),
            (d.cursor_blink, d.bell.as_str())
        );
        // Untouched:
        assert_eq!(c.download_dir, Some(PathBuf::from("/somewhere")));
        assert!(c.log_sessions && c.fixed_screen);
        assert_eq!(c.macros, vec!["hello".to_string()]);
        assert_eq!(c.address_book, book);
    }
}
