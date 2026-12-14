//! Import boards from a public BBS list (`syncterm.lst`), choosing the
//! machine for each (BOOK-13).

use super::*;
use nightcarrier_book::lists::{ListedBoard, apply_guide, parse_syncterm};

/// A list being imported: its boards and what the user chose for each.
pub(super) struct ImportList {
    /// The file's name, for the window.
    pub source: String,
    pub rows: Vec<Row>,
    pub filter: String,
    /// The machine "Set machine" gives the chosen boards.
    pub bulk_machine: String,
    /// The guide's full listing read beside the list (BOOK-16): its file
    /// name and how many boards it gave a machine.
    pub guide: Option<(String, usize)>,
}

pub(super) struct Row {
    pub board: ListedBoard,
    pub machine: String,
    pub chosen: bool,
    /// Why it can't be added (already in the book, SSH, …), if so.
    pub blocked: Option<String>,
}

impl ImportList {
    /// The boards from `text`, checked against the current `book`.
    #[cfg(test)]
    pub fn new(source: String, text: &str, book: &[Entry]) -> ImportList {
        Self::with_guide(source, text, None, book)
    }

    /// As [`ImportList::new`], with the Telnet BBS Guide's full listing
    /// (`(file name, text)`) filling in machines the list doesn't give.
    pub fn with_guide(
        source: String,
        text: &str,
        guide: Option<(String, &str)>,
        book: &[Entry],
    ) -> ImportList {
        let mut boards = parse_syncterm(text);
        let guide = guide.map(|(name, full)| {
            let guessed = apply_guide(&mut boards, &nightcarrier_book::guide::parse_full(full));
            (name, guessed)
        });
        let have: std::collections::HashSet<String> = book
            .iter()
            .map(|e| nightcarrier_book::board_key(&e.address, e.port))
            .collect();
        let rows = boards
            .into_iter()
            .map(|board| {
                let blocked = if have.contains(&board.key()) {
                    Some("Already in the address book".to_string())
                } else {
                    board.importable().err()
                };
                Row {
                    machine: board.machine.unwrap_or("ansi").to_string(),
                    board,
                    chosen: false,
                    blocked,
                }
            })
            .collect();
        ImportList {
            source,
            rows,
            filter: String::new(),
            bulk_machine: "c64".into(),
            guide,
        }
    }

    /// Indices of the rows the filter shows.
    pub fn shown(&self) -> Vec<usize> {
        let f = self.filter.trim().to_lowercase();
        (0..self.rows.len())
            .filter(|&i| {
                let b = &self.rows[i].board;
                f.is_empty()
                    || [&b.name, &b.address, &b.comment]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&f))
            })
            .collect()
    }

    /// Choose (or un-choose) every shown board that can be added.
    pub fn choose_shown(&mut self, on: bool) {
        for i in self.shown() {
            let row = &mut self.rows[i];
            row.chosen = on && row.blocked.is_none();
        }
    }

    /// Give every chosen board `machine`.
    pub fn set_machine_of_chosen(&mut self, machine: &str) {
        for row in self.rows.iter_mut().filter(|r| r.chosen) {
            row.machine = machine.to_string();
        }
    }

    pub fn chosen(&self) -> usize {
        self.rows.iter().filter(|r| r.chosen).count()
    }

    /// The chosen boards as address-book entries.
    pub fn entries(&self) -> Vec<Entry> {
        self.rows
            .iter()
            .filter(|r| r.chosen && r.blocked.is_none())
            .map(|r| {
                let mut e = r.board.entry(&r.machine);
                (e.foreground, e.background) = machines::default_colours(&e.machine);
                e
            })
            .collect()
    }
}

impl App {
    /// Read a BBS list and open the import window.
    pub(super) fn open_list(&mut self, path: &std::path::Path) {
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => {
                self.status = format!("{}: {e}", path.display());
                return;
            }
        };
        let source = path
            .file_name()
            .map_or("list".into(), |n| n.to_string_lossy().into_owned());
        let guide = guide_beside(path);
        let list = ImportList::with_guide(
            source,
            &text,
            guide.as_ref().map(|(n, t)| (n.clone(), t.as_str())),
            &self.config.address_book,
        );
        if list.rows.is_empty() {
            self.status = format!(
                "{}: no boards found (is it a syncterm.lst?)",
                path.display()
            );
            return;
        }
        self.windows.import = Some(list);
    }

    /// Add the chosen boards to the address book and close the window.
    pub(super) fn finish_import(&mut self) -> usize {
        let Some(list) = self.windows.import.take() else {
            return 0;
        };
        let entries = list.entries();
        let added = entries.len();
        if added > 0 {
            self.selected = self.config.address_book.len();
            self.config.address_book.extend(entries);
            self.preview = None;
            self.save_config();
        }
        self.status = format!(
            "Added {added} board{} from {}",
            if added == 1 { "" } else { "s" },
            list.source
        );
        added
    }

    pub(super) fn import_window(&mut self, ctx: &egui::Context) {
        let Some(list) = &mut self.windows.import else {
            return;
        };
        let mut open = true;
        let mut finish = false;
        let mut cancel = false;
        egui::Window::new(format!("Import BBS list: {}", list.source))
            .id(egui::Id::new("import-list"))
            .open(&mut open)
            .collapsible(false)
            // In front of the Address Book it was opened from.
            .order(egui::Order::Foreground)
            .resizable(true)
            .default_size([760.0, 520.0])
            .min_width(600.0)
            .show(ctx, |ui| {
                let total = list.rows.len();
                let blocked = list.rows.iter().filter(|r| r.blocked.is_some()).count();
                ui.label(format!(
                    "{total} boards, {} of them can be added. Tick the ones you want \
                     and choose each one's machine: the list only says for some.",
                    total - blocked
                ));
                match &list.guide {
                    Some((name, n)) => ui.weak(format!(
                        "Machines for {n} more board{} guessed from {name}: the software each runs.",
                        if *n == 1 { "" } else { "s" }
                    )),
                    None => ui.weak(
                        "Tip: keep the Telnet BBS Guide's full_….txt beside the list (both are \
                         in its zip) and NightCarrier guesses each board's machine from it.",
                    ),
                };
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    crate::theme::named(
                        ui.add(
                            egui::TextEdit::singleline(&mut list.filter)
                                .hint_text("Filter…")
                                .desired_width(220.0),
                        ),
                        "Filter the list",
                    );
                    if ui.button("Tick all shown").clicked() {
                        list.choose_shown(true);
                    }
                    if ui.button("Untick all shown").clicked() {
                        list.choose_shown(false);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Machine for the ticked boards:");
                    book::machine_combo(ui, "import-bulk-machine", &mut list.bulk_machine);
                    if ui
                        .add_enabled(list.chosen() > 0, egui::Button::new("Set"))
                        .clicked()
                    {
                        let m = list.bulk_machine.clone();
                        list.set_machine_of_chosen(&m);
                    }
                });
                ui.separator();
                let shown = list.shown();
                let row_h = ui.spacing().interact_size.y + 4.0;
                let list_h = (ui.available_height() - 50.0).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("import-rows")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, shown.len(), |ui, range| {
                        for &i in &shown[range] {
                            let row = &mut list.rows[i];
                            ui.horizontal(|ui| {
                                ui.set_min_height(row_h - 4.0);
                                let ok = row.blocked.is_none();
                                ui.add_enabled(ok, egui::Checkbox::without_text(&mut row.chosen));
                                let name = cell(ui, 220.0, egui::Label::new(&row.board.name));
                                let hover = match (
                                    row.board.comment.as_str(),
                                    row.board.software.as_str(),
                                ) {
                                    ("", "") => String::new(),
                                    (c, "") => c.to_string(),
                                    ("", s) => format!("Runs {s}"),
                                    (c, s) => format!("{c}\nRuns {s}"),
                                };
                                if !hover.is_empty() {
                                    name.on_hover_text(hover);
                                }
                                let address = format!("{}:{}", row.board.address, row.board.port);
                                cell(
                                    ui,
                                    200.0,
                                    egui::Label::new(egui::RichText::new(address).weak()),
                                );
                                match &row.blocked {
                                    Some(why) => {
                                        ui.weak(why);
                                    }
                                    None => book::machine_combo(
                                        ui,
                                        &format!("import-machine-{i}"),
                                        &mut row.machine,
                                    ),
                                }
                            });
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    let n = list.chosen();
                    let label = format!("Add {n} board{}", if n == 1 { "" } else { "s" });
                    finish = ui.add_enabled(n > 0, egui::Button::new(label)).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if finish {
            self.finish_import();
        } else if cancel || !open {
            self.windows.import = None;
        }
    }
}

/// The Telnet BBS Guide's full listing (`full_*.txt`) in the same folder
/// as `list`, if there is one: its file name and text. The newest wins.
fn guide_beside(list: &std::path::Path) -> Option<(String, String)> {
    let dir = list.parent()?;
    let newest = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.starts_with("full_") && n.ends_with(".txt")
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
    let bytes = std::fs::read(newest.path()).ok()?;
    Some((
        newest.file_name().to_string_lossy().into_owned(),
        String::from_utf8_lossy(&bytes).into_owned(),
    ))
}

/// A left-aligned column `width` wide; a longer label is cut short with "…".
fn cell(ui: &mut egui::Ui, width: f32, label: egui::Label) -> egui::Response {
    let height = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(
        vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.add(label.truncate())
        },
    )
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "[One]\nAddress=one.example.org\nConnectionType=Telnet\n\
        [Two]\nAddress=two.example.org\nPort=6400\nConnectionType=Raw\nScreenMode=C64\n\
        [Three (SSH)]\nAddress=three.example.org\nConnectionType=SSH\n\
        [Mine]\nAddress=MINE.example.org\nPort=23\nConnectionType=Telnet\n";

    #[test]
    fn choosing_and_adding() {
        let book = vec![Entry::new("Mine", "mine.example.org", 23)];
        let mut list = ImportList::new("syncterm.lst".into(), LIST, &book);
        assert_eq!(list.rows.len(), 4);
        assert_eq!(list.rows[0].machine, "ansi");
        assert_eq!(list.rows[1].machine, "c64");
        assert!(list.rows[2].blocked.is_none(), "SSH can be added");
        assert!(list.rows[3].blocked.is_some(), "already in the book");

        list.filter = "TWO".into();
        assert_eq!(list.shown(), [1]);
        list.filter.clear();
        list.choose_shown(true);
        assert_eq!(list.chosen(), 3, "blocked boards stay unticked");

        list.rows[0].chosen = false;
        list.set_machine_of_chosen("c128");
        assert_eq!(list.rows[0].machine, "ansi");
        assert_eq!(list.rows[1].machine, "c128");

        list.rows[0].chosen = true;
        list.rows[2].chosen = false;
        let entries = list.entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].machine, "ansi");
        assert!(entries[0].telnet);
        assert_eq!(
            (entries[0].foreground, entries[0].background),
            machines::default_colours("ansi")
        );
        assert_eq!(entries[1].machine, "c128");
        assert!(!entries[1].telnet);
        assert_eq!(entries[1].port, 6400);
    }

    #[test]
    fn guide_beside_the_list() {
        let dir = std::env::temp_dir().join(format!("nc-guide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("syncterm.lst");
        std::fs::write(&list, LIST).unwrap();
        assert!(guide_beside(&list).is_none(), "no full listing yet");
        std::fs::write(
            dir.join("full_Dec_26.txt"),
            "----------------------------------------\n ONE\n Telnet: one.example.org\n\
              Software: Image BBS   Total Nodes: 1\n",
        )
        .unwrap();
        let (name, text) = guide_beside(&list).unwrap();
        assert_eq!(name, "full_Dec_26.txt");
        let list = ImportList::with_guide("syncterm.lst".into(), LIST, Some((name, &text)), &[]);
        assert_eq!(list.rows[0].machine, "c64", "Image BBS");
        assert_eq!(list.rows[1].machine, "c64", "the list's own screen mode");
        assert_eq!(list.rows[2].machine, "ansi", "not in the guide");
        assert_eq!(list.guide, Some(("full_Dec_26.txt".into(), 1)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
