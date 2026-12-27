//! Terminal → Offline Mail (MAIL-02): the QWK packets boards have sent,
//! to read off line, in a window of its own. `crate::mail` keeps them on
//! disk; this is the window, and the offer of a packet just downloaded.

use super::*;
use crate::mail::{Board, BoardName, Library};

/// How long what's been read may go unsaved.
const SAVE_AFTER: Duration = Duration::from_secs(2);

/// What the window lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    /// Messages written to you, from every conference.
    ToYou,
    Conference(u32),
    /// One of the board's text files.
    Bulletin(usize),
}

/// A conference in the list at the left.
struct Area {
    number: u32,
    name: String,
    unread: usize,
    total: usize,
}

/// The open window.
pub(super) struct Mail {
    boards: Vec<BoardName>,
    pub(super) board: Option<Board>,
    pub(super) view: View,
    /// The conferences that have messages.
    areas: Vec<Area>,
    /// Unread and all messages written to you.
    to_you: (usize, usize),
    /// The messages listed, as places in the board's messages.
    pub(super) list: Vec<usize>,
    /// The message shown, as a place in the board's messages.
    pub(super) selected: Option<usize>,
    /// Bring the selected row into view.
    reveal: bool,
    error: Option<String>,
    confirm_delete: bool,
    saved: Instant,
}

impl Drop for Mail {
    fn drop(&mut self) {
        if let Some(b) = &mut self.board {
            let _ = b.save();
        }
    }
}

/// What a click in the window asks for.
enum Act {
    Board(String),
    OpenPacket,
    View(View),
    Select(usize),
    Step(isize),
    NextUnread,
    MarkUnread,
    Copy,
    AskDelete(bool),
    Delete,
}

impl Mail {
    fn new(lib: &Library) -> Mail {
        Mail {
            boards: lib.boards(),
            board: None,
            view: View::ToYou,
            areas: Vec::new(),
            to_you: (0, 0),
            list: Vec::new(),
            selected: None,
            reveal: false,
            error: None,
            confirm_delete: false,
            saved: Instant::now(),
        }
    }

    /// Show the board `id`: where there's something unread, if anywhere.
    fn open_board(&mut self, lib: &Library, id: &str) {
        if let Some(b) = &mut self.board {
            let _ = b.save();
        }
        self.selected = None;
        self.confirm_delete = false;
        match lib.load(id) {
            Ok(board) => {
                self.board = Some(board);
                self.error = None;
                self.count();
                self.view = if self.to_you.0 > 0 {
                    View::ToYou
                } else {
                    let area = self
                        .areas
                        .iter()
                        .find(|a| a.unread > 0)
                        .or(self.areas.first());
                    area.map_or(View::ToYou, |a| View::Conference(a.number))
                };
                self.fill();
            }
            Err(why) => {
                self.board = None;
                self.error = Some(why);
                self.count();
                self.fill();
            }
        }
    }

    /// Count each conference's messages again.
    fn count(&mut self) {
        self.areas.clear();
        self.to_you = (0, 0);
        let Some(board) = &self.board else { return };
        let mut by_number: HashMap<u32, (usize, usize)> = HashMap::new();
        for m in &board.packet.messages {
            let unread = usize::from(!board.is_read(m.conference, m.number));
            let c = by_number.entry(m.conference).or_default();
            c.0 += unread;
            c.1 += 1;
            if board.to_you(&m.to) {
                self.to_you.0 += unread;
                self.to_you.1 += 1;
            }
        }
        // In the board's own order.
        for c in &board.packet.conferences {
            if let Some(&(unread, total)) = by_number.get(&c.number) {
                self.areas.push(Area {
                    number: c.number,
                    name: c.name.clone(),
                    unread,
                    total,
                });
            }
        }
    }

    /// List the view's messages again, oldest first.
    fn fill(&mut self) {
        self.list.clear();
        let Some(board) = &self.board else { return };
        let messages = &board.packet.messages;
        self.list = (0..messages.len())
            .filter(|&i| match self.view {
                View::ToYou => board.to_you(&messages[i].to),
                View::Conference(n) => messages[i].conference == n,
                View::Bulletin(_) => false,
            })
            .collect();
        self.list.sort_by_key(|&i| {
            (
                messages[i].when.clone(),
                messages[i].conference,
                messages[i].number,
            )
        });
    }

    fn show(&mut self, view: View) {
        self.view = view;
        self.selected = None;
        self.fill();
    }

    /// Show message `i`, which is read from now on.
    fn select(&mut self, i: usize) {
        let Some(board) = &mut self.board else { return };
        let Some(m) = board.packet.messages.get(i) else {
            return;
        };
        let (conference, number) = (m.conference, m.number);
        board.mark_read(conference, number);
        self.selected = Some(i);
        self.reveal = true;
        self.count();
    }

    /// The message `by` rows from the one shown.
    fn step(&mut self, by: isize) {
        let at = self
            .selected
            .and_then(|s| self.list.iter().position(|&i| i == s));
        let next = match at {
            Some(at) => at
                .saturating_add_signed(by)
                .min(self.list.len().saturating_sub(1)),
            None => 0,
        };
        if let Some(&i) = self.list.get(next) {
            self.select(i);
        }
    }

    /// The next unread message: further down this list, else the first
    /// in the next place that has one. `false` when everything is read.
    fn next_unread(&mut self) -> bool {
        let Some(board) = &self.board else {
            return false;
        };
        let unread = |i: &usize| {
            let m = &board.packet.messages[*i];
            !board.is_read(m.conference, m.number)
        };
        let after = self
            .selected
            .and_then(|s| self.list.iter().position(|&i| i == s))
            .map_or(0, |at| at + 1);
        let here = self.list[after.min(self.list.len())..]
            .iter()
            .copied()
            .find(unread);
        if let Some(i) = here.or_else(|| self.list.iter().copied().find(unread)) {
            self.select(i);
            return true;
        }
        let view = if self.to_you.0 > 0 {
            View::ToYou
        } else {
            match self.areas.iter().find(|a| a.unread > 0) {
                Some(a) => View::Conference(a.number),
                None => return false,
            }
        };
        self.show(view);
        self.next_unread()
    }

    /// The message shown, as text to copy.
    fn message_text(&self) -> Option<String> {
        let m = &self.board.as_ref()?.packet.messages.get(self.selected?)?;
        Some(format!(
            "From: {}\nTo: {}\nSubject: {}\nDate: {}\n\n{}\n",
            m.from, m.to, m.subject, m.when, m.body
        ))
    }
}

/// `n unread` beside a name, or nothing.
fn counted(name: &str, unread: usize, total: usize) -> String {
    match unread {
        0 => format!("{name}  ({total})"),
        n => format!("{name}  ({n} new of {total})"),
    }
}

impl App {
    pub(super) fn mail_library(&self) -> Library {
        Library::new(crate::mail::folder(self.config_path.as_deref()))
    }

    /// Terminal → Offline Mail.
    pub(super) fn toggle_mail(&mut self) {
        if self.windows.mail.take().is_some() {
            return;
        }
        let lib = self.mail_library();
        let mut mail = Mail::new(&lib);
        if let Some(first) = mail.boards.first().map(|b| b.id.clone()) {
            mail.open_board(&lib, &first);
        }
        self.windows.mail = Some(mail);
    }

    /// Take in the packet at `path` and show its board's mail.
    pub(super) fn open_packet(&mut self, path: &std::path::Path) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let lib = self.mail_library();
        let got = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|data| lib.import(&data, &name, unix_now()));
        let mut mail = self.windows.mail.take().unwrap_or_else(|| Mail::new(&lib));
        match got {
            Ok(got) => {
                self.status = match (got.already, got.new) {
                    (true, _) => format!("{name} is already in your mail from {}", got.name),
                    (false, 1) => format!("1 new message from {}", got.name),
                    (false, n) => format!("{n} new messages from {}", got.name),
                };
                mail.boards = lib.boards();
                mail.open_board(&lib, &got.id);
            }
            Err(why) => {
                self.status = format!("{name}: {why}");
                mail.error = Some(self.status.clone());
            }
        }
        self.windows.mail = Some(mail);
    }

    /// The window's Next Unread, for the test-control socket: the subject
    /// of the message it showed.
    #[cfg(feature = "test-control")]
    pub(super) fn mail_next_unread(&mut self) -> String {
        let Some(mail) = &mut self.windows.mail else {
            return "no mail window".into();
        };
        if !mail.next_unread() {
            return "no unread mail".into();
        }
        let board = mail.board.as_ref().expect("a board");
        board.packet.messages[mail.selected.expect("a message")]
            .subject
            .clone()
    }

    /// The status bar's button for a packet just downloaded.
    pub(super) fn mail_offer(&mut self, ui: &mut egui::Ui) {
        if self.transfer.is_some() || !self.open_with.offering() {
            return;
        }
        let packet = self
            .saved_files
            .iter()
            .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("qwk")));
        let Some(packet) = packet.cloned() else {
            return;
        };
        let name = packet
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if ui
            .button(format!("Read Mail in {name}"))
            .on_hover_text("Open this mail packet in Offline Mail")
            .clicked()
        {
            self.open_with.withdraw();
            self.open_packet(&packet);
        }
        ui.separator();
    }

    /// The Offline Mail window: its own window on the desktop where the
    /// system allows one, else a window inside NightCarrier's.
    pub(super) fn mail_window(&mut self, ctx: &egui::Context) {
        let Some(mut mail) = self.windows.mail.take() else {
            return;
        };
        if mail.board.as_ref().is_some_and(Board::dirty) {
            if mail.saved.elapsed() >= SAVE_AFTER {
                mail.saved = Instant::now();
                if let Some(Err(why)) = mail.board.as_mut().map(Board::save) {
                    mail.error = Some(why);
                }
            } else {
                ctx.request_repaint_after(SAVE_AFTER);
            }
        }
        let title = match mail.board.as_ref() {
            Some(b) => format!("Offline Mail: {}", b.packet.bbs.name),
            None => "Offline Mail".to_string(),
        };
        let mut open = true;
        let mut acts = Vec::new();
        let can_open = self.dialog.is_none();
        let reveal = std::mem::take(&mut mail.reveal);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("mail"),
            egui::ViewportBuilder::default()
                .with_title(format!("{title} – NightCarrier"))
                .with_app_id("nightcarrier")
                .with_inner_size([980.0, 640.0]),
            |ctx, class| {
                if class == egui::ViewportClass::Embedded {
                    egui::Window::new(&title)
                        .id(egui::Id::new("mail-window"))
                        .open(&mut open)
                        .default_size([900.0, 560.0])
                        .show(ctx, |ui| mail_body(ui, &mail, can_open, reveal, &mut acts));
                } else {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| mail_body(ui, &mail, can_open, reveal, &mut acts));
                    // Its own window has its own keys: the arrows walk the
                    // list, N goes to the next unread message.
                    ctx.input(|i| {
                        if i.key_pressed(egui::Key::ArrowDown) {
                            acts.push(Act::Step(1));
                        }
                        if i.key_pressed(egui::Key::ArrowUp) {
                            acts.push(Act::Step(-1));
                        }
                        if i.key_pressed(egui::Key::N) && i.modifiers.is_none() {
                            acts.push(Act::NextUnread);
                        }
                        if i.viewport().close_requested() {
                            open = false;
                        }
                    });
                }
            },
        );
        let lib = self.mail_library();
        for act in acts {
            match act {
                Act::Board(id) => mail.open_board(&lib, &id),
                Act::OpenPacket => {
                    self.windows.mail = Some(mail);
                    self.open_dialog(ctx, Purpose::OpenPacket);
                    return;
                }
                Act::View(view) => mail.show(view),
                Act::Select(i) => mail.select(i),
                Act::Step(by) => mail.step(by),
                Act::NextUnread => {
                    if !mail.next_unread() {
                        self.status = "No unread mail.".into();
                    }
                }
                Act::MarkUnread => {
                    if let (Some(i), Some(board)) = (mail.selected.take(), &mut mail.board) {
                        let m = &board.packet.messages[i];
                        let (conference, number) = (m.conference, m.number);
                        board.mark_unread(conference, number);
                        mail.count();
                    }
                }
                Act::Copy => {
                    if let Some(text) = mail.message_text() {
                        ctx.copy_text(text);
                        self.status = "Message copied.".into();
                    }
                }
                Act::AskDelete(ask) => mail.confirm_delete = ask,
                Act::Delete => {
                    if let Some(board) = mail.board.take() {
                        let name = board.packet.bbs.name.clone();
                        let id = board.id.clone();
                        drop(board);
                        match lib.delete(&id) {
                            Ok(()) => self.status = format!("Deleted the mail from {name}."),
                            Err(why) => self.status = why,
                        }
                        mail = Mail::new(&lib);
                        if let Some(first) = mail.boards.first().map(|b| b.id.clone()) {
                            mail.open_board(&lib, &first);
                        }
                    }
                }
            }
        }
        if open {
            self.windows.mail = Some(mail);
        }
    }
}

/// Everything in the window. Clicks are noted in `acts`.
fn mail_body(ui: &mut egui::Ui, mail: &Mail, can_open: bool, reveal: bool, acts: &mut Vec<Act>) {
    egui::TopBottomPanel::top("mail-bar").show_inside(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if !mail.boards.is_empty() {
                ui.label("Board");
                let current = mail.board.as_ref().map(|b| b.id.as_str());
                let shown = mail
                    .boards
                    .iter()
                    .find(|b| Some(b.id.as_str()) == current)
                    .map_or("Choose a board", |b| b.name.as_str());
                let combo = egui::ComboBox::from_id_salt("mail-board")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for b in &mail.boards {
                            let label = format!("{} ({})", b.name, b.id);
                            if ui
                                .selectable_label(Some(b.id.as_str()) == current, label)
                                .clicked()
                            {
                                acts.push(Act::Board(b.id.clone()));
                            }
                        }
                    });
                crate::theme::named(combo.response, "Board");
            }
            if ui
                .add_enabled(can_open, egui::Button::new("Open Packet…"))
                .on_hover_text("Add a .QWK mail packet you've downloaded")
                .clicked()
            {
                acts.push(Act::OpenPacket);
            }
            if mail.board.is_some() {
                if ui
                    .button("Next Unread")
                    .on_hover_text("The next message you haven't read (N)")
                    .clicked()
                {
                    acts.push(Act::NextUnread);
                }
                if mail.confirm_delete {
                    ui.separator();
                    ui.label("Delete all the mail from this board?");
                    if ui.button("Delete").clicked() {
                        acts.push(Act::Delete);
                    }
                    if ui.button("Keep").clicked() {
                        acts.push(Act::AskDelete(false));
                    }
                } else if ui
                    .button("Delete Mail…")
                    .on_hover_text("Remove this board's packets from NightCarrier")
                    .clicked()
                {
                    acts.push(Act::AskDelete(true));
                }
            }
        });
        if let Some(why) = &mail.error {
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        for p in mail.board.iter().flat_map(|b| &b.problems) {
            ui.colored_label(ui.visuals().warn_fg_color, p);
        }
        ui.add_space(2.0);
    });
    let Some(board) = &mail.board else {
        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.add_space(12.0);
            ui.heading("No mail yet");
            ui.label(
                "On a board that offers QWK mail, download a mail packet: it arrives \
                 in your download folder, and the status bar offers to read it. \
                 Or choose Open Packet… for one you already have.",
            );
        });
        return;
    };
    let packet = &board.packet;
    egui::SidePanel::left("mail-areas")
        .resizable(true)
        .default_width(230.0)
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    let mut item = |ui: &mut egui::Ui, view: View, label: String| {
                        if ui.selectable_label(mail.view == view, label).clicked() {
                            acts.push(Act::View(view));
                        }
                    };
                    let (unread, total) = mail.to_you;
                    item(ui, View::ToYou, counted("To You", unread, total));
                    ui.separator();
                    for a in &mail.areas {
                        let label = counted(&a.name, a.unread, a.total);
                        item(ui, View::Conference(a.number), label);
                    }
                    if !packet.bulletins.is_empty() {
                        ui.separator();
                        ui.weak("From the board");
                        for (i, b) in packet.bulletins.iter().enumerate() {
                            item(ui, View::Bulletin(i), b.name.clone());
                        }
                    }
                });
        });
    if let View::Bulletin(i) = mail.view {
        egui::CentralPanel::default().show_inside(ui, |ui| {
            let text = packet.bulletins.get(i).map_or("", |b| b.text.as_str());
            text_pane(ui, text);
        });
        return;
    }
    egui::TopBottomPanel::top("mail-list")
        .resizable(true)
        .default_height(200.0)
        .min_height(60.0)
        .show_inside(ui, |ui| {
            if mail.list.is_empty() {
                ui.weak("No messages here.");
            }
            let row_height = ui.spacing().interact_size.y;
            let mut area = egui::ScrollArea::vertical().auto_shrink(false);
            if reveal
                && let Some(at) = mail
                    .selected
                    .and_then(|s| mail.list.iter().position(|&i| i == s))
            {
                // Only as far as needed to show the row.
                let spacing = ui.spacing().item_spacing.y;
                let top = at as f32 * (row_height + spacing);
                let visible = ui.available_height();
                let now = ui
                    .ctx()
                    .data(|d| d.get_temp::<f32>(egui::Id::new("mail-list-offset")));
                let now = now.unwrap_or(0.0);
                if top < now {
                    area = area.vertical_scroll_offset(top);
                } else if top + row_height > now + visible {
                    area = area.vertical_scroll_offset(top + row_height - visible);
                }
            }
            let out = area.show_rows(ui, row_height, mail.list.len(), |ui, rows| {
                for row in rows {
                    let i = mail.list[row];
                    let m = &packet.messages[i];
                    let unread = !board.is_read(m.conference, m.number);
                    ui.horizontal(|ui| {
                        // A dot for an unread message (drawn: the font
                        // has no such character).
                        let side = ui.text_style_height(&egui::TextStyle::Body);
                        let (dot, mark) =
                            ui.allocate_exact_size(egui::vec2(side * 0.6, side), Sense::hover());
                        if unread {
                            ui.painter().circle_filled(
                                dot.center(),
                                side * 0.2,
                                ui.visuals().strong_text_color(),
                            );
                        }
                        mark.on_hover_text(if unread { "Unread" } else { "Read" });
                        let subject = match m.subject.as_str() {
                            "" => "(no subject)",
                            s => s,
                        };
                        let mut text = egui::RichText::new(subject);
                        if unread {
                            text = text.strong();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(&m.when);
                            ui.label(&m.from);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    let row = ui.add(
                                        egui::Button::selectable(mail.selected == Some(i), text)
                                            .truncate(),
                                    );
                                    if row.clicked() {
                                        acts.push(Act::Select(i));
                                    }
                                },
                            );
                        });
                    });
                }
            });
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("mail-list-offset"), out.state.offset.y));
        });
    egui::CentralPanel::default().show_inside(ui, |ui| {
        let Some(m) = mail.selected.and_then(|i| packet.messages.get(i)) else {
            ui.weak("Choose a message, or Next Unread.");
            return;
        };
        ui.horizontal(|ui| {
            if ui
                .button("Copy")
                .on_hover_text("Copy this message as text")
                .clicked()
            {
                acts.push(Act::Copy);
            }
            if ui.button("Mark Unread").clicked() {
                acts.push(Act::MarkUnread);
            }
        });
        egui::Grid::new("mail-head").num_columns(2).show(ui, |ui| {
            let mut line = |name: &str, value: &str| {
                ui.weak(name);
                ui.add(egui::Label::new(value).selectable(true).truncate());
                ui.end_row();
            };
            line("From", &m.from);
            line("To", &m.to);
            line("Subject", &m.subject);
            let area = packet
                .conferences
                .iter()
                .find(|c| c.number == m.conference)
                .map_or("", |c| c.name.as_str());
            let private = if m.private { ", private" } else { "" };
            line("Sent", &format!("{} in {area}{private}", m.when));
        });
        ui.separator();
        text_pane(ui, &m.body);
    });
}

/// A message's or bulletin's text, as typed: fixed width, to select.
fn text_pane(ui: &mut egui::Ui, text: &str) {
    egui::ScrollArea::both()
        .id_salt("mail-text")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(egui::RichText::new(text).monospace())
                    .extend()
                    .selectable(true),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_qwk::testing::{Extras, qwk, sample};

    fn opened(name: &str) -> (Mail, Library, PathBuf) {
        let dir = crate::mail::tests::temp(name);
        let lib = Library::new(dir.clone());
        let (bbs, conferences, messages) = sample();
        let data = qwk(&bbs, &conferences, &messages, Extras::HeadersDat);
        lib.import(&data, "VERT.QWK", 0).unwrap();
        let mut mail = Mail::new(&lib);
        mail.open_board(&lib, "VERT");
        (mail, lib, dir)
    }

    fn subject(mail: &Mail) -> Option<&str> {
        let m = &mail.board.as_ref()?.packet.messages[mail.selected?];
        Some(m.subject.as_str())
    }

    #[test]
    fn it_opens_on_mail_to_you_and_walks_the_unread() {
        let (mut mail, lib, dir) = opened("walk");
        // Two of the sample's five messages are to GREG.
        assert_eq!(mail.view, View::ToYou);
        assert_eq!(mail.to_you, (2, 2));
        assert_eq!(mail.list.len(), 2);
        let names: Vec<&str> = mail.areas.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["E-mail", "General", "Retro Computing"]);
        let mut seen = Vec::new();
        while mail.next_unread() {
            seen.push(subject(&mail).unwrap().to_string());
            assert!(seen.len() <= 5, "{seen:?}");
        }
        // Yours first, then the rest in the board's order of conferences;
        // each once.
        assert_eq!(seen[..2], ["Your account", "Blocks"]);
        assert_eq!(seen.len(), 5);
        assert!(mail.areas.iter().all(|a| a.unread == 0));
        assert_eq!(mail.to_you, (0, 2));
        // What was read is on disk when the window goes.
        drop(mail);
        let board = lib.load("VERT").unwrap();
        assert!(board.is_read(1001, 4242) && board.is_read(2003, 10));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stepping_stays_inside_the_list() {
        let (mut mail, _lib, dir) = opened("step");
        mail.show(View::Conference(1001));
        // Oldest first: the 1999 message, then the 2026 one.
        mail.step(1);
        assert_eq!(subject(&mail).map(|s| &s[..7]), Some("Re: A s"));
        mail.step(-1);
        assert_eq!(subject(&mail).map(|s| &s[..7]), Some("Re: A s"));
        mail.step(1);
        mail.step(1);
        assert_eq!(subject(&mail), Some("Welcome"));
        assert_eq!(mail.areas[1].unread, 0);
        assert!(
            mail.message_text()
                .unwrap()
                .starts_with("From: Digital Man\nTo: All\nSubject: Welcome\n")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// From the middle of a list, Next Unread goes down before it goes
    /// back to the top.
    #[test]
    fn next_unread_goes_down_first() {
        let dir = crate::mail::tests::temp("down");
        let lib = Library::new(dir.clone());
        let (bbs, conferences, mut messages) = sample();
        messages.truncate(1);
        for (number, subject) in [(1, "one"), (2, "two"), (3, "three")] {
            let mut m = messages[0].clone();
            (m.number, m.subject, m.to) = (number, subject.into(), "All".into());
            m.when = format!("2026-12-2{number} 10:00");
            messages.push(m);
        }
        let data = qwk(&bbs, &conferences, &messages[1..], Extras::None);
        lib.import(&data, "VERT.QWK", 0).unwrap();
        let mut mail = Mail::new(&lib);
        mail.open_board(&lib, "VERT");
        assert_eq!(mail.view, View::Conference(1001));
        mail.select(mail.list[1]);
        assert_eq!(subject(&mail), Some("two"));
        assert!(mail.next_unread());
        assert_eq!(subject(&mail), Some("three"));
        assert!(mail.next_unread());
        assert_eq!(subject(&mail), Some("one"));
        assert!(!mail.next_unread());
        let _ = std::fs::remove_dir_all(dir);
    }
}
