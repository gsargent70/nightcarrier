//! Address Book window: list, details, editor, and screenshot preview.

use super::*;
use crate::probe::BoardStatus;
use nightcarrier_core::{ColourRole, Rgb};

/// Default, minimum and maximum width of the address book's entry list.
const BOOK_LIST_WIDTH: f32 = 230.0;
const BOOK_LIST_MIN: f32 = 180.0;
const BOOK_LIST_MAX: f32 = 520.0;

/// An entry being edited (a copy; the book changes only on Save).
pub(super) struct EditState {
    /// `None` = a new entry.
    pub index: Option<usize>,
    pub entry: Entry,
    /// Port as typed, validated on save.
    pub port: String,
    pub error: Option<String>,
    /// Auto-login password as typed: saved to the keyring on Save, never
    /// to the settings file. Empty keeps the saved one.
    pub password: String,
}

/// A question waiting for the user's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Confirm {
    /// Delete entry n?
    Delete(usize),
    /// The window was closed with unsaved edits.
    UnsavedEdits,
}

/// Cached render of an entry's screenshot, keyed by its content.
pub(super) struct Preview {
    key: (String, u8, u8),
    screen: Screen,
}

impl App {
    // ------------------------------------------------- editing operations
    // Shared by the UI and the test-control socket.

    /// Start editing entry `index`, or a new entry when `None`.
    pub(super) fn begin_edit(&mut self, index: Option<usize>) {
        let entry = match index.and_then(|i| self.config.address_book.get(i)) {
            Some(e) => e.clone(),
            None => {
                let mut e = Entry::new("New BBS", "", 6400);
                e.machine = self.machine_id.clone();
                (e.foreground, e.background) = machines::default_colours(&e.machine);
                e
            }
        };
        self.edit = Some(EditState {
            index: index.filter(|&i| i < self.config.address_book.len()),
            port: entry.port.to_string(),
            entry,
            error: None,
            password: String::new(),
        });
    }

    /// Set one field of the entry being edited (the form edits fields
    /// directly; this is the scripted equivalent).
    #[cfg(feature = "test-control")]
    pub(super) fn draft_set(&mut self, field: &str, value: &str) -> Result<(), String> {
        let edit = self.edit.as_mut().ok_or("not editing")?;
        let e = &mut edit.entry;
        let colour = |v: &str| {
            v.parse::<u8>()
                .ok()
                .filter(|c| *c < 16)
                .ok_or(format!("bad colour {v:?}"))
        };
        match field {
            "name" => e.name = value.into(),
            "address" => e.address = value.into(),
            "port" => edit.port = value.into(),
            "description" => e.description = value.into(),
            "notes" => e.notes = value.into(),
            "foreground" => e.foreground = colour(value)?,
            "background" => e.background = colour(value)?,
            "echo" => e.echo = value == "true" || value == "1",
            "telnet" => e.telnet = value == "true" || value == "1",
            "machine" => e.machine = value.into(),
            "charset" => e.charset = value.into(),
            "login_user" => e.login_user = value.into(),
            "login_steps" => e.login_steps = super::login::parse_steps(value),
            "login_keyring" => e.login_keyring = value == "true" || value == "1",
            "password" => edit.password = value.into(),
            _ => return Err(format!("unknown field {field:?}")),
        }
        Ok(())
    }

    /// Use the terminal's current viewport as the entry's screenshot.
    pub(super) fn draft_use_screen(&mut self) {
        let rows = self.screen.viewport_rows();
        let native = self.machine.export(&rows, ExportFormat::Native);
        if let Some(edit) = &mut self.edit {
            edit.entry.set_screenshot(&native);
        }
    }

    /// Validate and store the edited entry. Returns its index.
    pub(super) fn save_draft(&mut self) -> Result<usize, String> {
        let edit = self.edit.as_mut().ok_or("not editing")?;
        let port: u16 = match edit.port.trim().parse() {
            Ok(p) => p,
            Err(_) => {
                let msg = "Port must be a number 1–65535.".to_string();
                edit.error = Some(msg.clone());
                return Err(msg);
            }
        };
        edit.entry.port = port;
        edit.entry.name = edit.entry.name.trim().to_string();
        edit.entry.address = edit.entry.address.trim().to_string();
        if let Err(msg) = edit.entry.validate() {
            edit.error = Some(msg.clone());
            return Err(msg);
        }
        let edit = self.edit.take().expect("editing");
        let old = edit
            .index
            .and_then(|i| self.config.address_book.get(i))
            .cloned();
        let (entry, password) = (edit.entry.clone(), edit.password);
        let book = &mut self.config.address_book;
        let index = match edit.index {
            Some(i) if i < book.len() => {
                book[i] = edit.entry;
                i
            }
            _ => {
                book.push(edit.entry);
                book.len() - 1
            }
        };
        self.update_keyring(old.as_ref(), Some(&entry), &password);
        self.selected = index;
        self.status = format!("Saved \"{}\"", self.config.address_book[index].name);
        self.save_config();
        Ok(index)
    }

    pub(super) fn delete_entry(&mut self, index: usize) {
        if let Some(e) = self.config.remove_entry(index) {
            self.update_keyring(Some(&e), None, "");
            self.status = format!("Deleted \"{}\"", e.name);
            let len = self.config.address_book.len();
            self.selected = self.selected.min(len.saturating_sub(1));
            self.save_config();
        }
    }

    /// Move an entry up or down within its machine's group (the list is
    /// grouped by machine, so neighbours in other groups don't count).
    pub(super) fn move_entry(&mut self, index: usize, up: bool) {
        if let Some(to) = group_neighbour(&self.config.address_book, index, up) {
            self.config.address_book.swap(index, to);
            self.selected = to;
            self.save_config();
        }
    }

    /// Check whether the boards answer: all of them, or one.
    pub(super) fn check_boards(&mut self, only: Option<usize>) {
        let boards: Vec<(String, u16)> = self
            .config
            .address_book
            .iter()
            .enumerate()
            .filter(|(i, _)| only.is_none_or(|o| o == *i))
            // A WebSocket board is checked at its host and port (CONN-13).
            .map(|(_, e)| (e.host(), e.dial_port()))
            .collect();
        let ctx = self.ctx.clone();
        self.probe.start(boards, move || ctx.request_repaint());
    }

    /// One board's status, as `(colour, text)` for the list and details.
    pub(super) fn status_text(&self, e: &Entry) -> Option<(Color32, String)> {
        let visuals = &self.ctx.style().visuals;
        Some(match self.probe.status(&e.host(), e.dial_port())? {
            BoardStatus::Checking => (Color32::GRAY, "Checking…".into()),
            BoardStatus::Answers(ms) => (crate::theme::good(visuals), format!("Answers ({ms} ms)")),
            BoardStatus::NoAnswer(why) => {
                (crate::theme::bad(visuals), format!("No answer ({why})"))
            }
        })
    }

    // ------------------------------------------------------------- UI

    pub(super) fn address_book(&mut self, ctx: &egui::Context, texture: Option<&TextureHandle>) {
        let mut open = self.windows.show_book;
        let mut connect_to = None;
        let mut book_dialog = None;
        let mut check = None;
        let mut dial = false;
        let editing = self.edit.is_some();
        // Fit a small window too, frame and resize corner included: the
        // title bar and margins take about 50 points.
        let room = ctx.content_rect().size() - vec2(20.0, 50.0);
        egui::Window::new("Address Book")
            .open(&mut open)
            .resizable(true)
            .default_size([780f32.min(room.x), 560f32.min(room.y)])
            .min_width(640.0)
            .min_height(360.0)
            .max_height(room.y.max(360.0))
            .show(ctx, |ui| {
                // Claim the whole window first: panels inside a window don't
                // grow its frame on their own.
                ui.set_min_size(ui.available_size());
                // The entry list is a side panel whose right edge can be
                // dragged; its width is remembered in the config.
                let panel = egui::SidePanel::left("book-list-panel")
                    .resizable(true)
                    .default_width(self.config.book_list_width.unwrap_or(BOOK_LIST_WIDTH))
                    .width_range(BOOK_LIST_MIN..=BOOK_LIST_MAX)
                    .show_inside(ui, |ui| {
                        ui.add_enabled_ui(
                            !editing && self.confirm.is_none() && self.windows.import.is_none(),
                            |ui| {
                                self.book_list(
                                    ui,
                                    &mut connect_to,
                                    &mut book_dialog,
                                    &mut check,
                                    &mut dial,
                                );
                            },
                        );
                    });
                let width = panel.response.rect.width().round();
                let saved = self.config.book_list_width.unwrap_or(BOOK_LIST_WIDTH);
                if (width - saved).abs() >= 1.0 && !ui.input(|i| i.pointer.any_down()) {
                    self.config.book_list_width = Some(width);
                    self.save_config();
                }
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("book-right")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if self.edit.is_some() {
                                self.book_editor(ui, texture, &mut connect_to);
                            } else {
                                self.book_details(ui, texture, &mut connect_to);
                            }
                        });
                });
            });
        // Closing with unsaved edits: keep the window and ask.
        if !open && self.edit.is_some() {
            open = true;
            self.confirm = Some(Confirm::UnsavedEdits);
        }
        self.windows.show_book = open;
        self.confirm_dialog(ctx);
        if let Some(purpose) = book_dialog {
            self.open_dialog(ctx, purpose);
        }
        if let Some(only) = check {
            self.check_boards(only);
        }
        if dial {
            self.open_dial_setup();
        }
        if let Some(e) = connect_to {
            self.windows.show_book = false;
            self.connect(ctx, e);
        }
    }

    fn book_list(
        &mut self,
        ui: &mut egui::Ui,
        connect_to: &mut Option<Entry>,
        book_dialog: &mut Option<Purpose>,
        check: &mut Option<Option<usize>>,
        dial: &mut bool,
    ) {
        ui.vertical(|ui| {
            crate::theme::named(
                ui.add(
                    egui::TextEdit::singleline(&mut self.book_filter)
                        .hint_text("Filter…")
                        .desired_width(f32::INFINITY),
                ),
                "Filter the address book",
            );
            let filter = self.book_filter.trim().to_lowercase();
            let shown: Vec<usize> = (0..self.config.address_book.len())
                .filter(|&i| entry_matches(&self.config.address_book[i], &filter))
                .collect();
            if !filter.is_empty() {
                ui.weak(format!(
                    "{} of {}",
                    shown.len(),
                    self.config.address_book.len()
                ));
            }
            let boards = || {
                shown
                    .iter()
                    .map(|&i| &self.config.address_book[i])
                    .map(|e| (e.host(), e.dial_port()))
            };
            let (answering, checked) = self.probe.tally(boards());
            if self.probe.busy() {
                ui.weak(format!("Checking… {checked} of {} done", shown.len()));
            } else if checked > 0 {
                ui.weak(format!("{answering} of {checked} boards answer"));
            }
            // Leave room for the buttons below the list.
            let list_height = (ui.available_height() - 80.0).max(120.0);
            egui::ScrollArea::vertical()
                .id_salt("book-list")
                .max_height(list_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // One collapsible group per machine, in registry order.
                    for &(mid, name) in machines::AVAILABLE {
                        let group: Vec<usize> = shown
                            .iter()
                            .copied()
                            .filter(|&i| {
                                machines::resolve(&self.config.address_book[i].machine) == mid
                            })
                            .collect();
                        if group.is_empty() {
                            continue;
                        }
                        egui::CollapsingHeader::new(
                            egui::RichText::new(format!("{name} ({})", group.len())).strong(),
                        )
                        .id_salt(("book-group", mid))
                        .default_open(true)
                        // A filter shows every match, even in a closed group.
                        .open((!filter.is_empty()).then_some(true))
                        .show(ui, |ui| {
                            for i in group {
                                let e = &self.config.address_book[i];
                                let dot = self.status_text(e);
                                let resp = ui
                                    .horizontal(|ui| {
                                        // The board's status, once checked.
                                        let (rect, _) =
                                            ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                        if let Some((colour, text)) = &dot {
                                            ui.painter().circle_filled(rect.center(), 3.5, *colour);
                                            ui.interact(
                                                rect,
                                                ui.id().with(("dot", i)),
                                                Sense::hover(),
                                            )
                                            .on_hover_text(text);
                                        }
                                        // Long names are cut short with "…" so
                                        // the machine tags stay in a column.
                                        let tag = machines::short_name(&e.machine);
                                        let tag_w = 8.0 * tag.chars().count() as f32 + 12.0;
                                        let max_w = (ui.available_width() - tag_w).max(40.0);
                                        let resp = ui
                                            .scope(|ui| {
                                                ui.set_max_width(max_w);
                                                ui.add(
                                                    egui::Button::selectable(
                                                        self.selected == i,
                                                        &e.name,
                                                    )
                                                    .truncate(),
                                                )
                                            })
                                            .inner;
                                        let cut = resp.rect.width() >= max_w - 1.0;
                                        let hover = match (cut, e.notes.trim()) {
                                            (false, "") => None,
                                            (true, "") => Some(e.name.clone()),
                                            (false, notes) => Some(notes.to_string()),
                                            (true, notes) => Some(format!("{}\n\n{notes}", e.name)),
                                        };
                                        let resp = match hover {
                                            Some(text) => resp.on_hover_text(text),
                                            None => resp,
                                        };
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| ui.weak(tag),
                                        );
                                        resp
                                    })
                                    .inner;
                                if resp.clicked() {
                                    self.selected = i;
                                }
                                if resp.double_clicked() {
                                    *connect_to = Some(e.clone());
                                }
                            }
                        });
                    }
                });
            ui.separator();
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let has = self.selected < self.config.address_book.len();
            ui.horizontal(|ui| {
                if ui.button("New").clicked() {
                    self.begin_edit(None);
                }
                if ui
                    .add_enabled(has, egui::Button::new("Up"))
                    .on_hover_text("Move up")
                    .clicked()
                {
                    self.move_entry(self.selected, true);
                }
                if ui
                    .add_enabled(has, egui::Button::new("Down"))
                    .on_hover_text("Move down")
                    .clicked()
                {
                    self.move_entry(self.selected, false);
                }
                if ui
                    .add_enabled(has, egui::Button::new("Dial queue…"))
                    .on_hover_text("Call several boards in turn until one answers")
                    .clicked()
                {
                    *dial = true;
                }
            });
            ui.horizontal(|ui| {
                let free = self.dialog.is_none();
                if ui
                    .add_enabled(
                        !self.probe.busy() && !self.config.address_book.is_empty(),
                        egui::Button::new("Check all"),
                    )
                    .on_hover_text("Check which boards answer (connects and hangs up at once)")
                    .clicked()
                {
                    *check = Some(None);
                }
                if ui
                    .add_enabled(free, egui::Button::new("Import file…"))
                    .on_hover_text(
                        "Add the boards in an address-book file (.ncbook) or a \
                         .ccgbbs entry, leaving out boards already in the book",
                    )
                    .clicked()
                {
                    *book_dialog = Some(Purpose::ImportEntry);
                }
                let machine = self
                    .config
                    .address_book
                    .get(self.selected)
                    .map(|e| machines::resolve(&e.machine));
                let any = !self.config.address_book.is_empty();
                ui.add_enabled_ui(free && any, |ui| {
                    ui.menu_button("Export…", |ui| {
                        if ui
                            .add_enabled(has, egui::Button::new("This entry…"))
                            .clicked()
                        {
                            *book_dialog = Some(Purpose::Export(ExportScope::Entry(self.selected)));
                            ui.close();
                        }
                        if let Some(m) = machine
                            && ui
                                .button(format!("All {} entries…", machines::display_name(m)))
                                .clicked()
                        {
                            *book_dialog = Some(Purpose::Export(ExportScope::Machine(m)));
                            ui.close();
                        }
                        if ui.button("The whole address book…").clicked() {
                            *book_dialog = Some(Purpose::Export(ExportScope::All));
                            ui.close();
                        }
                    });
                });
                if ui
                    .add_enabled(free, egui::Button::new("Import BBS list…"))
                    .on_hover_text(
                        "Add boards from a public BBS list in SyncTERM's format \
                         (syncterm.lst), such as the Telnet BBS Guide's",
                    )
                    .clicked()
                {
                    *book_dialog = Some(Purpose::ImportList);
                }
            });
        });
    }

    fn book_details(
        &mut self,
        ui: &mut egui::Ui,
        texture: Option<&TextureHandle>,
        connect_to: &mut Option<Entry>,
    ) {
        ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
        if let Some(e) = self.config.address_book.get(self.selected).cloned() {
            ui.heading(&e.name);
            ui.add_space(4.0);
            egui::Grid::new("entry-details")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .min_col_width(90.0)
                .show(ui, |ui| {
                    ui.weak("Address");
                    ui.label(e.target());
                    ui.end_row();
                    ui.weak("Machine");
                    ui.label(machines::display_name(&e.machine));
                    ui.end_row();
                    let charset = machines::charset_label(&e.machine, &e.charset);
                    if !charset.is_empty() {
                        ui.weak("Characters");
                        ui.label(charset);
                        ui.end_row();
                    }
                    if let Some((cols, rows)) = e.screen_size() {
                        ui.weak("Screen");
                        ui.label(format!("{cols} × {rows}"));
                        ui.end_row();
                    }
                    ui.weak("Protocol");
                    ui.label(match e.protocol() {
                        Protocol::Ssh if !e.ssh_user.is_empty() => {
                            format!("SSH, as {}", e.ssh_user)
                        }
                        p => p.label().to_string(),
                    });
                    ui.end_row();
                    ui.weak("Status");
                    match self.status_text(&e) {
                        Some((colour, text)) => ui.colored_label(colour, text),
                        None => ui.weak("Not checked"),
                    };
                    ui.end_row();
                    ui.weak("Last called");
                    ui.label(
                        self.config
                            .last_called(&e.address, e.port)
                            .map_or("Never".into(), |t| {
                                nightcarrier_book::describe_age(t, unix_now())
                            }),
                    );
                    ui.end_row();
                    if let Some(stats) = self.config.call_stats(&e.address, e.port) {
                        ui.weak("Calls");
                        ui.label(stats.describe());
                        ui.end_row();
                    }
                    if !e.description.is_empty() {
                        ui.weak("Description");
                        ui.add(egui::Label::new(&e.description).wrap());
                        ui.end_row();
                    }
                    if !e.notes.trim().is_empty() {
                        ui.weak("My notes");
                        ui.add(egui::Label::new(e.notes.trim()).wrap());
                        ui.end_row();
                    }
                });
            if !e.screenshot.is_empty() {
                ui.add_space(4.0);
                self.screenshot_preview(ui, &e, texture);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if crate::theme::primary(ui, true, "Connect").clicked() {
                    *connect_to = Some(e.clone());
                }
                if ui.button("Edit").clicked() {
                    self.begin_edit(Some(self.selected));
                }
                if ui.button("Delete").clicked() {
                    self.confirm = Some(Confirm::Delete(self.selected));
                }
                if ui
                    .add_enabled(!self.probe.busy(), egui::Button::new("Check"))
                    .on_hover_text("Check whether this board answers")
                    .clicked()
                {
                    self.check_boards(Some(self.selected));
                }
            });
        } else {
            ui.label("The address book is empty.");
            ui.weak(
                "Add a board with New, use Quick connect below, or fill the book \
                 from a public list with Import BBS list… (the Telnet BBS Guide \
                 lists hundreds).",
            );
        }
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Quick connect").strong());
        ui.add_space(2.0);
        egui::Grid::new("quick-connect")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .min_col_width(90.0)
            .show(ui, |ui| {
                ui.weak("Host");
                crate::theme::named(
                    ui.add(
                        egui::TextEdit::singleline(&mut self.manual_host)
                            .hint_text("bbs.example.org")
                            .desired_width(220.0),
                    ),
                    "Quick connect host",
                );
                ui.end_row();
                ui.weak("Port");
                crate::theme::named(
                    ui.add(egui::TextEdit::singleline(&mut self.manual_port).desired_width(70.0)),
                    "Quick connect port",
                );
                ui.end_row();
                ui.weak("Machine");
                machine_combo(ui, "quick-machine", &mut self.manual_machine);
                ui.end_row();
                if machines::charsets(&self.manual_machine).len() > 1 {
                    ui.weak("Characters");
                }
                if charset_combo(
                    ui,
                    "quick-charset",
                    &self.manual_machine,
                    &mut self.manual_charset,
                ) {
                    ui.end_row();
                }
                ui.weak("Protocol");
                let before = self.manual_protocol;
                protocol_combo(ui, "quick-protocol", &mut self.manual_protocol);
                follow_usual_port(&mut self.manual_port, before, self.manual_protocol);
                ui.end_row();
                if self.manual_protocol == Protocol::Ssh {
                    ui.weak("SSH user");
                    crate::theme::named(
                        ui.add(
                            egui::TextEdit::singleline(&mut self.manual_user)
                                .hint_text("ask when connecting")
                                .desired_width(220.0),
                        ),
                        "Quick connect SSH user",
                    );
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
        let port = self
            .manual_port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0);
        let ready = port.is_some() && !self.manual_host.trim().is_empty();
        if ui
            .add_enabled(ready, egui::Button::new("Connect"))
            .on_disabled_hover_text("Type the board's host name and port first")
            .clicked()
            && let Some(port) = port
        {
            let host = self.manual_host.trim().to_string();
            let mut entry = Entry::new(&host, &host, port);
            entry.set_protocol(self.manual_protocol);
            entry.ssh_user = self.manual_user.trim().to_string();
            entry.machine = self.manual_machine.clone();
            entry.charset = self.manual_charset.clone();
            (entry.foreground, entry.background) = machines::default_colours(&entry.machine);
            *connect_to = Some(entry);
        }
    }

    fn book_editor(
        &mut self,
        ui: &mut egui::Ui,
        texture: Option<&TextureHandle>,
        connect_to: &mut Option<Entry>,
    ) {
        let machine = machines::new_machine(&self.edit.as_ref().expect("editing").entry.machine);
        let palette: Vec<Rgb> = machine.palette().to_vec();
        let is_new = self.edit.as_ref().is_some_and(|e| e.index.is_none());
        ui.heading(if is_new { "New entry" } else { "Edit entry" });
        let mut use_screen = false;
        let mut save = false;
        let mut save_connect = false;
        let mut cancel = false;
        {
            let edit = self.edit.as_mut().expect("editing");
            egui::Grid::new("entry-form")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Name");
                    crate::theme::named(
                        ui.add(
                            egui::TextEdit::singleline(&mut edit.entry.name).desired_width(260.0),
                        ),
                        "Name",
                    );
                    ui.end_row();
                    ui.label("Address");
                    crate::theme::named(
                        ui.add(
                            egui::TextEdit::singleline(&mut edit.entry.address)
                                .hint_text("host.example.org")
                                .desired_width(260.0),
                        ),
                        "Address",
                    );
                    ui.end_row();
                    ui.label("Port");
                    crate::theme::named(
                        ui.add(egui::TextEdit::singleline(&mut edit.port).desired_width(70.0)),
                        "Port",
                    );
                    ui.end_row();
                    ui.label("Description");
                    crate::theme::named(
                        ui.add(
                            egui::TextEdit::multiline(&mut edit.entry.description)
                                .desired_rows(3)
                                .desired_width(260.0),
                        ),
                        "Description",
                    )
                    .on_hover_text("What the board is; lists you import fill this in");
                    ui.end_row();
                    ui.label("My notes");
                    crate::theme::named(
                        ui.add(
                            egui::TextEdit::multiline(&mut edit.entry.notes)
                                .hint_text("Your handle, login hints, doors worth trying…")
                                .desired_rows(3)
                                .desired_width(260.0),
                        ),
                        "My notes",
                    )
                    .on_hover_text(
                        "Just for you. Also open while connected: Terminal > Board notes…",
                    );
                    ui.end_row();
                    ui.label("Machine");
                    let before = edit.entry.machine.clone();
                    machine_combo(ui, "entry-machine", &mut edit.entry.machine);
                    if edit.entry.machine != before {
                        // Palettes differ, so start from the machine's defaults.
                        let (fg, bg) = machines::default_colours(&edit.entry.machine);
                        edit.entry.foreground = fg;
                        edit.entry.background = bg;
                        edit.entry.charset.clear();
                        edit.entry.screen_size.clear();
                    }
                    ui.end_row();
                    let shown = machines::charsets(&edit.entry.machine).len() > 1;
                    if shown {
                        ui.label("Characters");
                    }
                    if charset_combo(
                        ui,
                        "entry-charset",
                        &edit.entry.machine,
                        &mut edit.entry.charset,
                    ) {
                        ui.end_row();
                    }
                    let bg = edit.entry.background;
                    ui.label("Background");
                    let choices = machine.colour_choices(ColourRole::Background, bg);
                    colour_picker(ui, "bg", &palette, &choices, &mut edit.entry.background);
                    ui.end_row();
                    ui.label("Text colour");
                    let bg = edit.entry.background;
                    let choices = machine.colour_choices(ColourRole::Text, bg);
                    colour_picker(ui, "fg", &palette, &choices, &mut edit.entry.foreground);
                    ui.end_row();
                    ui.label("Preview");
                    let shown = machine.text_display_colour(bg, edit.entry.foreground);
                    colour_preview(ui, &palette, bg, shown);
                    ui.end_row();
                    if !machine.screen_sizes().is_empty() {
                        ui.label("Screen size");
                        screen_size_combo(ui, machine.screen_sizes(), &mut edit.entry.screen_size)
                            .on_hover_text(
                                "Boards such as Synchronet and Mystic fit their menus to the \
                                 size NightCarrier reports when you call. Bigger screens \
                                 may need a smaller scale (View menu) to fit the window.",
                            );
                        ui.end_row();
                    }
                    ui.label("Local echo");
                    ui.checkbox(&mut edit.entry.echo, "Show what I type");
                    ui.end_row();
                    ui.label("Protocol");
                    let before = edit.entry.protocol();
                    let mut protocol = before;
                    protocol_combo(ui, "entry-protocol", &mut protocol).on_hover_text(
                        "Raw for most PETSCII boards and tcpser; Telnet (8-bit binary \
                         mode) for boards that negotiate it; Telnet over TLS (usually \
                         port 992) for an encrypted line to boards that offer it; \
                         WebSocket for boards that open a web port (the address becomes \
                         a wss:// or ws:// URL); SSH for boards that offer it.",
                    );
                    edit.entry.set_protocol(protocol);
                    follow_usual_port(&mut edit.port, before, protocol);
                    ui.end_row();
                    if protocol == Protocol::Ssh {
                        ui.label("SSH user");
                        crate::theme::named(
                            ui.add(
                                egui::TextEdit::singleline(&mut edit.entry.ssh_user)
                                    .hint_text("ask when connecting")
                                    .desired_width(260.0),
                            ),
                            "SSH user",
                        )
                        .on_hover_text(
                            "Many boards take any name (or \"new\") and run their own \
                             login. The password is asked for when needed and never saved.",
                        );
                        ui.end_row();
                    }
                });
            ui.add_space(4.0);
            super::login::login_editor(ui, &mut edit.entry, &mut edit.password);
        }
        ui.add_space(4.0);
        ui.label("Screenshot");
        let entry = self.edit.as_ref().expect("editing").entry.clone();
        if entry.screenshot.is_empty() {
            ui.weak("(none)");
        } else {
            self.screenshot_preview(ui, &entry, texture);
        }
        ui.horizontal(|ui| {
            if ui
                .button("Use current screen")
                .on_hover_text("Copy the terminal's visible screen into this entry")
                .clicked()
            {
                use_screen = true;
            }
            if ui
                .add_enabled(!entry.screenshot.is_empty(), egui::Button::new("Clear"))
                .clicked()
                && let Some(edit) = &mut self.edit
            {
                edit.entry.screenshot.clear();
            }
        });
        ui.separator();
        if let Some(err) = self.edit.as_ref().and_then(|e| e.error.clone()) {
            ui.colored_label(crate::theme::bad(ui.visuals()), err);
        }
        ui.horizontal(|ui| {
            save = crate::theme::primary(ui, true, "Save").clicked();
            save_connect = ui.button("Save & Connect").clicked();
            cancel = ui.button("Cancel").clicked();
        });
        if use_screen {
            self.draft_use_screen();
        }
        if (save || save_connect)
            && let Ok(i) = self.save_draft()
            && save_connect
        {
            *connect_to = self.config.address_book.get(i).cloned();
        }
        if cancel {
            self.edit = None;
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(question) = self.confirm else { return };
        let (title, text) = match question {
            Confirm::Delete(i) => (
                "Delete entry",
                format!(
                    "Delete \"{}\" from the address book?",
                    self.config
                        .address_book
                        .get(i)
                        .map_or("", |e| e.name.as_str())
                ),
            ),
            Confirm::UnsavedEdits => ("Unsaved changes", "Save changes before closing?".into()),
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(text);
                let choices: &[&str] = match question {
                    Confirm::Delete(_) => &["Delete", "Cancel"],
                    Confirm::UnsavedEdits => &["Save", "Discard", "Cancel"],
                };
                ui.horizontal(|ui| {
                    for choice in choices {
                        if ui.button(*choice).clicked() {
                            self.answer_confirm(choice);
                        }
                    }
                });
            });
    }

    /// Resolve the pending question with one of its button labels.
    pub(super) fn answer_confirm(&mut self, choice: &str) {
        let Some(question) = self.confirm.take() else {
            return;
        };
        match (question, choice) {
            (Confirm::Delete(i), "Delete") => self.delete_entry(i),
            (Confirm::UnsavedEdits, "Save") => {
                if self.save_draft().is_ok() {
                    self.windows.show_book = false;
                }
            }
            (Confirm::UnsavedEdits, "Discard") => {
                self.edit = None;
                self.windows.show_book = false;
            }
            _ => {} // Cancel
        }
    }

    /// Render an entry's screenshot (base64 native stream) at 1×.
    fn screenshot_preview(
        &mut self,
        ui: &mut egui::Ui,
        e: &Entry,
        texture: Option<&TextureHandle>,
    ) {
        let Ok(bytes) = e.screenshot_bytes() else {
            return;
        };
        if bytes.is_empty() || e.machine != self.machine_id {
            return;
        }
        let key = (e.screenshot.clone(), e.foreground, e.background);
        if self.preview.as_ref().is_none_or(|p| p.key != key) {
            let mut m = machines::new_machine(&e.machine);
            m.set_default_background(e.background);
            m.set_default_foreground(e.foreground);
            m.reset();
            let mut s = m.new_screen(true);
            s.set_background(e.background);
            machines::feed(m.as_mut(), &bytes, &mut s);
            self.preview = Some(Preview { key, screen: s });
        }
        let Some(p) = &self.preview else { return };
        let (gw, gh) = render::glyph_size(self.machine.as_ref());
        let renderer = Renderer {
            glow: false,
            machine: self.machine.as_ref(),
            texture,
            cell: vec2(gw, gh),
            cols: p.screen.cols(),
            blink_on: true,
        };
        let size = vec2(gw * p.screen.cols() as f32, gh * p.screen.height() as f32);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        renderer.draw_viewport(&ui.painter_at(rect), rect, &p.screen);
    }
}

/// A row of colour swatches; click to choose.
/// Pick from `choices` (`(stored value, palette index shown)`): a row of
/// swatches for small palettes, or a button opening a 16-wide grid.
fn colour_picker(
    ui: &mut egui::Ui,
    id: &str,
    palette: &[Rgb],
    choices: &[(u8, u8)],
    value: &mut u8,
) {
    let rgb = |i: u8| {
        let [r, g, b] = palette.get(i as usize).copied().unwrap_or([0, 0, 0]);
        Color32::from_rgb(r, g, b)
    };
    // Atari colours ignore bit 0, so compare on the even value.
    let wide = palette.len() > 16;
    let same = |a: u8, b: u8| if wide { a & !1 == b & !1 } else { a == b };
    let swatch = |ui: &mut egui::Ui, &(v, shown): &(u8, u8), size: f32, value: &mut u8| {
        let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
        let painter = ui.painter_at(rect.expand(2.0));
        painter.rect_filled(rect, 2.0, rgb(shown));
        let stroke = if same(*value, v) {
            egui::Stroke::new(2.0_f32, ui.visuals().selection.stroke.color)
        } else {
            egui::Stroke::new(1.0_f32, Color32::from_gray(90))
        };
        painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Outside);
        let label = if wide {
            format!("${v:02X}")
        } else {
            format!("colour {v}")
        };
        let clicked = resp.on_hover_text(label).clicked();
        if clicked {
            *value = v;
        }
        clicked
    };
    ui.push_id(id, |ui| {
        if choices.len() <= 16 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for c in choices {
                    swatch(ui, c, 16.0, value);
                }
            });
            return;
        }
        let current = choices
            .iter()
            .find(|&&(v, _)| same(v, *value))
            .map_or(*value, |&(_, shown)| shown);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            ui.painter().rect_filled(rect, 2.0, rgb(current));
            ui.menu_button(format!("${:02X}…", *value), |ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for row in choices.chunks(16) {
                    ui.horizontal(|ui| {
                        for c in row {
                            if swatch(ui, c, 14.0, value) {
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
    });
}

/// A sample of text in `text` on `background` (palette indices).
fn colour_preview(ui: &mut egui::Ui, palette: &[Rgb], background: u8, text: u8) {
    let rgb = |i: u8| {
        let [r, g, b] = palette.get(i as usize).copied().unwrap_or([0, 0, 0]);
        Color32::from_rgb(r, g, b)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(200.0, 22.0), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, rgb(background));
    ui.painter().text(
        rect.left_center() + vec2(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        "READY.  Sample text",
        egui::FontId::monospace(14.0),
        rgb(text),
    );
}

/// The machine's screen sizes (TERM-22); the first, its own, is stored as
/// no choice.
fn screen_size_combo(
    ui: &mut egui::Ui,
    sizes: &[nightcarrier_core::Geometry],
    chosen: &mut String,
) -> egui::Response {
    let label = |g: &nightcarrier_core::Geometry| format!("{} × {}", g.cols, g.rows);
    let key = |g: &nightcarrier_core::Geometry| format!("{}x{}", g.cols, g.rows);
    let current = sizes
        .iter()
        .find(|g| key(g) == *chosen)
        .or(sizes.first())
        .map(label)
        .unwrap_or_default();
    let combo = egui::ComboBox::from_id_salt("entry-screen-size")
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (i, g) in sizes.iter().enumerate() {
                let value = if i == 0 { String::new() } else { key(g) };
                let selected =
                    *chosen == value || (i == 0 && !sizes.iter().any(|g| key(g) == *chosen));
                if ui.selectable_label(selected, label(g)).clicked() {
                    *chosen = value;
                }
            }
        })
        .response;
    crate::theme::named(combo, "Screen size")
}

/// When the protocol changes and the port is still the old protocol's
/// usual one, move it to the new protocol's (23, 992, 22).
fn follow_usual_port(port: &mut String, before: Protocol, now: Protocol) {
    if now != before && port.trim() == before.usual_port().to_string() {
        *port = now.usual_port().to_string();
    }
}

/// Raw / Telnet / Telnet over TLS / SSH.
fn protocol_combo(ui: &mut egui::Ui, id: &str, protocol: &mut Protocol) -> egui::Response {
    let combo = egui::ComboBox::from_id_salt(id)
        .selected_text(protocol.label())
        .show_ui(ui, |ui| {
            for p in Protocol::ALL {
                ui.selectable_value(protocol, p, p.label());
            }
        })
        .response;
    crate::theme::named(combo, "Protocol")
}

/// A combo box over the available machines.
pub(super) fn machine_combo(ui: &mut egui::Ui, id: &str, machine: &mut String) {
    let combo = egui::ComboBox::from_id_salt(id)
        .selected_text(machines::display_name(machine))
        .show_ui(ui, |ui| {
            for (mid, name) in machines::AVAILABLE {
                ui.selectable_value(machine, mid.to_string(), *name);
            }
        })
        .response;
    crate::theme::named(combo, "Machine");
}

/// Character-set picker for machines that offer one. Returns whether it
/// was shown. The default set is stored as "".
fn charset_combo(ui: &mut egui::Ui, id: &str, machine: &str, charset: &mut String) -> bool {
    let sets = machines::charsets(machine);
    if sets.len() < 2 {
        return false;
    }
    let combo = egui::ComboBox::from_id_salt(id)
        .selected_text(machines::charset_label(machine, charset))
        .show_ui(ui, |ui| {
            for (i, (sid, label)) in sets.iter().enumerate() {
                let value = if i == 0 {
                    String::new()
                } else {
                    sid.to_string()
                };
                ui.selectable_value(charset, value, *label);
            }
        })
        .response;
    crate::theme::named(combo, "Characters").on_hover_text(
        "Some Amiga boards draw their screens with IBM PC characters \
             (CP437 box lines). Pick IBM PC for those.",
    );
    true
}

/// The nearest entry above (`up`) or below `index` on the same machine.
fn group_neighbour(book: &[Entry], index: usize, up: bool) -> Option<usize> {
    let machine = machines::resolve(&book.get(index)?.machine);
    let same = |&j: &usize| machines::resolve(&book[j].machine) == machine;
    if up {
        (0..index).rev().find(same)
    } else {
        (index + 1..book.len()).find(same)
    }
}

/// Does `e` match a lower-case filter (name, address, description or
/// notes)?
pub(super) fn entry_matches(e: &Entry, filter: &str) -> bool {
    filter.is_empty()
        || [&e.name, &e.address, &e.description, &e.notes]
            .iter()
            .any(|f| f.to_lowercase().contains(filter))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_follows_the_protocol_only_when_usual() {
        let mut port = "23".to_string();
        follow_usual_port(&mut port, Protocol::Telnet, Protocol::TelnetTls);
        assert_eq!(port, "992");
        follow_usual_port(&mut port, Protocol::TelnetTls, Protocol::Ssh);
        assert_eq!(port, "22");
        let mut port = "6400".to_string();
        follow_usual_port(&mut port, Protocol::Raw, Protocol::TelnetTls);
        assert_eq!(port, "6400", "a board's own port stays");
    }

    #[test]
    fn moving_skips_entries_of_other_machines() {
        let mk = |name: &str, machine: &str| {
            let mut e = Entry::new(name, "h", 1);
            e.machine = machine.into();
            e
        };
        let book = vec![
            mk("a1", "atari"),
            mk("c1", "c64"),
            mk("a2", "atari"),
            mk("c2", "c64"),
        ];
        assert_eq!(group_neighbour(&book, 2, true), Some(0));
        assert_eq!(group_neighbour(&book, 0, false), Some(2));
        assert_eq!(group_neighbour(&book, 1, false), Some(3));
        assert_eq!(group_neighbour(&book, 0, true), None);
        assert_eq!(group_neighbour(&book, 3, false), None);
    }

    #[test]
    fn filter_matches_name_address_description_or_notes() {
        let mut e = Entry::new("Boar's Head", "byob.hopto.org", 64128);
        e.description = "C*Base".into();
        assert!(entry_matches(&e, ""));
        assert!(entry_matches(&e, "boar"));
        assert!(entry_matches(&e, "hopto"));
        assert!(entry_matches(&e, "c*base"));
        assert!(!entry_matches(&e, "atari"));
        e.notes = "Handle NIGHTOWL".into();
        assert!(entry_matches(&e, "nightowl"));
    }
}
