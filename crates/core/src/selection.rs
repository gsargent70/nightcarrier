//! Text selection over a [`Screen`]'s rows (history included).
//!
//! A selection runs in reading order from one point to another, like a
//! normal terminal: partial first and last rows, whole rows in between.
//! Points sit *between* cells (`gap` 0..=cols), so a pointer snaps to the
//! nearest character boundary — the boundary is at a cell's centre.

use crate::{Cell, Row, Screen};

/// A position between cells: row index (absolute) and gap index, where gap
/// `n` lies just left of column `n`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub row: usize,
    pub gap: usize,
}

impl Point {
    pub fn new(row: usize, gap: usize) -> Self {
        Point { row, gap }
    }

    /// The point under a pointer at `(x, y)` relative to row `first_row`'s
    /// top-left corner, for cells of `cell_w`×`cell_h`. The gap rounds to the
    /// nearest boundary (cell centre), and is clamped to `0..=cols`.
    pub fn from_pixels(
        x: f32,
        y: f32,
        first_row: usize,
        cell_w: f32,
        cell_h: f32,
        cols: usize,
    ) -> Self {
        let row = first_row as f32 + (y / cell_h).floor();
        let gap = (x / cell_w).round().clamp(0.0, cols as f32);
        Point {
            row: row.max(0.0) as usize,
            gap: gap as usize,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Where the drag started.
    pub anchor: Point,
    /// Where it is now.
    pub head: Point,
}

impl Selection {
    pub fn new(anchor: Point, head: Point) -> Self {
        Selection { anchor, head }
    }

    /// The same selection after `rows` rows were dropped from the start of
    /// the screen's history, or `None` if part of it was dropped.
    pub fn shifted_up(self, rows: usize) -> Option<Selection> {
        let up = |p: Point| p.row.checked_sub(rows).map(|row| Point { row, ..p });
        Some(Selection::new(up(self.anchor)?, up(self.head)?))
    }

    /// `(start, end)` in reading order.
    pub fn ordered(&self) -> (Point, Point) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Selected cell columns `[from, to)` on `row`, if any.
    pub fn span(&self, row: usize, cols: usize) -> Option<(usize, usize)> {
        let (s, e) = self.ordered();
        if row < s.row || row > e.row {
            return None;
        }
        let from = if row == s.row { s.gap } else { 0 };
        let to = if row == e.row { e.gap } else { cols };
        (from < to.min(cols)).then_some((from, to.min(cols)))
    }

    /// The selected cells, one [`Row`] per screen row (separator rows come
    /// back empty).
    pub fn extract(&self, screen: &Screen) -> Vec<Row> {
        let (s, e) = self.ordered();
        let cols = screen.cols();
        (s.row..=e.row)
            .map(|r| {
                let Some(row) = screen.row(r).filter(|row| !row.separator) else {
                    return Row::default();
                };
                let (from, to) = self.span(r, cols).unwrap_or((0, 0));
                let len = row.cells.len();
                Row {
                    cells: row.cells[from.min(len)..to.min(len)].to_vec(),
                    separator: false,
                }
            })
            .collect()
    }

    /// The word around column `col` of `row`: the run of non-blank cells.
    /// `None` if that cell is blank. `blank` is the machine's word on that:
    /// a space's code differs between them.
    pub fn word_at(
        screen: &Screen,
        row: usize,
        col: usize,
        blank: impl Fn(&Cell) -> bool,
    ) -> Option<Selection> {
        let cells = &screen.row(row)?.cells;
        if cells.get(col).is_none_or(&blank) {
            return None;
        }
        let start = cells[..col].iter().rposition(&blank).map_or(0, |i| i + 1);
        let end = cells[col..]
            .iter()
            .position(&blank)
            .map_or(cells.len(), |i| col + i);
        Some(Selection::new(Point::new(row, start), Point::new(row, end)))
    }

    /// The whole viewport of `screen`.
    pub fn viewport(screen: &Screen) -> Selection {
        let v = screen.viewport();
        Selection::new(Point::new(v.start, 0), Point::new(v.end - 1, screen.cols()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(lines: &[&str]) -> Screen {
        let mut s = Screen::new(10, 4, false);
        for (i, l) in lines.iter().enumerate() {
            if i > 0 {
                s.line_feed();
                s.carriage_return();
            }
            for b in l.bytes() {
                s.put(Cell {
                    code: b as u32,
                    ..Cell::EMPTY
                });
            }
        }
        s
    }

    fn text(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                r.cells
                    .iter()
                    .map(|c| {
                        if c.is_empty() {
                            ' '
                        } else {
                            c.code as u8 as char
                        }
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn shifting_up_follows_dropped_rows() {
        let s = Selection::new(Point::new(10, 2), Point::new(12, 5));
        assert_eq!(
            s.shifted_up(4),
            Some(Selection::new(Point::new(6, 2), Point::new(8, 5)))
        );
        assert_eq!(s.shifted_up(11), None);
    }

    #[test]
    fn pointer_snaps_at_cell_centre() {
        // 8 px cells: column 1 spans 8..16 with its centre at 12, so the
        // boundary flips from gap 1 to gap 2 at x = 12.
        assert_eq!(Point::from_pixels(11.0, 0.0, 0, 8.0, 8.0, 10).gap, 1);
        assert_eq!(Point::from_pixels(12.5, 0.0, 0, 8.0, 8.0, 10).gap, 2);
        assert_eq!(Point::from_pixels(-5.0, 0.0, 0, 8.0, 8.0, 10).gap, 0);
        assert_eq!(Point::from_pixels(999.0, 0.0, 0, 8.0, 8.0, 10).gap, 10);
        assert_eq!(Point::from_pixels(0.0, 17.0, 5, 8.0, 8.0, 10).row, 7);
    }

    #[test]
    fn single_row_either_direction() {
        let s = screen(&["HELLO WORL"]);
        let fwd = Selection::new(Point::new(0, 1), Point::new(0, 4));
        let back = Selection::new(Point::new(0, 4), Point::new(0, 1));
        assert_eq!(text(&fwd.extract(&s)), ["ELL"]);
        assert_eq!(text(&back.extract(&s)), ["ELL"]);
        assert_eq!(fwd.span(0, 10), Some((1, 4)));
        assert_eq!(fwd.span(1, 10), None);
    }

    #[test]
    fn multi_row_stream() {
        let s = screen(&["ABCDEF", "GHIJ", "KLMNOP"]);
        let sel = Selection::new(Point::new(0, 4), Point::new(2, 2));
        assert_eq!(text(&sel.extract(&s)), ["EF", "GHIJ", "KL"]);
        assert_eq!(sel.span(1, 10), Some((0, 10)));
    }

    #[test]
    fn empty_and_word() {
        let s = screen(&["GO TO BED"]);
        let blank = |c: &Cell| c.is_empty() || c.code == 0x20;
        assert!(Selection::new(Point::new(0, 3), Point::new(0, 3)).is_empty());
        let w = Selection::word_at(&s, 0, 4, blank).unwrap();
        assert_eq!(text(&w.extract(&s)), ["TO"]);
        assert!(Selection::word_at(&s, 0, 2, blank).is_none(), "blank cell");
        let w = Selection::word_at(&s, 0, 8, blank).unwrap();
        assert_eq!(text(&w.extract(&s)), ["BED"]);
    }

    #[test]
    fn separator_rows_come_back_empty() {
        let mut s = screen(&["OLD"]);
        s.clear();
        s.put(Cell {
            code: b'N' as u32,
            ..Cell::EMPTY
        });
        let sel = Selection::new(Point::new(0, 0), Point::new(2, 1));
        assert_eq!(text(&sel.extract(&s)), ["OLD", "", "N"]);
    }
}
