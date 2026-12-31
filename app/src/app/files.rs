//! File dialogs and what they open or save: buffers, PNGs, art files
//! and address-book files.

use super::*;

impl App {
    pub(super) fn poll_dialog(&mut self) {
        let Some(result) = self.dialog.as_ref().and_then(|d| d.poll()) else {
            return;
        };
        let purpose = self.dialog.take().expect("dialog").purpose;
        if let Purpose::SendBatch(kind) = purpose {
            return self.start_batch_send(kind, &result);
        }
        let Some(path) = result.into_iter().next() else {
            return; // cancelled
        };
        match purpose {
            Purpose::Send(kind) => self.start_send(kind, &path),
            Purpose::SendBatch(_) => {}
            Purpose::SaveReceived => self.save_received(&path),
            Purpose::LoadBuffer => self.load_buffer(&path),
            Purpose::SaveBuffer => self.save_buffer(&path),
            Purpose::SaveSelection => self.save_selection(&path),
            Purpose::SavePng => self.save_png(&path),
            Purpose::SaveSessionText => self.save_session_text(&path),
            Purpose::OpenArt => self.open_art(&path),
            Purpose::OpenPacket => self.open_packet(&path),
            Purpose::SaveRep => self.save_rep(&path),
            Purpose::ImportEntry => self.import_entry(&path),
            Purpose::ImportList => self.open_list(&path),
            Purpose::Export(scope) => self.export_entries(scope, &path),
            Purpose::PickFont(m) => self.choose_font(m, &path),
            Purpose::PickDownloadDir => self.choose_download_dir(&path),
            Purpose::PickLogDir => self.choose_log_dir(&path),
            Purpose::SaveUnsaved => self.save_unsaved(&path),
            Purpose::PickProgram(group) => self.choose_program(group, &path),
        }
    }

    /// Open a file dialog unless one is already showing.
    pub(super) fn open_dialog(&mut self, ctx: &egui::Context, purpose: Purpose) {
        if self.dialog.is_some() {
            return;
        }
        use dialogs::CCGBBS_FILES;
        self.dialog = Some(match purpose {
            Purpose::LoadBuffer => {
                let f = self.machine.native_format();
                dialogs::open_file(
                    ctx,
                    purpose,
                    &format!("Load a {} into the buffer", f.file_kind),
                    &[(f.file_kind, f.extensions)],
                )
            }
            Purpose::SaveBuffer => {
                let f = self.machine.native_format();
                dialogs::save_file(
                    ctx,
                    purpose,
                    "Save Buffer As",
                    &format!("buffer.{}", f.extensions[0]),
                    &[(f.file_kind, f.extensions)],
                )
            }
            Purpose::ImportEntry => dialogs::open_file(
                ctx,
                purpose,
                "Import address-book entries (.ncbook or .ccgbbs)",
                &[dialogs::BOOK_FILES],
            ),
            Purpose::ImportList => dialogs::open_file(
                ctx,
                purpose,
                "Import a BBS list (syncterm.lst)",
                &[dialogs::BBS_LISTS],
            ),
            Purpose::OpenArt => dialogs::open_file(
                ctx,
                purpose,
                "Open a BBS art file",
                &[("BBS art", crate::art::EXTENSIONS)],
            ),
            Purpose::OpenPacket => dialogs::open_file(
                ctx,
                purpose,
                "Open a QWK mail packet",
                &[dialogs::QWK_FILES],
            ),
            Purpose::SaveRep => dialogs::save_file(
                ctx,
                purpose,
                "Save Reply Packet As",
                &self.rep_name(),
                &[("QWK reply packets", &["rep", "REP"])],
            ),
            Purpose::SavePng => dialogs::save_file(
                ctx,
                purpose,
                "Save screen as PNG",
                &format!("{}.png", file_stem(self.machine.name())),
                &[dialogs::PNG_FILES],
            ),
            Purpose::SaveSessionText => dialogs::save_file(
                ctx,
                purpose,
                "Save the session as text",
                &format!(
                    "{}.txt",
                    file_stem(self.session.as_ref().map_or("session", |s| s.name.as_str()))
                ),
                &[dialogs::TEXT_FILES],
            ),
            Purpose::PickDownloadDir => dialogs::pick_folder(
                ctx,
                purpose,
                "Choose the download folder",
                Some(self.download_dir()),
            ),
            Purpose::PickLogDir => dialogs::pick_folder(
                ctx,
                purpose,
                "Choose the session-log folder",
                Some(self.log_dir()),
            ),
            Purpose::PickProgram(_) => {
                dialogs::open_file(ctx, purpose, "Choose a program to open downloads in", &[])
            }
            Purpose::PickFont(m) => dialogs::open_file(
                ctx,
                purpose,
                match m {
                    "atari" => "Choose an Atari font (.fnt) or OS ROM",
                    "apple2" | "apple2-80" => "Choose an Apple II video ROM (2, 4 or 8 KiB)",
                    "atarist" => "Choose an Atari ST TOS ROM (or EmuTOS)",
                    "msx" | "msx-80" => "Choose an MSX BIOS ROM or a 2 KiB MSX font",
                    "ansi" => "Choose a PC font (.psf / .psf.gz, 8 pixels wide)",
                    "amiga" => "Choose a Kickstart ROM (for Topaz) or an Amiga font file",
                    "vic20" => "Choose a VIC-20 character ROM (4 KiB)",
                    "plus4" => "Choose a Plus/4 KERNAL ROM (16 KiB)",
                    "pet" | "pet80" => "Choose a PET character ROM (2 KiB)",
                    "c128" => "Choose a C128 character ROM (8 KiB)",
                    _ => "Choose a C64 character ROM (4 KiB)",
                },
                &[dialogs::ROM_FILES],
            ),
            Purpose::Export(scope) => {
                let (title, name, c64_entry) = match scope {
                    ExportScope::Entry(i) => {
                        let e = self.config.address_book.get(i);
                        (
                            "Export entry".to_string(),
                            e.map_or("entry".to_string(), |e| file_stem(&e.name)),
                            e.is_some_and(|e| machines::resolve(&e.machine) == "c64"),
                        )
                    }
                    ExportScope::Machine(m) => (
                        format!("Export all {} entries", machines::display_name(m)),
                        file_stem(machines::display_name(m)),
                        false,
                    ),
                    ExportScope::All => (
                        "Export the address book".to_string(),
                        "nightcarrier-address-book".to_string(),
                        false,
                    ),
                };
                // A single C64 entry defaults to .ccgbbs, which other C64
                // terminal programs read; everything else to .ncbook.
                let (ext, filters): (&str, &[dialogs::Filter]) = if c64_entry {
                    ("ccgbbs", &[CCGBBS_FILES, dialogs::NCBOOK_FILES])
                } else if matches!(scope, ExportScope::Entry(_)) {
                    ("ncbook", &[dialogs::NCBOOK_FILES, CCGBBS_FILES])
                } else {
                    ("ncbook", &[dialogs::NCBOOK_FILES])
                };
                dialogs::save_file(ctx, purpose, &title, &format!("{name}.{ext}"), filters)
            }
            _ => return,
        });
    }

    /// Show an art file (EDIT-11): on the machine its extension names (else
    /// the current one), straight away, with its SAUCE details. The bytes
    /// go in the Buffer too, so Replay draws it again at modem speed.
    pub(super) fn open_art(&mut self, path: &std::path::Path) {
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) => {
                self.status = format!("{}: {e}", path.display());
                return;
            }
        };
        let (art, sauce) = crate::art::split_sauce(&data);
        let art = art.to_vec();
        self.disconnect("");
        self.replay = None;
        if let Some(m) = crate::art::machine_for_file(path, &data) {
            self.switch_machine(m);
        }
        // Art is drawn at the machine's own size, not the last call's.
        self.use_screen_size(None);
        // Art may switch fonts as boards do (TERM-23).
        self.machine
            .set_font_source(machines::font_source(&self.config));
        self.reset_screen();
        if sauce.as_ref().is_some_and(|s| s.ice) && self.machine_id == "ansi" {
            self.machine.feed(b"\x1b[?33h", &mut self.screen);
        }
        machines::feed(self.machine.as_mut(), &art, &mut self.screen);
        self.machine.take_reply();
        self.active = art.clone();
        self.buffer = art;
        let name = path
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        self.status = match &sauce {
            Some(s) => format!("{name}: {}", s.summary()),
            None => format!("Opened {name} as {}", self.machine.name()),
        };
        self.art_info = sauce.map(|s| (name, s));
    }

    /// The SAUCE details of the art file shown.
    pub(super) fn art_window(&mut self, ctx: &egui::Context) {
        let Some((name, sauce)) = &self.art_info else {
            return;
        };
        let mut open = true;
        let mut replay = false;
        egui::Window::new(format!("Art: {name}"))
            .id(egui::Id::new("art-info"))
            .open(&mut open)
            .collapsible(true)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("art-grid").num_columns(2).show(ui, |ui| {
                    let date = sauce.date_text();
                    let width = sauce.width.map(|w| w.to_string()).unwrap_or_default();
                    for (label, value) in [
                        ("Title", sauce.title.as_str()),
                        ("Author", sauce.author.as_str()),
                        ("Group", sauce.group.as_str()),
                        ("Date", date.as_str()),
                        ("Width", width.as_str()),
                    ] {
                        if !value.is_empty() {
                            ui.label(label);
                            ui.label(value);
                            ui.end_row();
                        }
                    }
                    if sauce.ice {
                        ui.label("Colours");
                        ui.label("iCE (bright backgrounds)");
                        ui.end_row();
                    }
                });
                if sauce
                    .width
                    .is_some_and(|w| usize::from(w) > self.screen.cols())
                {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "Wider than the screen: lines wrap.",
                    );
                }
                for line in &sauce.comments {
                    ui.weak(line);
                }
                if ui.button("Replay at modem speed").clicked() {
                    replay = true;
                }
            });
        if replay {
            self.start_replay();
        }
        if !open {
            self.art_info = None;
        }
    }

    /// Save the screen as a PNG at the display scale (EDIT-10).
    pub(super) fn save_png(&mut self, path: &std::path::Path) {
        let scale = usize::from(self.config.scale_for(&self.machine_id));
        let Some(img) = crate::snapshot::render(&self.screen, self.machine.as_ref(), scale) else {
            self.status = "No font to draw the screen with.".into();
            return;
        };
        self.status = match std::fs::write(path, crate::snapshot::png(&img)) {
            Ok(()) => format!(
                "Saved the screen ({}×{}) to {}",
                img.width,
                img.height,
                path.display()
            ),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    pub(super) fn load_buffer(&mut self, path: &std::path::Path) {
        self.status = match std::fs::read(path) {
            Ok(data) => {
                let msg = format!(
                    "Loaded {} bytes into buffer from {}",
                    data.len(),
                    path.display()
                );
                self.buffer = data;
                msg
            }
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    pub(super) fn save_buffer(&mut self, path: &std::path::Path) {
        self.status = match std::fs::write(path, &self.buffer) {
            Ok(()) => format!(
                "Saved {} bytes of buffer to {}",
                self.buffer.len(),
                path.display()
            ),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    /// Add the entries in an `.ncbook` or `.ccgbbs` file, leaving out
    /// boards already in the address book.
    pub(super) fn import_entry(&mut self, path: &std::path::Path) {
        use nightcarrier_book::file;
        let parsed = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|s| file::read_entries(&s));
        let entries = match parsed {
            Ok(entries) => entries,
            Err(e) => {
                self.status = format!("{}: {e}", path.display());
                return;
            }
        };
        let single = (entries.len() == 1).then(|| entries[0].name.clone());
        let before = self.config.address_book.len();
        let result = file::add_entries(&mut self.config.address_book, entries);
        self.status = match (&single, result.added) {
            (Some(name), 1) => format!("Imported \"{name}\""),
            (Some(name), _) if result.duplicates == 1 => {
                format!("\"{name}\" is already in the address book")
            }
            _ => result.describe(),
        };
        if result.added > 0 {
            self.selected = before;
            self.preview = None;
            self.save_config();
        }
    }

    /// The entries an export of `scope` writes.
    pub(super) fn export_list(&self, scope: ExportScope) -> Vec<Entry> {
        let book = &self.config.address_book;
        match scope {
            ExportScope::Entry(i) => book.get(i).cloned().into_iter().collect(),
            ExportScope::Machine(m) => book
                .iter()
                .filter(|e| machines::resolve(&e.machine) == m)
                .cloned()
                .collect(),
            ExportScope::All => book.clone(),
        }
    }

    /// Write entries to `path`: one entry to a `.ccgbbs` path as `.ccgbbs`,
    /// anything else as an `.ncbook` address book.
    pub(super) fn export_entries(&mut self, scope: ExportScope, path: &std::path::Path) {
        let entries = self.export_list(scope);
        if entries.is_empty() {
            self.status = "Nothing to export.".into();
            return;
        }
        let ccgbbs = entries.len() == 1
            && path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("ccgbbs"));
        let text = if ccgbbs {
            entries[0].to_ccgbbs()
        } else {
            nightcarrier_book::file::to_ncbook(&entries)
        };
        self.status = match std::fs::write(path, text) {
            Ok(()) if entries.len() == 1 => {
                format!("Exported \"{}\" to {}", entries[0].name, path.display())
            }
            Ok(()) => format!("Exported {} entries to {}", entries.len(), path.display()),
            Err(e) => format!("{}: {e}", path.display()),
        };
    }
}
