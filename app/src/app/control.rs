//! The test-control commands (cargo feature `test-control`), answered on
//! the UI thread.

#![cfg(feature = "test-control")]

use super::*;

impl App {
    #[cfg(feature = "test-control")]
    pub(super) fn poll_control(&mut self) {
        let Some(rx) = &self.control else { return };
        let requests: Vec<_> = rx.try_iter().collect();
        for req in requests {
            let answer = self.control_command(&req.command);
            let _ = req.reply.send(answer);
        }
    }

    #[cfg(feature = "test-control")]
    pub(super) fn control_command(&mut self, command: &str) -> String {
        let mut words = command.splitn(3, ' ');
        let verb = words.next().unwrap_or("");
        let arg = words.next().unwrap_or("");
        let rest = words.next().unwrap_or("");
        match (verb, arg) {
            ("status", _) => format!(
                "status={}|line={}|rx={}|tx={}|active={}|transfer={}|received={}|paste={}|bells={}|log={}|find={}|drop={}|login={}|words={}|notifications={}|dial={}|full={}|notes={}|failure={}",
                self.status,
                self.session
                    .as_ref()
                    .map_or("none".into(), |s| s.line_mode()),
                self.rx,
                self.tx,
                self.active.len(),
                self.transfer.as_ref().map_or("none", |t| t.kind().label()),
                self.received.as_ref().map_or(0, Vec::len),
                self.paste
                    .as_ref()
                    .map_or("none".into(), |p| format!("{}/{}", p.sent(), p.len())),
                self.bells,
                self.log.as_ref().map_or("none".into(), |l| format!(
                    "{}:{}",
                    l.path().display(),
                    l.bytes()
                )),
                self.windows
                    .find
                    .as_ref()
                    .map_or("closed".into(), |f| f.summary()),
                self.windows
                    .dropped_file
                    .as_ref()
                    .map_or("none".into(), |p| p.display().to_string()),
                if self.login.is_some() {
                    "running"
                } else {
                    "none"
                },
                self.words_seen,
                self.notifications,
                if self.dial.is_some() {
                    "running"
                } else {
                    "none"
                },
                super::is_fullscreen(&self.ctx),
                if self.windows.show_notes {
                    "open"
                } else {
                    "closed"
                },
                self.windows
                    .failure
                    .as_ref()
                    .map_or("none", |f| f.why.as_str()),
            ),
            ("dial", list) => {
                // `dial 0,2,5`: as if those entries were ticked in the
                // dial queue window.
                let boards: Option<Vec<Entry>> = list
                    .split(',')
                    .map(|i| {
                        i.trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| self.config.address_book.get(i).cloned())
                    })
                    .collect();
                match boards {
                    Some(b) if !b.is_empty() => {
                        let ctx = self.ctx.clone();
                        self.start_dial(&ctx, b);
                        self.status.clone()
                    }
                    _ => "error: dial INDEX,INDEX…".into(),
                }
            }
            ("dial-setting", rounds) => match (rounds.parse(), rest.trim().parse()) {
                (Ok(r), Ok(p)) => {
                    self.config.dial_rounds = r;
                    self.config.dial_pause = p;
                    self.save_config();
                    "ok".into()
                }
                _ => "error: dial-setting ROUNDS PAUSE".into(),
            },
            ("hangup", _) => {
                self.hang_up();
                self.status.clone()
            }
            ("fullscreen", _) => {
                let ctx = self.ctx.clone();
                self.toggle_fullscreen(&ctx);
                "ok".into()
            }
            ("show", "notes") => {
                self.windows.show_notes = true;
                "ok".into()
            }
            ("show", "session-text") => {
                if self.windows.session_text.is_none() {
                    self.toggle_session_text();
                }
                "ok".into()
            }
            ("show", "palette") => {
                self.windows.show_palette = true;
                "ok".into()
            }
            ("show", "dial") => {
                self.open_dial_setup();
                "ok".into()
            }
            ("notes", _) => self
                .call_entry_index()
                .map_or("none".into(), |i| self.config.address_book[i].notes.clone()),
            ("macro", n) => match n.parse::<usize>() {
                Ok(n @ 1..=10) => {
                    self.run_macro(n - 1);
                    self.status.clone()
                }
                _ => "error: macro 1-10".into(),
            },
            ("setting", "macro") => {
                let (n, text) = rest.split_once(' ').unwrap_or((rest, ""));
                match n.parse::<usize>() {
                    Ok(n @ 1..=10) => {
                        self.config.macros.resize(login::MACROS, String::new());
                        self.config.macros[n - 1] = text.replace("\\n", "\n");
                        self.save_config();
                        "ok".into()
                    }
                    _ => "error: setting macro N TEXT".into(),
                }
            }
            ("setting", "notify-words") => {
                self.config.notify_words = rest.to_string();
                self.save_config();
                "ok".into()
            }
            ("find", _) => {
                let text = command.split_once(' ').map_or("", |(_, t)| t);
                self.open_find();
                if let Some(f) = &mut self.windows.find {
                    f.query = text.to_string();
                }
                self.find_step(None);
                self.windows
                    .find
                    .as_ref()
                    .map_or(String::new(), |f| f.summary())
            }
            ("find-step", dir) => {
                self.find_step(Some(if dir == "newer" {
                    find::Direction::Newer
                } else {
                    find::Direction::Older
                }));
                let sel = self.selection.map(|s| s.ordered().0);
                format!(
                    "{}|at={}",
                    self.windows
                        .find
                        .as_ref()
                        .map_or(String::new(), |f| f.summary()),
                    sel.map_or("none".into(), |p| format!("{},{}", p.row, p.gap))
                )
            }
            ("find-close", _) => {
                self.close_find();
                "ok".into()
            }
            ("mail", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.open_packet(std::path::Path::new(path));
                self.status.clone()
            }
            ("mail-next", _) => self.mail_next_unread(),
            ("mail-view", view) => self.mail_view(view),
            ("mail-reply", _) => {
                let text = command.split_once(' ').map(|(_, t)| t);
                self.mail_reply(text)
            }
            ("drop", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.file_dropped(PathBuf::from(path));
                self.status.clone()
            }
            ("drop-send", proto) => {
                let kind = match proto {
                    "xmodem" => Some(Kind::XmodemSend),
                    "xmodem1k" => Some(Kind::Xmodem1kSend),
                    "punter" => Some(Kind::PunterSend),
                    "zmodem" => Some(Kind::ZmodemSend),
                    _ => None,
                };
                self.send_dropped(kind);
                self.status.clone()
            }
            ("window", w) => match (w.parse::<f32>(), rest.parse::<f32>()) {
                (Ok(w), Ok(h)) => {
                    self.ctx
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w, h)));
                    "ok".into()
                }
                _ => format!(
                    "size={:?}|maximized={}",
                    self.config.window_size, self.config.window_maximized
                ),
            },
            ("art", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.open_art(std::path::Path::new(path));
                self.status.clone()
            }
            ("png", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.save_png(std::path::Path::new(path));
                self.status.clone()
            }
            ("baud", rate) => {
                if let Ok(b) = rate.parse() {
                    self.config.baud = b;
                }
                format!(
                    "baud={}|queued={}",
                    self.config.baud,
                    self.display_queue.len()
                )
            }
            ("quit", _) => {
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                "ok".into()
            }
            ("log-sessions", on) => {
                self.config.log_sessions = on == "on";
                if !rest.is_empty() {
                    self.config.log_dir = Some(PathBuf::from(rest));
                }
                self.save_config();
                "ok".into()
            }
            ("bell", mode) => {
                if !mode.is_empty() {
                    self.config.bell = mode.to_string();
                }
                self.config.bell.clone()
            }
            ("screen", _) => {
                let rows = self.screen.viewport_rows();
                let text = self.machine.export(&rows, ExportFormat::Text);
                String::from_utf8_lossy(&text).trim_end().replace('\n', "|")
            }
            ("recv", "xmodem") => {
                self.start_receive(Kind::XmodemReceive);
                self.status.clone()
            }
            ("recv", "punter") => {
                self.start_receive(Kind::PunterReceive);
                self.status.clone()
            }
            ("recv", "multi") => {
                self.start_receive(Kind::MultiPunterReceive);
                self.status.clone()
            }
            ("recv", "ymodem" | "ymodem-g") => {
                self.start_receive(if arg == "ymodem" {
                    Kind::YmodemReceive
                } else {
                    Kind::YmodemGReceive
                });
                self.status.clone()
            }
            ("send-ymodem" | "send-kermit", _) => {
                let paths: Vec<PathBuf> = command
                    .split_once(' ')
                    .map_or("", |(_, p)| p)
                    .split('|')
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from)
                    .collect();
                let kind = if verb == "send-ymodem" {
                    Kind::YmodemSend
                } else {
                    Kind::KermitSend
                };
                self.start_batch_send(kind, &paths);
                self.status.clone()
            }
            ("send-multi", _) => {
                let paths: Vec<PathBuf> = command
                    .split_once(' ')
                    .map_or("", |(_, p)| p)
                    .split('|')
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from)
                    .collect();
                self.start_batch_send(Kind::MultiPunterSend, &paths);
                self.status.clone()
            }
            ("saved", _) => self
                .saved_files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("|"),
            ("recv", "kermit") => {
                self.start_receive(Kind::KermitReceive);
                self.status.clone()
            }
            ("recv", "zmodem") => {
                self.start_receive(Kind::ZmodemReceive);
                self.status.clone()
            }
            ("send", proto) => {
                let kind = match proto {
                    "punter" => Kind::PunterSend,
                    "xmodem1k" => Kind::Xmodem1kSend,
                    "zmodem" => Kind::ZmodemSend,
                    _ => Kind::XmodemSend,
                };
                self.start_send(kind, std::path::Path::new(rest));
                self.status.clone()
            }
            ("save", path) => {
                let full = if rest.is_empty() {
                    path.to_string()
                } else {
                    format!("{path} {rest}")
                };
                self.save_received(std::path::Path::new(&full));
                self.status.clone()
            }
            ("paste", _) => {
                // `paste TEXT`: like Paste to BBS with TEXT on the clipboard;
                // `\n` in TEXT is a line break.
                let text = format!("{arg} {rest}").trim_end().replace("\\n", "\n");
                self.start_paste(&text);
                self.status.clone()
            }
            ("type", _) => {
                let hex = format!("{arg} {rest}");
                let bytes: Result<Vec<u8>, _> = hex
                    .split_whitespace()
                    .map(|h| u8::from_str_radix(h, 16))
                    .collect();
                match bytes {
                    Ok(b) => {
                        self.send(&b);
                        format!("sent {}", b.len())
                    }
                    Err(e) => format!("error: {e}"),
                }
            }
            ("buffer-load", _) | ("buffer-save", _) | ("import", _) => {
                let path = std::path::PathBuf::from([arg, rest].join(" ").trim());
                match verb {
                    "buffer-load" => self.load_buffer(&path),
                    "buffer-save" => self.save_buffer(&path),
                    _ => self.import_entry(&path),
                }
                self.status.clone()
            }
            ("export", index) => match index.parse() {
                Ok(i) => {
                    self.export_entries(ExportScope::Entry(i), std::path::Path::new(rest));
                    self.status.clone()
                }
                Err(e) => format!("error: {e}"),
            },
            ("export-machine", id) => {
                let m = machines::resolve(id);
                self.export_entries(ExportScope::Machine(m), std::path::Path::new(rest));
                self.status.clone()
            }
            ("export-all", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.export_entries(ExportScope::All, std::path::Path::new(path));
                self.status.clone()
            }
            ("book", _) => self
                .config
                .address_book
                .iter()
                .map(|e| format!("{}={}:{}", e.name, e.address, e.port))
                .collect::<Vec<_>>()
                .join("|"),
            ("book-import-list", _) => {
                let path = command.split_once(' ').map_or("", |(_, p)| p);
                self.open_list(std::path::Path::new(path));
                match &self.windows.import {
                    Some(l) => format!("boards={}", l.rows.len()),
                    None => self.status.clone(),
                }
            }
            ("import-list", _) => self.windows.import.as_ref().map_or("none".into(), |l| {
                l.rows
                    .iter()
                    .map(|r| {
                        format!(
                            "{}={},{},{}",
                            r.board.name,
                            r.machine,
                            r.chosen,
                            r.blocked.as_deref().unwrap_or("ok")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("|")
            }),
            ("import-filter", _) => match &mut self.windows.import {
                Some(l) => {
                    l.filter = command.split_once(' ').map_or("", |(_, f)| f).into();
                    format!("shown={}", l.shown().len())
                }
                None => "error: no list".into(),
            },
            ("import-tick", on) => match &mut self.windows.import {
                Some(l) => {
                    l.choose_shown(on != "off");
                    format!("chosen={}", l.chosen())
                }
                None => "error: no list".into(),
            },
            ("import-machine", machine) => match &mut self.windows.import {
                Some(l) => {
                    l.set_machine_of_chosen(machine);
                    format!("chosen={}", l.chosen())
                }
                None => "error: no list".into(),
            },
            ("import-add", _) => format!("added={}", self.finish_import()),
            ("prompt", _) => match &self.windows.prompt {
                None => "none".into(),
                Some(ssh_prompt::Prompt::HostKey {
                    kind,
                    board,
                    key,
                    old,
                    ..
                }) => {
                    let what = match kind {
                        ssh_prompt::KeyKind::Ssh => "hostkey",
                        ssh_prompt::KeyKind::Tls => "certificate",
                    };
                    format!("{what}|{board}|{key}|changed={}", old.is_some())
                }
                Some(ssh_prompt::Prompt::Login { user, failed, .. }) => {
                    format!("login|{user}|failed={failed}")
                }
            },
            ("hostkey", answer) => match self.answer_host_key(answer == "trust") {
                Ok(()) => "ok".into(),
                Err(e) => format!("error: {e}"),
            },
            ("login", user) => {
                let login = (user != "-cancel").then(|| (user.to_string(), rest.to_string()));
                match self.answer_login(login) {
                    Ok(()) => "ok".into(),
                    Err(e) => format!("error: {e}"),
                }
            }
            ("book-check", _) => {
                self.check_boards(None);
                "checking".into()
            }
            ("book-status", _) => self
                .config
                .address_book
                .iter()
                .map(|e| {
                    let status = self
                        .probe
                        .status(&e.host(), e.dial_port())
                        .map_or("unchecked".into(), |s| format!("{s:?}"));
                    let called = self
                        .config
                        .last_called(&e.address, e.port)
                        .map_or("never".into(), |t| t.to_string());
                    format!("{}={status},{called}", e.name)
                })
                .collect::<Vec<_>>()
                .join("|"),
            ("buffer", _) => format!("buffer={}", self.buffer.len()),
            ("book-new", _) => {
                self.windows.show_book = true;
                self.begin_edit(None);
                "editing new entry".into()
            }
            ("book-edit", index) => match index.parse() {
                Ok(i) => {
                    self.windows.show_book = true;
                    self.selected = i;
                    self.begin_edit(Some(i));
                    "editing".into()
                }
                Err(e) => format!("error: {e}"),
            },
            ("draft-set", field) => match self.draft_set(field, rest) {
                Ok(()) => "ok".into(),
                Err(e) => format!("error: {e}"),
            },
            ("draft-screen", _) => {
                self.draft_use_screen();
                "ok".into()
            }
            ("draft-save", _) => match self.save_draft() {
                Ok(i) => format!("saved {i}"),
                Err(e) => format!("error: {e}"),
            },
            ("draft-cancel", _) => {
                self.edit = None;
                "ok".into()
            }
            ("draft", _) => match &self.edit {
                Some(e) => format!(
                    "index={:?}|name={}|address={}|port={}|fg={}|bg={}|echo={}|screenshot={}",
                    e.index,
                    e.entry.name,
                    e.entry.address,
                    e.port,
                    e.entry.foreground,
                    e.entry.background,
                    e.entry.echo,
                    e.entry.screenshot.len()
                ),
                None => "none".into(),
            },
            ("book-delete", index) => match index.parse() {
                Ok(i) => {
                    self.delete_entry(i);
                    self.status.clone()
                }
                Err(e) => format!("error: {e}"),
            },
            ("book-move", index) => match index.parse() {
                Ok(i) => {
                    self.move_entry(i, rest == "up");
                    format!("selected={}", self.selected)
                }
                Err(e) => format!("error: {e}"),
            },
            ("confirm", "delete") => {
                self.windows.show_book = true;
                self.confirm = Some(Confirm::Delete(self.selected));
                "ok".into()
            }
            ("answer", choice) => {
                self.answer_confirm(choice);
                format!(
                    "confirm={:?}|show_book={}|editing={}",
                    self.confirm,
                    self.windows.show_book,
                    self.edit.is_some()
                )
            }
            ("close", "book") => {
                // as if the window's close button was clicked
                if self.edit.is_some() {
                    self.confirm = Some(Confirm::UnsavedEdits);
                } else {
                    self.windows.show_book = false;
                }
                format!("confirm={:?}", self.confirm)
            }
            ("select", "range") => {
                let n: Vec<usize> = rest
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect();
                if let [r0, g0, r1, g1] = n[..] {
                    self.selection = Some(Selection::new(Point::new(r0, g0), Point::new(r1, g1)));
                    "ok".into()
                } else {
                    "error: select range R0 G0 R1 G1".into()
                }
            }
            ("select", "word") => {
                let n: Vec<usize> = rest
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect();
                if let [r, c] = n[..] {
                    self.selection = Selection::word_at(&self.screen, r, c, |cell| {
                        machines::is_blank(self.machine.as_ref(), cell)
                    });
                    format!("{:?}", self.selection)
                } else {
                    "error: select word ROW COL".into()
                }
            }
            ("select", "screen") => {
                self.selection = Some(Selection::viewport(&self.screen));
                format!("{:?}", self.selection)
            }
            ("select", "none") => {
                self.selection = None;
                "ok".into()
            }
            // Reports what the copy commands would put on the clipboard,
            // without touching the user's clipboard.
            ("selection", "text") => self
                .selection_text()
                .map_or("none".into(), |t| t.replace('\n', "|")),
            ("selection", "petscii") => self.selection_native().map_or("none".into(), |b| {
                b.iter()
                    .map(|x| format!("{x:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
            ("selection", "seq") => {
                let path = std::path::PathBuf::from(rest);
                self.selection_seq = self.selection_native().unwrap_or_default();
                self.save_selection(&path);
                self.status.clone()
            }
            ("show", "book") => {
                self.windows.show_book = true;
                "ok".into()
            }
            ("show", "keys") => {
                self.windows.show_keys = true;
                "ok".into()
            }
            ("show", "settings") => {
                self.windows.show_settings = true;
                "ok".into()
            }
            ("settings-machine", id) => {
                // As if this machine was picked in Settings.
                self.settings_machine = Some(machines::resolve(id));
                self.settings_machine.unwrap_or_default().into()
            }
            ("close", "settings") => {
                self.windows.show_settings = false;
                "ok".into()
            }
            ("font", m) => {
                // `font MACHINE auto|builtin|PATH`: as if chosen in Settings.
                let m = machines::resolve(m);
                if rest.trim() == "auto" {
                    self.use_font_search(m);
                } else if rest.trim() == "builtin" {
                    self.use_builtin_font(m);
                } else {
                    self.choose_font(m, std::path::Path::new(rest.trim()));
                }
                format!(
                    "machine={}|font={}|note={}|error={}",
                    self.machine_id,
                    self.machine.font().is_some(),
                    self.font_info.long_note().replace('\n', " / "),
                    self.font_errors.get(m).map_or("none", String::as_str)
                )
            }
            ("charset", id) => {
                // As if connecting to an entry with this character set.
                self.apply_charset(id);
                format!(
                    "charset={}|font={}",
                    self.charset,
                    self.machine.font().map_or(0, |f| f.glyph_count())
                )
            }
            ("machine", id) => {
                // Switch profile without connecting (for testing).
                self.switch_machine(id);
                self.use_screen_size(None);
                let (fg, bg) = machines::default_colours(&self.machine_id);
                self.machine.set_default_background(bg);
                self.machine.set_default_foreground(fg);
                self.reset_screen();
                self.screen.set_background(bg);
                self.machine_id.clone()
            }
            ("feed", _) => {
                // `feed PATH`: draw a file's bytes as if received.
                let path = [arg, rest].join(" ");
                match std::fs::read(path.trim()) {
                    Ok(data) => {
                        machines::feed(self.machine.as_mut(), &data, &mut self.screen);
                        format!("fed {}", data.len())
                    }
                    Err(e) => format!("error: {e}"),
                }
            }
            ("select", index) => match index.parse() {
                Ok(i) => {
                    self.selected = i;
                    "ok".into()
                }
                Err(e) => format!("error: {e}"),
            },
            _ => format!("error: unknown command {command:?}"),
        }
    }
}
