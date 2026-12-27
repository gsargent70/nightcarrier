//! The menu bar, status bar, keyboard help and About window.

use super::*;

/// The manual, as published with the source.
pub(super) const MANUAL_URL: &str =
    "https://github.com/gsargent70/nightcarrier/blob/main/docs/manual.md";

impl App {
    pub(super) fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Terminal", |ui| {
                    if ui
                        .add(egui::Button::new("Address Book…").shortcut_text("Alt+D"))
                        .clicked()
                    {
                        self.windows.failure = None;
                        self.windows.show_book = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.config.address_book.is_empty(),
                            egui::Button::new("Dial queue…"),
                        )
                        .on_hover_text("Call several boards in turn until one answers")
                        .clicked()
                    {
                        self.open_dial_setup();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.session.is_some() || self.dial.is_some(),
                            egui::Button::new("Disconnect").shortcut_text("Alt+H"),
                        )
                        .clicked()
                    {
                        self.hang_up();
                        ui.close();
                    }
                    if ui
                        .add_enabled(self.last_entry.is_some(), egui::Button::new("Board notes…"))
                        .on_hover_text("Your notes on this board, to read and add to during a call")
                        .clicked()
                    {
                        self.windows.show_notes = true;
                        ui.close();
                    }
                    if ui
                        .add(
                            egui::Button::selectable(self.windows.mail.is_some(), "Offline Mail")
                                .shortcut_text("Alt+O"),
                        )
                        .on_hover_text("Read the QWK mail packets you've downloaded")
                        .clicked()
                    {
                        self.toggle_mail();
                        ui.close();
                    }
                    if self.machine.keymaps().len() > 1 {
                        ui.separator();
                        ui.label(format!("Keyboard ({})", self.machine.name()));
                        if self.keymap_radios(ui) {
                            self.save_config();
                        }
                    }
                    ui.separator();
                    if ui
                        .add_enabled(self.dialog.is_none(), egui::Button::new("Open art file…"))
                        .on_hover_text("Show a .seq, .ans or .vdt file, with its SAUCE details")
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::OpenArt);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Settings…").clicked() {
                        self.windows.show_settings = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Edit", |ui| {
                    if ui
                        .add_enabled(
                            self.can_paste(),
                            egui::Button::new("Paste to BBS").shortcut_text("Alt+V"),
                        )
                        .clicked()
                    {
                        self.request_paste(ctx);
                        ui.close();
                    }
                    if ui
                        .add(egui::Button::new("Find…").shortcut_text("Alt+F"))
                        .clicked()
                    {
                        self.open_find();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.dialog.is_none(),
                            egui::Button::new("Save screen as PNG…"),
                        )
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::SavePng);
                        ui.close();
                    }
                    ui.separator();
                    let has = self.selection.is_some_and(|s| !s.is_empty());
                    let native = self.machine.native_format();
                    if let Some(a) = select::menu_items(ui, has, self.dialog.is_none(), native) {
                        self.selection_action(ctx, a);
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.weak(format!("Scale ({})", self.machine.name()));
                    let mut scale = self.config.scale_for(&self.machine_id);
                    for s in [1u8, 2, 3, 4, 5, 8] {
                        if ui.radio_value(&mut scale, s, format!("{s}×")).clicked() {
                            self.config.set_scale(&self.machine_id, s);
                            self.save_config();
                        }
                    }
                    ui.separator();
                    let g = self.machine.geometry();
                    if ui
                        .checkbox(
                            &mut self.config.fixed_screen,
                            format!("Fixed {}×{} screen", g.cols, g.rows),
                        )
                        .changed()
                    {
                        self.save_config();
                        self.rerender_active();
                    }
                    ui.separator();
                    let full = super::is_fullscreen(ctx);
                    if ui
                        .add(egui::Button::selectable(full, "Full screen").shortcut_text(
                            // As Windows' own programs list them (TERM-27).
                            if self.alt_enter { "F11, Alt+Enter" } else { "F11" },
                        ))
                        .clicked()
                    {
                        self.toggle_fullscreen(ctx);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Copy screen as text").clicked() {
                        let rows = self.screen.viewport_rows();
                        let text = self.machine.export(&rows, ExportFormat::Text);
                        ctx.copy_text(String::from_utf8_lossy(&text).into_owned());
                        self.status = "Screen copied as text.".into();
                        ui.close();
                    }
                    if ui
                        .add(egui::Button::new("Read Screen Aloud").shortcut_text("Alt+L"))
                        .on_hover_text("With a screen reader running: read the whole screen")
                        .clicked()
                    {
                        self.read_screen_aloud();
                        ui.close();
                    }
                    if ui
                        .add(
                            egui::Button::selectable(
                                self.windows.show_palette,
                                "Character Palette",
                            )
                            .shortcut_text("Alt+G"),
                        )
                        .on_hover_text(
                            "The machine's characters to click and send, with the key for each",
                        )
                        .clicked()
                    {
                        self.toggle_palette();
                        ui.close();
                    }
                    if ui
                        .add(
                            egui::Button::selectable(
                                self.windows.session_text.is_some(),
                                "Session Text",
                            )
                            .shortcut_text("Alt+E"),
                        )
                        .on_hover_text(
                            "The whole session as plain text in its own window, to select, copy or save",
                        )
                        .clicked()
                    {
                        self.toggle_session_text();
                        ui.close();
                    }
                });
                ui.menu_button("Transfer", |ui| {
                    let idle =
                        self.is_connected() && self.transfer.is_none() && self.dialog.is_none();
                    let item = |ui: &mut egui::Ui, enabled: bool, label: &str, keys: &str| {
                        ui.add_enabled(enabled, egui::Button::new(label).shortcut_text(keys))
                            .clicked()
                    };
                    if item(ui, idle, "Xmodem Receive", "Alt+R") {
                        self.start_receive(Kind::XmodemReceive);
                        ui.close();
                    }
                    let punter = self.machine.punter_transfers();
                    if punter && item(ui, idle, "Punter Receive", "Alt+P") {
                        self.start_receive(Kind::PunterReceive);
                        ui.close();
                    }
                    if punter && item(ui, idle, "Multi-Punter Receive", "Alt+M") {
                        self.start_receive(Kind::MultiPunterReceive);
                        ui.close();
                    }
                    if item(ui, idle, "Ymodem Receive", "Alt+B") {
                        self.start_receive(Kind::YmodemReceive);
                        ui.close();
                    }
                    if item(ui, idle, "Ymodem-G Receive", "") {
                        self.start_receive(Kind::YmodemGReceive);
                        ui.close();
                    }
                    if item(ui, idle, "Zmodem Receive", "Alt+Z") {
                        self.start_receive(Kind::ZmodemReceive);
                        ui.close();
                    }
                    if item(ui, idle, "Kermit Receive", "") {
                        self.start_receive(Kind::KermitReceive);
                        ui.close();
                    }
                    ui.separator();
                    if item(ui, idle, "Xmodem Send…", "Alt+S") {
                        self.choose_send_file(ctx, Kind::XmodemSend);
                        ui.close();
                    }
                    if item(ui, idle, "Xmodem-1k Send…", "Alt+K") {
                        self.choose_send_file(ctx, Kind::Xmodem1kSend);
                        ui.close();
                    }
                    if punter && item(ui, idle, "Punter Send…", "Alt+U") {
                        self.choose_send_file(ctx, Kind::PunterSend);
                        ui.close();
                    }
                    if punter && item(ui, idle, "Multi-Punter Send…", "Alt+N") {
                        self.choose_send_file(ctx, Kind::MultiPunterSend);
                        ui.close();
                    }
                    if item(ui, idle, "Ymodem Send…", "Alt+T") {
                        self.choose_send_file(ctx, Kind::YmodemSend);
                        ui.close();
                    }
                    if item(ui, idle, "Zmodem Send…", "Alt+Y") {
                        self.choose_send_file(ctx, Kind::ZmodemSend);
                        ui.close();
                    }
                    if item(ui, idle, "Kermit Send…", "") {
                        self.choose_send_file(ctx, Kind::KermitSend);
                        ui.close();
                    }
                    ui.separator();
                    if item(
                        ui,
                        self.transfer.is_some(),
                        "Cancel Transfer",
                        "Alt+X / Esc",
                    ) {
                        self.cancel_transfer();
                        ui.close();
                    }
                    ui.separator();
                    let can_save = self.received.is_some() && self.dialog.is_none();
                    if item(ui, can_save, "Save Received File…", "Alt+W") {
                        self.choose_save_received(ctx);
                        ui.close();
                    }
                    if ui
                        .button("Open Download Folder")
                        .on_hover_text(self.download_dir().display().to_string())
                        .clicked()
                    {
                        self.open_folder(&self.download_dir());
                        ui.close();
                    }
                    self.open_download_menu(ui);
                    let a = ui
                        .checkbox(
                            &mut self.config.prompt_after_receive,
                            "Prompt after receive",
                        )
                        .changed();
                    let b = ui
                        .checkbox(
                            &mut self.config.strip_xmodem_padding,
                            "Strip $1A padding from received files",
                        )
                        .changed();
                    if a || b {
                        self.save_config();
                    }
                });
                ui.menu_button("Buffer", |ui| {
                    if ui.button("Stash (copy session to buffer)").clicked() {
                        self.buffer = self.active.clone();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.buffer.is_empty(),
                            egui::Button::new("Replay (simulated)"),
                        )
                        .clicked()
                    {
                        self.start_replay();
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add_enabled(self.dialog.is_none(), egui::Button::new("Load…"))
                        .on_hover_text(format!(
                            "Load a {} into the buffer",
                            self.machine.native_format().file_kind
                        ))
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::LoadBuffer);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.buffer.is_empty() && self.dialog.is_none(),
                            egui::Button::new("Save…"),
                        )
                        .on_hover_text(format!(
                            "Save the buffer as a {}",
                            self.machine.native_format().file_kind
                        ))
                        .clicked()
                    {
                        self.open_dialog(ctx, Purpose::SaveBuffer);
                        ui.close();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui
                        .button("Manual")
                        .on_hover_text("The full manual, on GitHub (opens in your browser)")
                        .clicked()
                    {
                        ctx.open_url(egui::OpenUrl::new_tab(MANUAL_URL));
                        ui.close();
                    }
                    if ui
                        .button(format!("Keyboard: {}", self.machine.name()))
                        .clicked()
                    {
                        self.windows.show_keys = true;
                        ui.close();
                    }
                    if ui
                        .button("Check for Updates…")
                        .on_hover_text("Ask GitHub and itch.io for the newest version")
                        .clicked()
                    {
                        self.open_updates(ctx);
                        ui.close();
                    }
                    if ui.button("About NightCarrier").clicked() {
                        self.windows.show_about = true;
                        ui.close();
                    }
                });
            });
        });
    }

    pub(super) fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Right to left, most useful first. An item that would
                    // leave the status message less than this is left out,
                    // so nothing overlaps in a small window or at a large
                    // text size.
                    const MESSAGE: f32 = 160.0;
                    let fits = |ui: &egui::Ui, text: &str| {
                        let w = egui::WidgetText::from(text)
                            .into_galley(
                                ui,
                                Some(egui::TextWrapMode::Extend),
                                f32::INFINITY,
                                egui::TextStyle::Body,
                            )
                            .size()
                            .x;
                        ui.available_width() >= w + MESSAGE + 3.0 * ui.spacing().item_spacing.x
                    };
                    // The bell, with reduced motion (TERM-25): first, so
                    // it always fits.
                    if self.bell_symbol_shown() {
                        ui.label(egui::RichText::new("🔔 Bell").strong())
                            .on_hover_text("The board rang the bell");
                        ui.separator();
                    }
                    // A tune from the board (MACH-21): first too, so
                    // there is always a way to stop it.
                    if self.audio.playing(Channel::Music) {
                        if ui
                            .button("♪ Stop music")
                            .on_hover_text("The board is playing a tune")
                            .clicked()
                        {
                            self.stop_music();
                        }
                        ui.separator();
                        // Gone again when it ends.
                        let left = self.audio.left(Channel::Music);
                        ctx.request_repaint_after(Duration::from_secs_f32(left));
                    }
                    self.open_offer(ui);
                    self.mail_offer(ui);
                    let g = self.machine.geometry();
                    ui.label(format!("{} {}:{}", self.machine.name(), g.cols, g.rows));
                    if let Some(t) = self.online_for() {
                        let text = format!("Online {}", nightcarrier_book::clock(t.as_secs()));
                        if fits(ui, &text) {
                            ui.separator();
                            ui.label(text).on_hover_text("Time on this call");
                        }
                    }
                    let rx = format!("Rx: {} | Tx: {}", self.rx, self.tx);
                    if fits(ui, &rx) {
                        ui.separator();
                        ui.label(rx)
                            .on_hover_text("Bytes received from and sent to the board");
                    }
                    if let Some(s) = &self.session {
                        let mode = s.line_mode();
                        if fits(ui, &mode) {
                            ui.separator();
                            ui.label(mode);
                        }
                    }
                    if self.session.is_some()
                        && self.call_entry_index().is_some()
                        && fits(ui, "Notes")
                    {
                        ui.separator();
                        if ui
                            .selectable_label(self.windows.show_notes, "Notes")
                            .on_hover_text("Your notes on this board")
                            .clicked()
                        {
                            self.windows.show_notes = !self.windows.show_notes;
                        }
                    }
                    let buffer = format!("Buffer: {}", self.buffer.len());
                    if fits(ui, &buffer) {
                        ui.separator();
                        ui.label(buffer)
                            .on_hover_text("Bytes in the buffer (see the Buffer menu)");
                    }
                    let active = format!("Active: {}", self.active.len());
                    if fits(ui, &active) {
                        ui.separator();
                        ui.label(active).on_hover_text(
                            "Bytes shown since the last connect: what Buffer > Stash copies",
                        );
                    }
                    let font = self.font_info.short_note();
                    if fits(ui, &font) {
                        ui.separator();
                        ui.weak(font).on_hover_text(self.font_info.long_note());
                    }
                    ui.separator();
                    // The status message takes what's left, cut short with
                    // "…" (the whole message on hover).
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&self.status).truncate());
                    });
                });
            });
        });
    }

    /// Help → Keyboard: the current machine's special keys. Not modal, so
    /// it can stay open while typing.
    pub(super) fn keys_window(&mut self, ctx: &egui::Context) {
        let mut open = self.windows.show_keys;
        egui::Window::new(format!("Keyboard: {}", self.machine.name()))
            .id(egui::Id::new("keys-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("keys-grid")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Host");
                        ui.strong(self.machine.name());
                        ui.end_row();
                        for (host, machine) in self.machine.key_help() {
                            ui.monospace(*host);
                            ui.label(*machine);
                            ui.end_row();
                        }
                    });
            });
        self.windows.show_keys = open;
    }

    pub(super) fn about(&mut self, ctx: &egui::Context) {
        let mut open = self.windows.show_about;
        egui::Window::new("About NightCarrier")
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(format!("NightCarrier v{}", env!("CARGO_PKG_VERSION")));
                ui.label("A multi-machine terminal for retro-computer BBSes.");
                ui.label("Machines: ");
                for (_, name) in machines::AVAILABLE {
                    ui.label(format!("  • {name}"));
                }
                if let Some(dir) = &self.portable {
                    ui.separator();
                    ui.label("Portable copy: settings and data are kept in");
                    ui.monospace(dir.display().to_string());
                    ui.weak("Saved passwords stay on each computer.");
                    ui.separator();
                }
                ui.colored_label(
                    Color32::GRAY,
                    "Built-in fonts from Unscii (public domain) and Bedstead (CC0).",
                );
            });
        self.windows.show_about = open;
    }
}
