//! Find in scrollback (EDIT-09): a bar above the terminal that searches
//! every row kept, newest first, and selects each match.

use nightcarrier_core::{Point, Selection};

use super::*;

/// One match: `len` cells from `col` on absolute row `row`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Match {
    pub row: usize,
    pub col: usize,
    pub len: usize,
}

impl Match {
    pub fn selection(self) -> Selection {
        Selection::new(
            Point::new(self.row, self.col),
            Point::new(self.row, self.col + self.len),
        )
    }
}

/// Which way to step through the matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    /// Up the scrollback, towards older text.
    Older,
    /// Down, towards newer text.
    Newer,
}

#[derive(Default)]
pub(super) struct Find {
    pub query: String,
    /// The query the matches below were found for.
    searched: String,
    pub matches: Vec<Match>,
    /// The match shown, as an index into `matches`.
    pub current: Option<usize>,
    /// Put the cursor in the text field on the next frame.
    pub focus: bool,
}

impl Find {
    /// The rows were moved up by `rows` (old history dropped).
    pub fn shift_up(&mut self, rows: usize) {
        let current = self.current.map(|i| self.matches[i]);
        self.matches.retain(|m| m.row >= rows);
        for m in &mut self.matches {
            m.row -= rows;
        }
        self.current = current.and_then(|c| {
            self.matches
                .iter()
                .position(|m| m.row + rows == c.row && m.col == c.col)
        });
    }

    /// "3 of 12", "No matches" or nothing.
    pub fn summary(&self) -> String {
        if self.searched.is_empty() {
            String::new()
        } else if self.matches.is_empty() {
            "No matches".into()
        } else {
            match self.current {
                Some(i) => format!("{} of {}", i + 1, self.matches.len()),
                None => format!("{} matches", self.matches.len()),
            }
        }
    }
}

/// Every place `query` appears (ignoring case), in order. Text is read
/// cell by cell as the machine shows it in a plain-text copy, so matches
/// never span two rows.
pub(super) fn search(screen: &Screen, machine: &dyn Machine, query: &str) -> Vec<Match> {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let needle: Vec<char> = query.chars().map(lower).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (row, r) in screen.rows().iter().enumerate() {
        let text: Vec<char> = r
            .cells
            .iter()
            .map(|c| {
                if c.is_empty() {
                    ' '
                } else {
                    lower(machine.fallback_char(c))
                }
            })
            .collect();
        let mut col = 0;
        while col + needle.len() <= text.len() {
            if text[col..col + needle.len()] == needle[..] {
                found.push(Match {
                    row,
                    col,
                    len: needle.len(),
                });
                col += needle.len();
            } else {
                col += 1;
            }
        }
    }
    found
}

/// The match to show after `current` going `dir`, wrapping round.
fn step(count: usize, current: Option<usize>, dir: Direction) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (current, dir) {
        (None, _) => count - 1,
        (Some(0), Direction::Older) => count - 1,
        (Some(i), Direction::Older) => i - 1,
        (Some(i), Direction::Newer) => (i + 1) % count,
    })
}

impl App {
    /// Open the find bar (Alt+F), or put the cursor back in it.
    pub(super) fn open_find(&mut self) {
        let find = self.windows.find.get_or_insert_with(Find::default);
        find.focus = true;
    }

    pub(super) fn close_find(&mut self) {
        self.windows.find = None;
    }

    /// Search again if the query changed, then show the next match `dir`.
    /// A new query starts at the newest match.
    pub(super) fn find_step(&mut self, dir: Option<Direction>) {
        let Some(find) = &mut self.windows.find else {
            return;
        };
        let current = find.current.map(|i| find.matches[i]);
        let fresh = find.searched != find.query;
        find.matches = search(&self.screen, self.machine.as_ref(), &find.query);
        find.searched = find.query.clone();
        // Keep our place in the (possibly grown) list.
        find.current = if fresh {
            None
        } else {
            current.and_then(|c| find.matches.iter().position(|m| *m == c))
        };
        find.current = match dir {
            Some(d) => step(find.matches.len(), find.current, d),
            None if fresh => step(find.matches.len(), None, Direction::Older),
            None => find.current,
        };
        match find.current.map(|i| find.matches[i]) {
            Some(m) => {
                self.selection = Some(m.selection());
                self.scroll_to_row = Some(m.row);
            }
            None if fresh => self.selection = None,
            None => {}
        }
    }

    /// The find bar, above the terminal.
    pub(super) fn find_bar(&mut self, ctx: &egui::Context) {
        let Some(find) = &mut self.windows.find else {
            return;
        };
        let mut go = None;
        let mut close = false;
        egui::TopBottomPanel::top("find-bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Find");
                let field = crate::theme::named(
                    ui.add(
                        egui::TextEdit::singleline(&mut find.query)
                            .hint_text("Text in the scrollback")
                            .desired_width(240.0),
                    ),
                    "Find",
                );
                if std::mem::take(&mut find.focus) {
                    field.request_focus();
                }
                if field.changed() {
                    go = Some(None);
                }
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let back = ui.input(|i| i.modifiers.shift);
                    go = Some(Some(if back {
                        Direction::Newer
                    } else {
                        Direction::Older
                    }));
                    field.request_focus();
                }
                if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
                if ui
                    .button("Older")
                    .on_hover_text("Older match (Enter)")
                    .clicked()
                {
                    go = Some(Some(Direction::Older));
                }
                if ui
                    .button("Newer")
                    .on_hover_text("Newer match (Shift+Enter)")
                    .clicked()
                {
                    go = Some(Some(Direction::Newer));
                }
                ui.label(find.summary());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").on_hover_text("Esc").clicked() {
                        close = true;
                    }
                });
            });
        });
        if close {
            self.close_find();
        } else if let Some(dir) = go {
            self.find_step(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightcarrier_core::Cell;

    fn screen_with(lines: &[&str]) -> Screen {
        let mut s = Screen::new(20, 5, false);
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                s.line_feed();
                s.carriage_return();
            }
            for ch in line.chars() {
                s.put(Cell {
                    code: ch as u32,
                    ..Cell::default()
                });
            }
        }
        s
    }

    #[test]
    fn finds_every_match_ignoring_case() {
        let ansi = machines::new_machine("ansi");
        let s = screen_with(&["Hello there", "say HELLO", "nothing", "hellohello"]);
        let m = search(&s, ansi.as_ref(), "hello");
        let at: Vec<_> = m.iter().map(|m| (m.row, m.col)).collect();
        assert_eq!(at, [(0, 0), (1, 4), (3, 0), (3, 5)]);
        assert!(m.iter().all(|m| m.len == 5));
        assert!(search(&s, ansi.as_ref(), "").is_empty());
        assert!(search(&s, ansi.as_ref(), "zebra").is_empty());
        assert_eq!(search(&s, ansi.as_ref(), "o t").len(), 1, "spaces match");
    }

    #[test]
    fn steps_wrap_round_starting_at_the_newest() {
        assert_eq!(step(0, None, Direction::Older), None);
        assert_eq!(step(3, None, Direction::Older), Some(2));
        assert_eq!(step(3, Some(2), Direction::Older), Some(1));
        assert_eq!(step(3, Some(0), Direction::Older), Some(2));
        assert_eq!(step(3, Some(2), Direction::Newer), Some(0));
        assert_eq!(step(3, Some(0), Direction::Newer), Some(1));
    }

    #[test]
    fn dropped_rows_move_matches_up() {
        let mut f = Find {
            matches: vec![
                Match {
                    row: 1,
                    col: 0,
                    len: 2,
                },
                Match {
                    row: 5,
                    col: 3,
                    len: 2,
                },
            ],
            current: Some(1),
            searched: "ab".into(),
            ..Find::default()
        };
        f.shift_up(2);
        assert_eq!(f.matches.len(), 1);
        assert_eq!((f.matches[0].row, f.current), (3, Some(0)));
        assert_eq!(f.summary(), "1 of 1");
    }
}
