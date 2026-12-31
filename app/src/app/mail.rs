//! Terminal → Offline Mail (MAIL-02): the QWK packets boards have sent,
//! to read off line, in a window of its own. `crate::mail` keeps them on
//! disk; this is the window, and the offer of a packet just downloaded.
//!
//! Replies (MAIL-03) are written here too, wait on disk, and go back to
//! the board as a reply packet: from the window, or when the board asks
//! for a ZMODEM upload ([`App::rep_offer_window`]).

use super::*;
use crate::mail::{Board, BoardName, Library, Line, Unfinished};
use nightcarrier_qwk::{Reply, SHORT_FIELD};

/// Said when something would take the window away from a message being
/// written.
const UNFINISHED: &str = "Keep or discard the message you're writing first.";

/// The longest name or subject on a board that takes long ones.
const LONG_FIELD: usize = 70;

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
    /// Your replies and new messages, waiting to be sent.
    Waiting,
    /// The ones sent.
    Sent,
}

/// A reply or new message being written.
pub(super) struct Draft {
    /// The waiting reply it replaces, for one being changed.
    at: Option<usize>,
    pub(super) reply: Reply,
    /// How it started: until something is changed there's nothing to keep.
    /// `None` for one that was kept when the window closed (MAIL-06).
    start: Option<Reply>,
}

impl Draft {
    fn new(at: Option<usize>, reply: Reply) -> Draft {
        Draft {
            at,
            start: Some(reply.clone()),
            reply,
        }
    }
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
    /// The messages listed, as places in the board's messages (or, for
    /// your own, in its waiting or sent replies).
    pub(super) list: Vec<usize>,
    /// The message shown, as a place in the same.
    pub(super) selected: Option<usize>,
    pub(super) draft: Option<Draft>,
    /// Bring the selected row into view.
    reveal: bool,
    error: Option<String>,
    confirm_delete: bool,
    saved: Instant,
}

impl Drop for Mail {
    fn drop(&mut self) {
        self.note_draft();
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
    /// Answer the message shown.
    Reply,
    NewMessage,
    /// Change the waiting reply shown.
    EditReply,
    DeleteReply,
    KeepDraft,
    DiscardDraft,
    Upload(Kind),
    SaveRep,
    MarkSent,
    /// Where the board shown is called.
    Line(Option<Line>),
    Call(Box<Entry>),
}

/// The address-book entry that calls the board with these `lines`: one of
/// the same name, where several have the address.
fn entry_for<'a>(book: &'a [Entry], lines: &[Line]) -> Option<&'a Entry> {
    lines.iter().find_map(|l| {
        let mut same = book.iter().filter(|e| line_of(e).at == l.at);
        let first = same.next()?;
        Some(if first.name == l.name {
            first
        } else {
            same.find(|e| e.name == l.name).unwrap_or(first)
        })
    })
}

fn line_of(e: &Entry) -> Line {
    Line::new(&e.name, &e.address, e.port)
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
            draft: None,
            reveal: false,
            error: None,
            confirm_delete: false,
            saved: Instant::now(),
        }
    }

    /// The board shown, from the disk again (new mail came, or replies
    /// went): the same place in it, and a message being written stays.
    fn reload(&mut self, lib: &Library) {
        let Some(old) = self.board.take() else {
            return;
        };
        let (view, selected) = (self.view, self.selected);
        let mut draft = self.draft.take();
        self.open_board(lib, &old.id);
        let Some(board) = &self.board else {
            return;
        };
        let changed = board.replies() != old.replies();
        self.show(view);
        if changed {
            // What it was a change to may have gone: it's a new message.
            if let Some(d) = &mut draft {
                d.at = None;
            }
        } else if self.own() && selected.is_some_and(|s| self.list.contains(&s)) {
            self.selected = selected;
        }
        self.draft = draft;
    }

    /// Have what's being written saved with the board's mail (MAIL-06).
    /// Whether it changed since the last time.
    fn note_draft(&mut self) -> bool {
        let Some(board) = &mut self.board else {
            return false;
        };
        let written = self
            .draft
            .as_ref()
            .filter(|d| d.start.as_ref() != Some(&d.reply))
            .map(|d| Unfinished {
                reply: d.reply.clone(),
                of: d.at.and_then(|at| board.replies().get(at)).cloned(),
            });
        board.set_draft(written)
    }

    /// Show the board `id`: where there's something unread, if anywhere.
    fn open_board(&mut self, lib: &Library, id: &str) {
        // Not away from a message being written: it belongs to its board.
        if self.draft.is_some() && self.board.as_ref().is_some_and(|b| b.id != id) {
            self.error = Some(UNFINISHED.into());
            return;
        }
        self.note_draft();
        if let Some(b) = &mut self.board {
            let _ = b.save();
        }
        self.selected = None;
        self.draft = None;
        self.confirm_delete = false;
        match lib.load(id) {
            Ok(board) => {
                // The message being written when it was last closed.
                self.draft = board.draft().map(|u| Draft {
                    at: board
                        .replies()
                        .iter()
                        .position(|r| Some(r) == u.of.as_ref()),
                    reply: u.reply.clone(),
                    start: None,
                });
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
        match self.view {
            View::Waiting => return self.list = (0..board.replies().len()).collect(),
            View::Sent => return self.list = (0..board.sent().len()).rev().collect(),
            _ => {}
        }
        let messages = &board.packet.messages;
        self.list = (0..messages.len())
            .filter(|&i| match self.view {
                View::ToYou => board.to_you(&messages[i].to),
                View::Conference(n) => messages[i].conference == n,
                View::Bulletin(_) | View::Waiting | View::Sent => false,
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

    /// The list is of your own messages.
    fn own(&self) -> bool {
        matches!(self.view, View::Waiting | View::Sent)
    }

    /// The reply shown, in the list of your own.
    fn reply_shown(&self) -> Option<&Reply> {
        let board = self.board.as_ref()?;
        match self.view {
            View::Waiting => board.replies().get(self.selected?),
            View::Sent => board.sent().get(self.selected?),
            _ => None,
        }
    }

    /// Show message `i`, which is read from now on.
    fn select(&mut self, i: usize) {
        if self.own() {
            self.selected = Some(i);
            self.reveal = true;
            return;
        }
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
    pub(super) fn step(&mut self, by: isize) {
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
        if self.own() || matches!(self.view, View::Bulletin(_)) {
            self.show(View::ToYou);
        }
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

    /// The message shown, when the list is of the board's.
    fn message_shown(&self) -> Option<&nightcarrier_qwk::Message> {
        if self.own() {
            return None;
        }
        self.board.as_ref()?.packet.messages.get(self.selected?)
    }

    /// Start an answer to the message shown, its text quoted.
    fn reply(&mut self) {
        let Some(m) = self.message_shown() else {
            return;
        };
        let subject = if m.subject.to_ascii_lowercase().starts_with("re:") {
            m.subject.clone()
        } else {
            format!("Re: {}", m.subject)
        };
        let reply = Reply {
            conference: m.conference,
            to: m.from.clone(),
            subject,
            body: nightcarrier_qwk::quote(m),
            private: m.private,
            reference: m.number,
        };
        self.draft = Some(Draft::new(None, reply));
    }

    /// Start a new message, in the conference shown.
    fn new_message(&mut self) {
        let Some(board) = &self.board else { return };
        let conference = match self.view {
            View::Conference(n) => n,
            _ => match self.message_shown() {
                Some(m) => m.conference,
                None => board.packet.conferences.first().map_or(0, |c| c.number),
            },
        };
        let reply = Reply {
            conference,
            to: "All".into(),
            ..Reply::default()
        };
        self.draft = Some(Draft::new(None, reply));
    }

    /// Keep what's being written, to send. `Err` says what it lacks.
    fn keep_draft(&mut self) -> Result<usize, String> {
        let shown = self.reply_shown().cloned();
        let (Some(draft), Some(board)) = (&self.draft, &mut self.board) else {
            return Err("there's nothing being written".into());
        };
        let r = &draft.reply;
        if r.to.trim().is_empty() || r.subject.trim().is_empty() || r.body.trim().is_empty() {
            return Err("A message needs someone to go to, a subject and some text.".into());
        }
        let (at, reply) = (draft.at, r.clone());
        // Gone from the unfinished ones in the same write that keeps it.
        board.set_draft(None);
        board.keep_reply(at, reply.clone())?;
        self.draft = None;
        if self.own() {
            // The lists may hold what another copy of the program added:
            // stay on the same message.
            let shown = match at {
                Some(_) => Some(reply),
                None => shown,
            };
            self.fill();
            self.selected = self.board.as_ref().and_then(|b| {
                let list = match self.view {
                    View::Sent => b.sent(),
                    _ => b.replies(),
                };
                list.iter().position(|r| Some(r) == shown.as_ref())
            });
        }
        Ok(self.board.as_ref().map_or(0, |b| b.replies().len()))
    }

    /// The message shown, as text to copy.
    fn message_text(&self) -> Option<String> {
        let m = self.message_shown()?;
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

/// `n` replies, in words.
fn replies(n: usize) -> String {
    match n {
        1 => "1 reply".into(),
        n => format!("{n} replies"),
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
        // Back to the message being written, if there is one.
        let first = lib
            .unfinished()
            .or_else(|| mail.boards.first().map(|b| b.id.clone()));
        if let Some(first) = first {
            mail.open_board(&lib, &first);
        }
        if mail.draft.is_some() {
            self.status = "The message you were writing is back in Offline Mail.".into();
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
        // One just downloaded is mail from the board it came from.
        let from = match &self.saved_from {
            Some(line) if self.saved_files.iter().any(|p| p == path) => Some(line.clone()),
            _ => None,
        };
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
                if let Some(from) = from
                    && let Err(why) = lib.called_at(&got.id, &from)
                {
                    self.status = why;
                }
                mail.boards = lib.boards();
                if mail.board.as_ref().is_some_and(|b| b.id == got.id) {
                    mail.reload(&lib);
                } else {
                    mail.open_board(&lib, &got.id);
                }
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
        mail.message_shown()
            .map_or(String::new(), |m| m.subject.clone())
    }

    /// A click in the window's list at the left, for the test-control
    /// socket; the first message there is shown.
    #[cfg(feature = "test-control")]
    pub(super) fn mail_view(&mut self, view: &str) -> String {
        let Some(mail) = &mut self.windows.mail else {
            return "no mail window".into();
        };
        mail.show(match view {
            "to-send" => View::Waiting,
            "sent" => View::Sent,
            "to-you" => View::ToYou,
            _ => return "to-send, sent or to-you".into(),
        });
        mail.step(0);
        format!("{} listed", mail.list.len())
    }

    /// The window's Reply, then Keep with `text` added, for the
    /// test-control socket; `reply-open` only opens the reply.
    #[cfg(feature = "test-control")]
    pub(super) fn mail_reply(&mut self, text: Option<&str>) -> String {
        let Some(mail) = &mut self.windows.mail else {
            return "no mail window".into();
        };
        mail.reply();
        let Some(draft) = &mut mail.draft else {
            return "no message is shown".into();
        };
        let Some(text) = text else {
            return "ok".into();
        };
        draft.reply.body.push_str(&text.replace("\\n", "\n"));
        match mail.keep_draft() {
            Ok(n) => format!("{} to send", replies(n)),
            Err(why) => why,
        }
    }

    /// The status bar's button for a packet just downloaded.
    pub(super) fn mail_offer(&mut self, ui: &mut egui::Ui) {
        if self.transfer.is_some() || !self.open_with.offering() {
            return;
        }
        let packet = self.saved_files.iter().find(|p| crate::mail::is_packet(p));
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

    /// The board on the line, as mail remembers it (MAIL-04).
    pub(super) fn line(&self) -> Option<Line> {
        let s = self.session.as_ref()?;
        Some(Line::new(&s.name, &s.address, s.port))
    }

    /// The boards whose waiting replies may go on this call.
    pub(super) fn replies_to_offer(&self) -> Vec<crate::mail::Waiting> {
        let Some(call) = self.line() else {
            return Vec::new();
        };
        let known = |l: &Line| entry_for(&self.config.address_book, std::slice::from_ref(l));
        self.mail_library()
            .waiting_for(&call, |l| known(l).is_some())
    }

    /// Write what the open window has changed, so the mail on disk is
    /// the whole truth before it's read from there.
    fn flush_mail(&mut self) {
        if let Some(board) = self.windows.mail.as_mut().and_then(|m| m.board.as_mut())
            && let Err(why) = board.save()
        {
            self.status = why;
        }
    }

    /// Upload the board `id`'s waiting replies with `kind`.
    ///
    /// What went into the packet is remembered: only those are sent when
    /// it arrives, not one written or changed while it was on its way.
    pub(super) fn upload_replies(&mut self, id: &str, kind: Kind) {
        if !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        self.flush_mail();
        let written = self
            .mail_library()
            .load(id)
            .and_then(|board| Ok((board.write_rep(unix_now())?, board.replies().to_vec())));
        match written {
            Ok((path, went)) => {
                self.start_send(kind, &path);
                if self.transfer.is_some() {
                    self.rep_upload = Some((id.to_string(), went));
                }
            }
            Err(why) => self.status = why,
        }
    }

    /// The reply packet for the board `id` reached it, on this call when
    /// `line` is given.
    pub(super) fn replies_sent(&mut self, id: &str, went: &[Reply], line: Option<Line>) {
        self.flush_mail();
        let lib = self.mail_library();
        let sent = lib.load(id).and_then(|mut board| {
            let name = board.packet.bbs.name.clone();
            let sent = board.mark_sent(went)?;
            // Now it's known where this mail belongs, if it wasn't.
            if let Some(line) = &line
                && entry_for(&self.config.address_book, &board.lines).is_none()
            {
                lib.called_at(id, line)?;
            }
            Ok((sent, name))
        });
        self.status = match sent {
            Ok((n, name)) => format!("{} sent to {name}.", replies(n)),
            Err(why) => why,
        };
        // The window, if it shows that board, from the disk again.
        if let Some(mail) = &mut self.windows.mail
            && mail.board.as_ref().is_some_and(|b| b.id == id)
        {
            mail.reload(&lib);
        }
    }

    /// Save the reply packet of the board shown as a file (from the
    /// window's Save Reply Packet).
    pub(super) fn save_rep(&mut self, path: &std::path::Path) {
        let Some(board) = self.windows.mail.as_ref().and_then(|m| m.board.as_ref()) else {
            return;
        };
        let saved = board
            .rep(unix_now())
            .and_then(|data| std::fs::write(path, data).map_err(|e| e.to_string()));
        self.status = match saved {
            Ok(()) => format!(
                "Saved {} as {}",
                replies(board.replies().len()),
                path.display()
            ),
            Err(why) => format!("{}: {why}", path.display()),
        };
    }

    /// The name a save dialog suggests for the reply packet.
    pub(super) fn rep_name(&self) -> String {
        let id = self.windows.mail.as_ref().and_then(|m| m.board.as_ref());
        format!("{}.REP", id.map_or("REPLIES", |b| b.id.as_str()))
    }

    /// The board asked for a ZMODEM upload while replies are waiting:
    /// offer them before asking for a file.
    pub(super) fn rep_offer_window(&mut self, ctx: &egui::Context) {
        let Some(waiting) = &self.windows.rep_offer else {
            return;
        };
        if self.transfer.is_some() || !self.is_connected() {
            self.windows.rep_offer = None;
            return;
        }
        // A board, another file, or nothing.
        let mut answer: Option<Option<String>> = None;
        let mut cancel = false;
        egui::Window::new("Upload")
            .id(egui::Id::new("rep-offer"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("The board is ready to receive a file.");
                for crate::mail::Waiting { board, replies: n } in waiting {
                    let label = format!("Send {} to {}", replies(*n), board.name);
                    if ui
                        .button(label)
                        .on_hover_text(format!("Your mail replies, as {}.REP", board.id))
                        .clicked()
                    {
                        answer = Some(Some(board.id.clone()));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Choose a File…").clicked() {
                        answer = Some(None);
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel {
            self.windows.rep_offer = None;
        }
        match answer {
            Some(Some(id)) => {
                self.windows.rep_offer = None;
                self.upload_replies(&id, Kind::ZmodemSend);
            }
            Some(None) => {
                self.windows.rep_offer = None;
                self.choose_send_file(ctx, Kind::ZmodemSend);
            }
            None => {}
        }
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
        let around = Around {
            can_open: self.dialog.is_none(),
            // The protocols replies can go up with now; none off line.
            uploads: if self.is_connected() && self.transfer.is_none() && self.dialog.is_none() {
                drop::upload_kinds(self.machine.punter_transfers())
            } else {
                Vec::new()
            },
            reveal: std::mem::take(&mut mail.reveal),
            book: &self.config.address_book,
            can_call: self.session.is_none() && self.dialog.is_none(),
        };
        let mut draft = mail.draft.take();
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
                        .show(ctx, |ui| {
                            mail_body(ui, &mail, &mut draft, &around, &mut acts)
                        });
                } else {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        mail_body(ui, &mail, &mut draft, &around, &mut acts)
                    });
                    // Its own window has its own keys, when nothing is
                    // being typed: the arrows walk the list, N goes to the
                    // next unread message.
                    let typing = ctx.wants_keyboard_input();
                    ctx.input(|i| {
                        if !typing && i.key_pressed(egui::Key::ArrowDown) {
                            acts.push(Act::Step(1));
                        }
                        if !typing && i.key_pressed(egui::Key::ArrowUp) {
                            acts.push(Act::Step(-1));
                        }
                        if !typing && i.key_pressed(egui::Key::N) && i.modifiers.is_none() {
                            acts.push(Act::NextUnread);
                        }
                        if i.viewport().close_requested() {
                            open = false;
                        }
                    });
                }
            },
        );
        mail.draft = draft;
        // Saved once the typing stops for a moment.
        if mail.note_draft() {
            mail.saved = Instant::now();
            ctx.request_repaint_after(SAVE_AFTER);
        }
        let lib = self.mail_library();
        for act in acts {
            match act {
                Act::Board(id) => mail.open_board(&lib, &id),
                Act::OpenPacket => {
                    self.windows.mail = Some(mail);
                    self.open_dialog(ctx, Purpose::OpenPacket);
                    return;
                }
                Act::SaveRep => {
                    self.windows.mail = Some(mail);
                    self.open_dialog(ctx, Purpose::SaveRep);
                    return;
                }
                Act::Upload(kind) => {
                    let id = mail.board.as_ref().map(|b| b.id.clone());
                    self.windows.mail = Some(mail);
                    if let Some(id) = id {
                        self.upload_replies(&id, kind);
                    }
                    return;
                }
                Act::MarkSent => {
                    let all = mail
                        .board
                        .as_ref()
                        .map(|b| (b.id.clone(), b.replies().to_vec()));
                    self.windows.mail = Some(mail);
                    if let Some((id, went)) = all {
                        self.replies_sent(&id, &went, None);
                    }
                    return;
                }
                Act::Line(line) => {
                    if let Some(board) = &mut mail.board {
                        match lib.choose_line(&board.id, line.as_ref()) {
                            Ok(()) => board.lines = line.into_iter().collect(),
                            Err(why) => mail.error = Some(why),
                        }
                    }
                }
                Act::Call(entry) => {
                    self.windows.mail = Some(mail);
                    self.connect(ctx, *entry);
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
                    if let Some((conference, number)) =
                        mail.message_shown().map(|m| (m.conference, m.number))
                        && let Some(board) = &mut mail.board
                    {
                        board.mark_unread(conference, number);
                        mail.selected = None;
                        mail.count();
                    }
                }
                Act::Copy => {
                    if let Some(text) = mail.message_text() {
                        ctx.copy_text(text);
                        self.status = "Message copied.".into();
                    }
                }
                Act::Reply => mail.reply(),
                Act::NewMessage => mail.new_message(),
                Act::EditReply => {
                    if mail.view == View::Waiting
                        && let Some(reply) = mail.reply_shown().cloned()
                    {
                        mail.draft = Some(Draft::new(mail.selected, reply));
                    }
                }
                Act::DeleteReply => {
                    if mail.view == View::Waiting
                        && let (Some(at), Some(board)) = (mail.selected.take(), &mut mail.board)
                    {
                        if let Err(why) = board.delete_reply(at) {
                            mail.error = Some(why);
                        }
                        mail.fill();
                    }
                }
                Act::KeepDraft => match mail.keep_draft() {
                    Ok(n) => {
                        mail.error = None;
                        self.status = format!("{} to send, next time you call.", replies(n));
                    }
                    Err(why) => mail.error = Some(why),
                },
                Act::DiscardDraft => {
                    mail.draft = None;
                    mail.error = None;
                }
                Act::AskDelete(ask) => mail.confirm_delete = ask,
                Act::Delete => {
                    if let Some(board) = mail.board.take() {
                        let name = board.packet.bbs.name.clone();
                        let id = board.id.clone();
                        std::mem::drop(board);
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

/// What the window needs to know of the rest of the program.
struct Around<'a> {
    /// The address book, to say which entry calls the board shown.
    book: &'a [Entry],
    /// No call is up, so one can be made.
    can_call: bool,
    /// No file dialog is open.
    can_open: bool,
    /// The protocols replies can be uploaded with now.
    uploads: Vec<Kind>,
    /// Bring the selected row into view.
    reveal: bool,
}

/// Everything in the window. Clicks are noted in `acts`.
fn mail_body(
    ui: &mut egui::Ui,
    mail: &Mail,
    draft: &mut Option<Draft>,
    around: &Around<'_>,
    acts: &mut Vec<Act>,
) {
    let waiting = mail.board.as_ref().map_or(0, |b| b.replies().len());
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
                .add_enabled(around.can_open, egui::Button::new("Open Packet…"))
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
                if ui
                    .add_enabled(draft.is_none(), egui::Button::new("New Message"))
                    .on_hover_text("Write a message to send with your replies")
                    .clicked()
                {
                    acts.push(Act::NewMessage);
                }
                if mail.confirm_delete {
                    ui.separator();
                    ui.label(match waiting {
                        0 => "Delete all the mail from this board?".to_string(),
                        n => format!(
                            "Delete all the mail from this board, and {} not sent yet?",
                            replies(n)
                        ),
                    });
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
        if let Some(board) = &mail.board {
            ui.horizontal_wrapped(|ui| line_row(ui, board, around, acts));
        }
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
                    ui.separator();
                    ui.weak("From you");
                    item(ui, View::Waiting, format!("To Send  ({waiting})"));
                    item(ui, View::Sent, format!("Sent  ({})", board.sent().len()));
                    if !packet.bulletins.is_empty() {
                        ui.separator();
                        ui.weak("From the board");
                        for (i, b) in packet.bulletins.iter().enumerate() {
                            item(ui, View::Bulletin(i), b.name.clone());
                        }
                    }
                });
        });
    let area_name = |number: u32| {
        packet
            .conferences
            .iter()
            .find(|c| c.number == number)
            .map_or("", |c| c.name.as_str())
    };
    if let View::Bulletin(i) = mail.view
        && draft.is_none()
    {
        egui::CentralPanel::default().show_inside(ui, |ui| {
            let text = packet.bulletins.get(i).map_or("", |b| b.text.as_str());
            text_pane(ui, text);
        });
        return;
    }
    let own = match mail.view {
        View::Waiting => Some(board.replies()),
        View::Sent => Some(board.sent()),
        _ => None,
    };
    egui::TopBottomPanel::top("mail-list")
        .resizable(true)
        .default_height(200.0)
        .min_height(60.0)
        .show_inside(ui, |ui| {
            if mail.view == View::Waiting && waiting > 0 {
                ui.horizontal_wrapped(|ui| {
                    let hint = "Call the board and start its reply-packet upload, then choose \
                                the protocol it's using";
                    ui.add_enabled_ui(!around.uploads.is_empty(), |ui| {
                        ui.menu_button("Upload to the Board", |ui| {
                            for &kind in &around.uploads {
                                if ui.button(drop::protocol_name(kind)).clicked() {
                                    acts.push(Act::Upload(kind));
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text(hint)
                        .on_disabled_hover_text(hint);
                    });
                    if ui
                        .add_enabled(around.can_open, egui::Button::new("Save Reply Packet…"))
                        .on_hover_text("Save the .REP file, to upload it some other way")
                        .clicked()
                    {
                        acts.push(Act::SaveRep);
                    }
                    if ui
                        .button("Mark as Sent")
                        .on_hover_text("For a reply packet you uploaded yourself")
                        .clicked()
                    {
                        acts.push(Act::MarkSent);
                    }
                });
                ui.separator();
            }
            if mail.list.is_empty() {
                ui.weak(match mail.view {
                    View::Waiting => "Nothing to send. Reply to a message, or write a new one.",
                    View::Sent => "Nothing sent yet.",
                    _ => "No messages here.",
                });
            }
            let row_height = ui.spacing().interact_size.y;
            let mut area = egui::ScrollArea::vertical().auto_shrink(false);
            if around.reveal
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
                    // The row's subject, who and when (or where), and
                    // whether it's unread.
                    let (subject, who, when, unread) = match own {
                        Some(list) => {
                            let r = &list[i];
                            let to = format!("to {}", r.to);
                            (r.subject.as_str(), to, area_name(r.conference), false)
                        }
                        None => {
                            let m = &packet.messages[i];
                            let unread = !board.is_read(m.conference, m.number);
                            (m.subject.as_str(), m.from.clone(), m.when.as_str(), unread)
                        }
                    };
                    ui.horizontal(|ui| {
                        // A dot for an unread message (drawn: the font
                        // has no such character).
                        let side = ui.text_style_height(&egui::TextStyle::Body);
                        let (dot, mark) =
                            ui.allocate_exact_size(egui::vec2(side * 0.6, side), Sense::hover());
                        if unread {
                            let colour = ui.visuals().strong_text_color();
                            ui.painter().circle_filled(dot.center(), side * 0.2, colour);
                            mark.on_hover_text("Unread");
                        }
                        let subject = match subject {
                            "" => "(no subject)",
                            s => s,
                        };
                        let mut text = egui::RichText::new(subject);
                        if unread {
                            text = text.strong();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(when);
                            ui.label(who);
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
        if let Some(draft) = draft {
            return compose(ui, draft, board, acts);
        }
        let head = |ui: &mut egui::Ui, lines: &[(&str, &str)]| {
            egui::Grid::new("mail-head").num_columns(2).show(ui, |ui| {
                for (name, value) in lines {
                    ui.weak(*name);
                    ui.add(egui::Label::new(*value).selectable(true).truncate());
                    ui.end_row();
                }
            });
            ui.separator();
        };
        if let Some(r) = mail.reply_shown() {
            if mail.view == View::Waiting {
                ui.horizontal(|ui| {
                    if ui.button("Edit Reply").clicked() {
                        acts.push(Act::EditReply);
                    }
                    if ui.button("Delete Reply").clicked() {
                        acts.push(Act::DeleteReply);
                    }
                });
            }
            let private = if r.private { ", private" } else { "" };
            let place = format!("{}{private}", area_name(r.conference));
            head(
                ui,
                &[("To", &r.to), ("Subject", &r.subject), ("In", &place)],
            );
            text_pane(ui, &r.body);
            return;
        }
        let Some(m) = mail.message_shown() else {
            ui.weak(if mail.own() {
                "Choose one of your messages."
            } else {
                "Choose a message, or Next Unread."
            });
            return;
        };
        ui.horizontal(|ui| {
            if ui
                .button("Reply")
                .on_hover_text("Answer this message; it's sent with your next upload")
                .clicked()
            {
                acts.push(Act::Reply);
            }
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
        let private = if m.private { ", private" } else { "" };
        let sent = format!("{} in {}{private}", m.when, area_name(m.conference));
        head(
            ui,
            &[
                ("From", &m.from),
                ("To", &m.to),
                ("Subject", &m.subject),
                ("Sent", &sent),
            ],
        );
        text_pane(ui, &m.body);
    });
}

/// Which address-book entry calls the board, and Call (MAIL-04).
fn line_row(ui: &mut egui::Ui, board: &Board, around: &Around<'_>, acts: &mut Vec<Act>) {
    let entry = entry_for(around.book, &board.lines);
    ui.label("In the address book");
    let shown = match (entry, board.lines.first()) {
        (Some(e), _) => e.name.clone(),
        (None, Some(l)) => format!("{} (no entry)", l.at),
        (None, None) => "Not known".into(),
    };
    let combo = egui::ComboBox::from_id_salt("mail-line")
        .width(220.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(board.lines.is_empty(), "Not known")
                .clicked()
            {
                acts.push(Act::Line(None));
            }
            for (i, e) in around.book.iter().enumerate() {
                let current = entry.is_some_and(|c| std::ptr::eq(c, e));
                let row = ui.push_id(i, |ui| ui.selectable_label(current, &e.name));
                if row.inner.on_hover_text(e.target()).clicked() {
                    acts.push(Act::Line(Some(line_of(e))));
                }
            }
        });
    crate::theme::named(combo.response, "Address-book entry").on_hover_text(
        "The board this mail comes from. Its replies are offered on calls there, and not on \
         calls to other boards",
    );
    let can = entry.is_some() && around.can_call;
    if ui
        .add_enabled(can, egui::Button::new("Call"))
        .on_hover_text("Call the board, to send your replies and fetch new mail")
        .on_disabled_hover_text(if entry.is_some() {
            "Hang up first"
        } else {
            "Choose the board's address-book entry first"
        })
        .clicked()
        && let Some(e) = entry
    {
        acts.push(Act::Call(Box::new(e.clone())));
    }
}

/// The form a reply or new message is written in.
fn compose(ui: &mut egui::Ui, draft: &mut Draft, board: &Board, acts: &mut Vec<Act>) {
    let packet = &board.packet;
    let limit = if packet.long_fields {
        LONG_FIELD
    } else {
        SHORT_FIELD
    };
    let r = &mut draft.reply;
    ui.horizontal(|ui| {
        if ui
            .button("Keep to Send")
            .on_hover_text("Keep this message; it goes to the board with your next upload")
            .clicked()
        {
            acts.push(Act::KeepDraft);
        }
        if ui.button("Discard").clicked() {
            acts.push(Act::DiscardDraft);
        }
        ui.weak(format!("From {}", packet.bbs.user));
    });
    egui::Grid::new("mail-compose")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("In");
            let name = packet
                .conferences
                .iter()
                .find(|c| c.number == r.conference)
                .map_or_else(
                    || format!("Conference {}", r.conference),
                    |c| c.name.clone(),
                );
            let combo = egui::ComboBox::from_id_salt("mail-compose-area")
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for c in &packet.conferences {
                        ui.selectable_value(&mut r.conference, c.number, &c.name);
                    }
                });
            crate::theme::named(combo.response, "Conference");
            ui.end_row();
            ui.label("To");
            let to = ui.add(
                egui::TextEdit::singleline(&mut r.to)
                    .char_limit(limit)
                    .hint_text("Who it's for, or All")
                    .desired_width(320.0),
            );
            crate::theme::named(to, "To");
            ui.end_row();
            ui.label("Subject");
            let subject = ui.add(
                egui::TextEdit::singleline(&mut r.subject)
                    .char_limit(limit)
                    .hint_text(format!("Up to {limit} characters"))
                    .desired_width(320.0),
            );
            crate::theme::named(subject, "Subject");
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut r.private, "Private")
                .on_hover_text("Only the person it's to can read it, where the board allows");
            ui.end_row();
        });
    egui::ScrollArea::vertical()
        .id_salt("mail-compose-text")
        .auto_shrink(false)
        .show(ui, |ui| {
            let body = ui.add_sized(
                ui.available_size(),
                egui::TextEdit::multiline(&mut r.body)
                    .font(egui::TextStyle::Monospace)
                    .hint_text("Your message")
                    .desired_width(f32::INFINITY),
            );
            crate::theme::named(body, "Message");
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

    /// A message being written keeps the window on its board, and comes
    /// through that board's mail being read again.
    #[test]
    fn a_draft_stays_with_its_board() {
        let (mut mail, lib, dir) = opened("draft-board");
        let (mut bbs, conferences, messages) = sample();
        bbs.id = "OTHER".into();
        bbs.name = "Another board".into();
        let data = qwk(&bbs, &conferences, &messages, Extras::None);
        lib.import(&data, "OTHER.QWK", 0).unwrap();
        mail.new_message();
        mail.draft.as_mut().unwrap().reply.body = "Half written".into();
        mail.open_board(&lib, "OTHER");
        assert_eq!(mail.board.as_ref().unwrap().id, "VERT");
        assert_eq!(mail.error.as_deref(), Some(UNFINISHED));
        mail.reload(&lib);
        assert_eq!(mail.draft.as_ref().unwrap().reply.body, "Half written");
        mail.draft = None;
        mail.open_board(&lib, "OTHER");
        assert_eq!(mail.board.as_ref().unwrap().id, "OTHER");
        drop(mail);
        let _ = std::fs::remove_dir_all(dir);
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
