//! File transfers: starting, stepping and finishing XMODEM, YMODEM,
//! Punter, Multi-Punter, ZMODEM and Kermit, and saving what arrives.

use super::*;

impl App {
    pub(super) fn can_start_transfer(&mut self) -> bool {
        if !self.is_connected() {
            self.status = "Not connected.".into();
            return false;
        }
        self.transfer.is_none() && self.dialog.is_none() && self.paste.is_none()
    }

    /// Punter is a Commodore protocol; other machines don't offer it.
    pub(super) fn protocol_available(&mut self, kind: Kind) -> bool {
        if kind_available(kind, self.machine.punter_transfers()) {
            return true;
        }
        self.status = format!(
            "{} isn't available for the {}.",
            kind.protocol(),
            self.machine.name()
        );
        false
    }

    pub(super) fn start_receive(&mut self, kind: Kind) {
        if !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        self.rep_upload = None;
        let (t, out) = match kind {
            Kind::PunterReceive => Transfer::punter_receive(Instant::now()),
            Kind::MultiPunterReceive => {
                (Transfer::multi_punter_receive(Instant::now()), Vec::new())
            }
            Kind::ZmodemReceive => Transfer::zmodem_receive(Instant::now()),
            Kind::YmodemReceive => Transfer::ymodem_receive(false, Instant::now()),
            Kind::YmodemGReceive => Transfer::ymodem_receive(true, Instant::now()),
            Kind::KermitReceive => Transfer::kermit_receive(Instant::now()),
            _ => Transfer::xmodem_receive(Instant::now()),
        };
        self.status = t.progress_text();
        self.transfer = Some(t);
        self.saved_files.clear();
        self.save_error = None;
        self.send_raw(&out);
    }

    /// The BBS started a ZMODEM transfer (see [`Detector`]).
    pub(super) fn zmodem_autostart(&mut self, what: Autostart, rest: &[u8]) {
        self.zmodem_detect.reset();
        match what {
            Autostart::Download => {
                self.start_receive(Kind::ZmodemReceive);
                if let Some(t) = &mut self.transfer {
                    let out = t.on_bytes(rest, Instant::now());
                    self.send_raw(&out);
                }
            }
            // Needs the egui context for the file dialog; done in update().
            Autostart::Upload => self.zmodem_upload_wanted = true,
        }
    }

    /// Where ZMODEM downloads are saved.
    pub(super) fn download_dir(&self) -> PathBuf {
        self.config
            .download_dir
            .clone()
            .unwrap_or_else(downloads::default_dir)
    }

    /// Save the ZMODEM files that have finished arriving.
    pub(super) fn save_zmodem_files(&mut self) {
        let Some(t) = &mut self.transfer else { return };
        let files = t.take_files();
        if files.is_empty() {
            return;
        }
        self.saved_from = self.line();
        let dir = self.download_dir();
        for f in files {
            match downloads::save_unique(&dir, &f.name, &f.data) {
                Ok(path) => self.saved_files.push(path),
                Err(e) => self.keep_unsaved(&dir, f.name, f.data, &e),
            }
        }
    }

    /// Save the Multi-Punter files that have finished arriving.
    pub(super) fn save_punter_files(&mut self) {
        let Some(t) = &mut self.transfer else { return };
        let files = t.take_punter_files();
        if files.is_empty() {
            return;
        }
        self.saved_from = self.line();
        let dir = self.download_dir();
        for f in files {
            let name = downloads::petscii_file_name(&f.name, f.kind);
            match downloads::save_unique(&dir, &name, &f.data) {
                Ok(path) => self.saved_files.push(path),
                Err(e) => self.keep_unsaved(&dir, name, f.data, &e),
            }
        }
    }

    pub(super) fn choose_send_file(&mut self, ctx: &egui::Context, kind: Kind) {
        if !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        self.dialog = Some(if kind.is_batch_send() {
            dialogs::open_files(
                ctx,
                Purpose::SendBatch(kind),
                &format!("{}: choose the files to send", kind.protocol()),
            )
        } else {
            dialogs::open_file(ctx, Purpose::Send(kind), kind.label(), &[])
        });
    }

    /// Send `paths` as one batch: Multi-Punter, YMODEM or Kermit.
    pub(super) fn start_batch_send(&mut self, kind: Kind, paths: &[PathBuf]) {
        if paths.is_empty() || !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        self.rep_upload = None;
        let mut files = Vec::new();
        for path in paths {
            match std::fs::read(path) {
                Ok(data) => files.push((path.as_path(), data)),
                Err(e) => {
                    self.status = format!("{}: {e}", path.display());
                    return;
                }
            }
        }
        let now = Instant::now();
        let name = |path: &std::path::Path| {
            path.file_name()
                .map_or("file".into(), |n| n.to_string_lossy().into_owned())
        };
        let files = files.into_iter();
        let (t, out) = match kind {
            Kind::YmodemSend => {
                let files = files.map(|(path, data)| ymodem::OutgoingFile {
                    name: name(path),
                    data,
                });
                (Transfer::ymodem_send(files.collect(), now), Vec::new())
            }
            Kind::KermitSend => {
                let files = files.map(|(path, data)| kermit::OutgoingFile {
                    name: name(path),
                    data,
                });
                Transfer::kermit_send(files.collect(), now)
            }
            _ => {
                let files = files.map(|(path, data)| {
                    let (name, kind) = downloads::punter_name(path);
                    multi::OutgoingFile { name, kind, data }
                });
                Transfer::multi_punter_send(files.collect(), now)
            }
        };
        self.status = t.progress_text();
        self.transfer = Some(t);
        self.send_raw(&out);
    }

    pub(super) fn choose_save_received(&mut self, ctx: &egui::Context) {
        if self.received.is_none() || self.dialog.is_some() {
            return;
        }
        self.dialog = Some(dialogs::save_file(
            ctx,
            Purpose::SaveReceived,
            "Save Received As",
            self.received_name,
            &[],
        ));
    }

    pub(super) fn cancel_transfer(&mut self) {
        self.save_zmodem_files();
        self.save_punter_files();
        self.rep_upload = None;
        if let Some(mut t) = self.transfer.take() {
            let out = t.cancel();
            self.status = t.progress_text();
            self.send_raw(&out);
            self.drain_until = Some(Instant::now() + DRAIN_AFTER_ABORT);
        }
    }

    /// Start uploading the file at `path`.
    pub(super) fn start_send(&mut self, kind: Kind, path: &std::path::Path) {
        if kind.is_batch_send() {
            return self.start_batch_send(kind, &[path.to_path_buf()]);
        }
        if !self.protocol_available(kind) || !self.can_start_transfer() {
            return;
        }
        self.rep_upload = None;
        match std::fs::read(path) {
            Ok(data) => {
                let now = Instant::now();
                let (t, out) = match kind {
                    Kind::PunterSend => (
                        Transfer::punter_send(&data, punter_file_type(path), now),
                        Vec::new(),
                    ),
                    Kind::Xmodem1kSend => (Transfer::xmodem_send(data, true, now), Vec::new()),
                    Kind::ZmodemSend => {
                        let name = path
                            .file_name()
                            .map_or("upload".into(), |n| n.to_string_lossy().into_owned());
                        Transfer::zmodem_send(&name, data, now)
                    }
                    _ => (Transfer::xmodem_send(data, false, now), Vec::new()),
                };
                self.status = t.progress_text();
                self.transfer = Some(t);
                self.send_raw(&out);
            }
            Err(e) => self.status = format!("{}: {e}", path.display()),
        }
    }

    pub(super) fn save_received(&mut self, path: &std::path::Path) {
        let Some(data) = &self.received else { return };
        self.status = match std::fs::write(path, data) {
            Ok(()) => {
                if !self.saved_files.iter().any(|p| p == path) {
                    self.saved_files.push(path.to_path_buf());
                }
                self.open_with.offer();
                format!("Saved {} bytes to {}", data.len(), path.display())
            }
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    /// Drive the transfer's retry timer and handle completion.
    pub(super) fn step_transfer(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.zmodem_upload_wanted) && self.transfer.is_none() {
            // This board's mail replies (MAIL-03) are offered before a file
            // is asked for.
            let waiting = self.replies_to_offer();
            if waiting.is_empty() {
                self.choose_send_file(ctx, Kind::ZmodemSend);
            } else {
                self.windows.rep_offer = Some(waiting);
            }
        }
        self.save_zmodem_files();
        self.save_punter_files();
        let Some(t) = &mut self.transfer else { return };
        // While what was sent is still leaving, no answer is late.
        let line = self.session.as_ref().map_or(0, |s| s.conn.waiting());
        if line > 0 && line != std::mem::replace(&mut self.line_waiting, line) {
            t.still_sending(Instant::now());
        }
        // A stream is handed over as the line takes it.
        let mut out = Vec::new();
        while !t.streaming() || line + out.len() < ROOM {
            out.extend(t.poll(Instant::now()));
            if !t.streaming() {
                break;
            }
        }
        self.status = t.progress_text();
        let finished = t.is_finished();
        let wait = if t.streaming() { 10 } else { 200 };
        self.send_raw(&out);
        if !finished {
            ctx.request_repaint_after(Duration::from_millis(wait));
            return;
        }
        let t = self.transfer.take().expect("transfer");
        self.finish_transfer(t);
    }

    /// Open a folder in the file manager, saying so in the status bar if
    /// it can't.
    pub(super) fn open_folder(&mut self, dir: &std::path::Path) {
        if let Err(why) = crate::open_folder::open(dir) {
            self.status = why;
        }
    }

    /// A transfer has finished: report it, keep a received file.
    pub(super) fn finish_transfer(&mut self, t: Transfer) {
        self.status = t.progress_text();
        // Mail replies that reached the board are sent (MAIL-03).
        // A board that skips or refuses the file ends the transfer in order
        // too, and has nothing.
        let (replies_sent, replies_skipped) = match self.rep_upload.take() {
            Some(up) if t.status() == &Status::Complete && !t.kind().is_receive() => {
                if t.skipped() {
                    (None, true)
                } else {
                    (Some(up), false)
                }
            }
            _ => (None, false),
        };
        // Drain after an abort (packets in flight), and after any Punter
        // transfer: real CCGMS repeats its closing S/B / SYN codes, which
        // would otherwise print on the terminal.
        if t.status() != &Status::Complete
            || t.kind().is_punter()
            || t.kind().protocol() == "Zmodem"
        {
            self.drain_until = Some(Instant::now() + DRAIN_AFTER_ABORT);
        }
        let kind = t.kind();
        let batch = kind.is_batch_receive();
        if kind.is_receive() && t.status() == &Status::Complete && self.config.notify_downloads {
            // A batch says where its files went.
            let body = if batch {
                self.zmodem_summary(&t)
            } else {
                t.progress_text()
            };
            self.notify("Download finished".into(), body);
        }
        if batch {
            // Files were saved as they arrived (save_zmodem_files,
            // save_punter_files).
            self.status = self.zmodem_summary(&t);
            self.open_with.offer();
            return;
        }
        self.received_name = match t.file_type() {
            Some(punter::FILE_TYPE_SEQ) => "download.seq",
            _ => self.machine.download_name(),
        };
        if kind.is_receive()
            && let Some(data) = t.into_received(self.config.strip_xmodem_padding)
        {
            self.status = format!("{} received {} bytes", kind.protocol(), data.len());
            self.received = Some(data);
            self.saved_from = self.line();
            if self.config.prompt_after_receive {
                let ctx = self.ctx.clone();
                self.choose_save_received(&ctx);
            }
        }
        if let Some((id, went)) = replies_sent {
            self.replies_sent(&id, &went, self.line());
        }
        if replies_skipped {
            self.status = "The board didn't take the reply packet (it skipped the file): \
                           your replies are still waiting."
                .into();
        }
    }

    /// Status after a ZMODEM receive: what was saved where.
    pub(super) fn zmodem_summary(&self, t: &Transfer) -> String {
        let mut s = t.progress_text();
        match self.saved_files.as_slice() {
            [] => {}
            [one] => s = format!("{s} — saved {}", one.display()),
            many => {
                let dir = many[0].parent().unwrap_or(std::path::Path::new("."));
                s = format!("{s} — saved {} files in {}", many.len(), dir.display());
            }
        }
        if let Some(e) = &self.save_error {
            s = format!("{s} — could not save {e}");
        }
        s
    }
}
