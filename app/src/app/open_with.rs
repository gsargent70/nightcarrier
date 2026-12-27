//! Offering a finished download to the program its files open in
//! (XFER-13): a button in the status bar, Transfer > Open Downloaded File, and
//! which programs, in Settings.

use super::*;
use crate::open_with::{self, GROUPS, Program};

/// How long the status bar offers a download.
const OFFER: Duration = Duration::from_secs(60);
/// The most of a file's name a button shows.
const NAME: usize = 24;

/// What's found once and kept, as looking for programs reads the disk.
#[derive(Default)]
pub(super) struct OpenWith {
    /// Each group's program, once looked for.
    programs: Option<Vec<Option<Program>>>,
    /// Until when the status bar offers the last download.
    offer_until: Option<Instant>,
}

impl OpenWith {
    /// The files of a download are all saved: offer them.
    pub(super) fn offer(&mut self) {
        // A program may have been installed since the last one.
        self.programs = None;
        self.offer_until = Some(Instant::now() + OFFER);
    }

    /// A download is on offer.
    pub(super) fn offering(&self) -> bool {
        self.offer_until.is_some_and(|until| Instant::now() < until)
    }

    pub(super) fn withdraw(&mut self) {
        self.offer_until = None;
    }

    /// Look for the programs again.
    pub(super) fn look_again(&mut self) {
        self.programs = None;
    }
}

impl App {
    fn programs(&mut self) -> &[Option<Program>] {
        let config = &self.config;
        self.open_with.programs.get_or_insert_with(|| {
            GROUPS
                .iter()
                .map(|g| open_with::program(g, config))
                .collect()
        })
    }

    /// The last download's files that a program here opens.
    fn openable(&mut self) -> Vec<(PathBuf, Program)> {
        if self.transfer.is_some() || self.saved_files.is_empty() || !open_with::available() {
            return Vec::new();
        }
        let files = self.saved_files.clone();
        let programs = self.programs();
        files
            .into_iter()
            .filter_map(|file| {
                let group = open_with::group_of(&file)?;
                let i = GROUPS.iter().position(|g| g.id == group.id)?;
                Some((file, programs[i].clone()?))
            })
            .collect()
    }

    fn open_download(&mut self, file: &std::path::Path, program: &Program) {
        self.open_with.withdraw();
        self.status = match open_with::open(program, file) {
            Ok(()) => format!("Opening {} in {}", file_name(file), program.name),
            Err(why) => why,
        };
    }

    /// The status bar's button, for a minute after a download.
    pub(super) fn open_offer(&mut self, ui: &mut egui::Ui) {
        let Some(until) = self.open_with.offer_until else {
            return;
        };
        let now = Instant::now();
        if now >= until {
            self.open_with.withdraw();
            return;
        }
        let files = self.openable();
        let mut open = None;
        match files.as_slice() {
            [] => return,
            [(file, program)] => {
                let label = format!("Open {} in {}", short_name(file), program.name);
                if ui
                    .button(label)
                    .on_hover_text(file.display().to_string())
                    .clicked()
                {
                    open = Some(0);
                }
            }
            many => {
                ui.menu_button("Open download", |ui| open = file_list(ui, many));
            }
        }
        ui.separator();
        ui.ctx().request_repaint_after(until - now);
        if let Some(i) = open {
            let (file, program) = &files[i];
            self.open_download(file, program);
        }
    }

    /// Transfer > Open Downloaded File: the last download's files.
    pub(super) fn open_download_menu(&mut self, ui: &mut egui::Ui) {
        let files = self.openable();
        if files.is_empty() {
            ui.add_enabled(false, egui::Button::new("Open Downloaded File"))
                .on_disabled_hover_text(if open_with::available() {
                    "The last download's files, when one opens in a program chosen in \
                     Settings, under Transfers"
                } else {
                    "A Flatpak can't start other programs: use Open Download Folder"
                });
            return;
        }
        let mut open = None;
        ui.menu_button("Open Downloaded File", |ui| open = file_list(ui, &files));
        if let Some(i) = open {
            let (file, program) = &files[i];
            self.open_download(file, program);
            ui.close();
        }
    }

    /// Settings: each kind of file's program. Returns the group whose
    /// "Choose…" was clicked.
    pub(super) fn open_with_settings(
        &mut self,
        ui: &mut egui::Ui,
        changed: &mut bool,
    ) -> Option<&'static str> {
        let mut pick = None;
        if !open_with::available() {
            ui.label("Open with");
            ui.weak("A Flatpak can't start other programs");
            ui.end_row();
            return None;
        }
        for (i, group) in GROUPS.iter().enumerate() {
            let program = self.programs()[i].clone();
            ui.label(group.name)
                .on_hover_text(format!(".{}", group.extensions.join("  .")));
            ui.horizontal(|ui| {
                match &program {
                    Some(p) => ui
                        .label(format!("Open in {}", p.name))
                        .on_hover_text(p.path.display().to_string()),
                    None => ui.weak("No program found"),
                };
                let choose = ui.button("Choose…");
                let choose = crate::theme::named(choose, &format!("Program for {}", group.name));
                if choose.clicked() {
                    pick = Some(group.id);
                }
                if self.config.open_with.contains_key(group.id)
                    && ui.button("Find automatically").clicked()
                {
                    self.config.open_with.remove(group.id);
                    self.open_with.look_again();
                    *changed = true;
                }
            });
            ui.end_row();
        }
        pick
    }

    pub(super) fn choose_program(&mut self, group: &str, path: &std::path::Path) {
        self.config
            .open_with
            .insert(group.to_string(), path.to_path_buf());
        self.open_with.look_again();
        self.save_config();
        if let Some(g) = GROUPS.iter().find(|g| g.id == group) {
            self.status = format!("{} will open in {}", g.name, path.display());
        }
    }
}

/// A menu's list of files; the one clicked.
fn file_list(ui: &mut egui::Ui, files: &[(PathBuf, Program)]) -> Option<usize> {
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for (i, (file, program)) in files.iter().enumerate() {
                if ui
                    .button(format!("{} in {}", short_name(file), program.name))
                    .on_hover_text(file.display().to_string())
                    .clicked()
                {
                    clicked = Some(i);
                    ui.close();
                }
            }
        });
    clicked
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// A file's name, a long one cut in the middle so its extension shows.
fn short_name(path: &std::path::Path) -> String {
    let name: Vec<char> = file_name(path).chars().collect();
    if name.len() <= NAME {
        return name.into_iter().collect();
    }
    let end = NAME / 2 - 1;
    let start: String = name[..NAME - end - 1].iter().collect();
    let tail: String = name[name.len() - end..].iter().collect();
    format!("{start}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_keeps_its_ends() {
        let short = |s: &str| short_name(std::path::Path::new(s));
        assert_eq!(short("/d/game.prg"), "game.prg");
        let long = short("/d/a very long name for a disk image.d64");
        assert_eq!(long, "a very long …k image.d64");
        assert_eq!(long.chars().count(), NAME);
        assert!(short(&"é".repeat(60)).chars().count() <= NAME);
    }
}
