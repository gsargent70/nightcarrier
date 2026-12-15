//! Scrollback screen model.
//!
//! The model is an ever-growing list of rows. The *viewport* is `height` rows
//! starting at `top`; cursor movement is confined to it. When the cursor moves
//! below the viewport, the viewport slides down and earlier rows become
//! history.
//!
//! In *fixed* mode the history is discarded after every batch, giving the
//! behaviour of a real fixed-size screen.

use std::ops::Range;

use crate::{Cell, Row};

#[derive(Clone, Debug)]
pub struct Screen {
    rows: Vec<Row>,
    /// Rows dropped from the start of the history so far (see
    /// [`Screen::MAX_HISTORY`]).
    dropped: u64,
    cols: usize,
    height: usize,
    top: usize,
    row: usize,
    col: usize,
    fixed: bool,
    background: u8,
}

impl Screen {
    pub fn new(cols: usize, height: usize, fixed: bool) -> Self {
        assert!(cols > 0 && height > 0, "screen must be at least 1×1");
        Screen {
            rows: Vec::new(),
            dropped: 0,
            cols,
            height,
            top: 0,
            row: 0,
            col: 0,
            fixed,
            background: 0,
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn is_fixed(&self) -> bool {
        self.fixed
    }
    pub fn top(&self) -> usize {
        self.top
    }
    /// Absolute cursor position `(row, col)`.
    pub fn cursor(&self) -> (usize, usize) {
        (self.row, self.col)
    }
    pub fn background(&self) -> u8 {
        self.background
    }
    pub fn set_background(&mut self, colour: u8) {
        self.background = colour;
    }

    /// Materialised rows (history plus viewport, possibly fewer than
    /// [`Screen::total_rows`]).
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    pub fn row(&self, index: usize) -> Option<&Row> {
        self.rows.get(index)
    }
    /// Number of displayable rows: history plus a full viewport.
    pub fn total_rows(&self) -> usize {
        self.rows.len().max(self.top + self.height)
    }
    pub fn viewport(&self) -> Range<usize> {
        self.top..self.top + self.height
    }
    /// Cloned rows of the viewport, padded to `height` rows.
    pub fn viewport_rows(&self) -> Vec<Row> {
        self.viewport()
            .map(|i| self.rows.get(i).cloned().unwrap_or_default())
            .collect()
    }

    /// Erase everything, including history.
    pub fn reset(&mut self) {
        self.rows.clear();
        self.top = 0;
        self.row = 0;
        self.col = 0;
    }

    fn ensure_row(&mut self, r: usize) -> &mut Row {
        if self.rows.len() <= r {
            self.rows.resize_with(r + 1, Row::default);
        }
        &mut self.rows[r]
    }

    /// Mutable access to a cell, materialising the row and any cells to its left.
    pub fn cell_mut(&mut self, r: usize, c: usize) -> &mut Cell {
        let row = self.ensure_row(r);
        if row.cells.len() <= c {
            row.cells.resize(c + 1, Cell::EMPTY);
        }
        &mut row.cells[c]
    }

    /// Write a cell at the cursor and advance it (wrapping at the right edge).
    pub fn put(&mut self, cell: Cell) {
        let (r, c) = (self.row, self.col);
        *self.cell_mut(r, c) = cell;
        self.cursor_right();
    }

    /// Cursor down one row; slides the viewport when at its bottom.
    pub fn line_feed(&mut self) {
        if self.row - self.top >= self.height - 1 {
            self.top += 1;
        }
        self.row += 1;
    }

    pub fn carriage_return(&mut self) {
        self.col = 0;
    }

    pub fn cursor_up(&mut self) {
        if self.row > self.top {
            self.row -= 1;
        }
    }

    pub fn cursor_right(&mut self) {
        self.col += 1;
        if self.col >= self.cols {
            self.line_feed();
            self.col = 0;
        }
    }

    pub fn cursor_left(&mut self) {
        if self.col == 0 {
            self.col = self.cols - 1;
            self.cursor_up();
        } else {
            self.col -= 1;
        }
    }

    pub fn home(&mut self) {
        self.row = self.top;
        self.col = 0;
    }

    /// Move the cursor to a viewport-relative position (clamped).
    pub fn goto(&mut self, row: usize, col: usize) {
        self.row = self.top + row.min(self.height - 1);
        self.col = col.min(self.cols - 1);
    }

    /// Backspace-delete: step left (wrapping to the previous row unless at
    /// the top-left of the viewport) and remove the cell there, shifting the
    /// rest of the row left.
    pub fn delete_back(&mut self) {
        if self.col == 0 {
            if self.row == self.top {
                return;
            }
            self.row -= 1;
            self.col = self.cols - 1;
        } else {
            self.col -= 1;
        }
        let (r, c) = (self.row, self.col);
        let row = self.ensure_row(r);
        if c < row.cells.len() {
            row.cells.remove(c);
        }
    }

    /// Insert a blank cell at the cursor, shifting the rest of the row right.
    pub fn insert_blank(&mut self) {
        let (r, c, cols) = (self.row, self.col, self.cols);
        let row = self.ensure_row(r);
        if row.cells.len() < c {
            row.cells.resize(c, Cell::EMPTY);
        }
        row.cells.insert(c, Cell::EMPTY);
        row.cells.truncate(cols);
    }

    /// Delete the cell at the cursor, shifting the rest of the row left.
    pub fn delete_char(&mut self) {
        let (r, c) = (self.row, self.col);
        let row = self.ensure_row(r);
        if c < row.cells.len() {
            row.cells.remove(c);
        }
    }

    /// Delete the cursor's row: rows below it in the viewport move up and a
    /// blank row appears at the bottom. The cursor moves to column 0.
    pub fn delete_line(&mut self) {
        let bottom = self.top + self.height - 1;
        self.ensure_row(bottom);
        self.rows.remove(self.row);
        self.rows.insert(bottom, Row::default());
        self.col = 0;
    }

    /// Insert a blank row at the cursor: it and the rows below move down and
    /// the viewport's bottom row is lost. The cursor moves to column 0.
    pub fn insert_line(&mut self) {
        let bottom = self.top + self.height - 1;
        self.ensure_row(bottom);
        self.rows.remove(bottom);
        self.rows.insert(self.row, Row::default());
        self.col = 0;
    }

    /// Scroll viewport rows `top..=bottom` up one: row `top` is lost and a
    /// blank row appears at `bottom`. Nothing goes into the history, and the
    /// cursor doesn't move. (A scroll region, e.g. ANSI `DECSTBM`.)
    pub fn scroll_region_up(&mut self, top: usize, bottom: usize) {
        let bottom = bottom.min(self.height - 1);
        if top > bottom {
            return;
        }
        let (t, b) = (self.top + top, self.top + bottom);
        self.ensure_row(b);
        self.rows.remove(t);
        self.rows.insert(b, Row::default());
    }

    /// Scroll viewport rows `top..=bottom` down one: row `bottom` is lost
    /// and a blank row appears at `top`. The cursor doesn't move.
    pub fn scroll_region_down(&mut self, top: usize, bottom: usize) {
        let bottom = bottom.min(self.height - 1);
        if top > bottom {
            return;
        }
        let (t, b) = (self.top + top, self.top + bottom);
        self.ensure_row(b);
        self.rows.remove(b);
        self.rows.insert(t, Row::default());
    }

    /// Clear screen.
    ///
    /// Scrollback mode: nothing is erased. A separator row is placed after
    /// the last non-empty row and the viewport restarts below it.
    /// Fixed mode: all cells are erased and the cursor goes home.
    pub fn clear(&mut self) {
        if self.fixed {
            for row in &mut self.rows {
                row.cells.clear();
                row.separator = false;
            }
            self.top = 0;
            self.row = 0;
            self.col = 0;
            return;
        }
        let mut i = self.rows.len();
        while i > 0 {
            let r = &self.rows[i - 1];
            if !r.cells.is_empty() || r.separator {
                break;
            }
            i -= 1;
        }
        self.rows.truncate(i);
        self.ensure_row(i).separator = true;
        self.top = i + 1;
        self.row = self.top;
        self.col = 0;
    }

    /// Apply `f` to every materialised cell in the viewport (all rows in
    /// fixed mode). Used for retroactive changes such as a C64 charset switch.
    pub fn for_each_viewport_cell_mut(&mut self, mut f: impl FnMut(&mut Cell)) {
        let start = if self.fixed { 0 } else { self.top };
        for row in self.rows.iter_mut().skip(start) {
            row.cells.iter_mut().for_each(&mut f);
        }
    }

    /// Most rows of scrollback history kept; older ones are dropped, in
    /// steps of [`Screen::DROP_STEP`], so a long or flooding session can't
    /// use unbounded memory (about 64 MiB at 80 columns).
    pub const MAX_HISTORY: usize = 100_000;
    pub const DROP_STEP: usize = 1_000;

    /// How many rows have been dropped from the start of the history (in
    /// fixed mode, every row that scrolled off). Absolute row numbers
    /// (e.g. a selection) shift down by the change.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Call after each batch of input. In fixed mode, discards rows that
    /// scrolled above the viewport; in scrollback mode, history beyond
    /// [`Screen::MAX_HISTORY`] rows.
    pub fn end_batch(&mut self) {
        let drop = if self.fixed {
            self.top
        } else if self.top >= Self::MAX_HISTORY + Self::DROP_STEP {
            self.top - Self::MAX_HISTORY
        } else {
            0
        };
        if drop == 0 {
            return;
        }
        self.rows.drain(..drop.min(self.rows.len()));
        self.row -= drop;
        self.top -= drop;
        self.dropped += drop as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(code: u32) -> Cell {
        Cell {
            code,
            ..Cell::EMPTY
        }
    }

    fn codes(s: &Screen, r: usize) -> Vec<u32> {
        s.rows()
            .get(r)
            .map_or(vec![], |row| row.cells.iter().map(|c| c.code).collect())
    }

    #[test]
    fn delete_char_shifts_left() {
        let mut s = Screen::new(10, 3, false);
        for c in [1, 2, 3] {
            s.put(ch(c));
        }
        s.goto(0, 1);
        s.delete_char();
        assert_eq!(codes(&s, 0), vec![1, 3]);
    }

    #[test]
    fn delete_and_insert_line_stay_in_viewport() {
        let mut s = Screen::new(4, 3, false);
        for c in [1, 2, 3] {
            s.put(ch(c));
            s.carriage_return();
            if c < 3 {
                s.line_feed();
            }
        }
        s.goto(1, 2);
        s.delete_line();
        assert_eq!(
            (codes(&s, 0), codes(&s, 1), codes(&s, 2)),
            (vec![1], vec![3], vec![])
        );
        assert_eq!(s.cursor(), (1, 0));
        s.goto(0, 0);
        s.insert_line();
        assert_eq!(
            (codes(&s, 0), codes(&s, 1), codes(&s, 2)),
            (vec![], vec![1], vec![3])
        );
        assert_eq!(s.rows().len(), 3);
    }

    #[test]
    fn wraps_at_right_edge() {
        let mut s = Screen::new(4, 3, false);
        for i in 1..=5 {
            s.put(ch(i));
        }
        assert_eq!(s.cursor(), (1, 1));
        assert_eq!(s.rows()[0].cells.len(), 4);
        assert_eq!(s.rows()[1].cells[0].code, 5);
    }

    #[test]
    fn viewport_slides_into_history() {
        let mut s = Screen::new(4, 3, false);
        for _ in 0..5 {
            s.line_feed();
        }
        assert_eq!(s.cursor(), (5, 0));
        assert_eq!(s.top(), 3);
        assert_eq!(s.total_rows(), 6);
    }

    #[test]
    fn cursor_up_stops_at_viewport_top() {
        let mut s = Screen::new(4, 3, false);
        for _ in 0..5 {
            s.line_feed();
        }
        for _ in 0..10 {
            s.cursor_up();
        }
        assert_eq!(s.cursor(), (3, 0));
    }

    #[test]
    fn clear_in_scrollback_inserts_separator() {
        let mut s = Screen::new(4, 3, false);
        s.put(ch(1));
        s.line_feed();
        s.line_feed();
        s.clear();
        assert_eq!(s.rows().len(), 2);
        assert!(s.rows()[1].separator);
        assert_eq!(s.cursor(), (2, 0));
        assert_eq!(s.top(), 2);
        assert_eq!(s.rows()[0].cells[0].code, 1, "history is kept");
    }

    #[test]
    fn clear_in_fixed_mode_erases() {
        let mut s = Screen::new(4, 3, true);
        s.put(ch(1));
        s.clear();
        assert!(s.rows().iter().all(|r| r.cells.is_empty()));
        assert_eq!(s.cursor(), (0, 0));
    }

    #[test]
    fn scrollback_history_is_capped() {
        let mut s = Screen::new(4, 2, false);
        let limit = Screen::MAX_HISTORY + Screen::DROP_STEP;
        for n in 0..limit + 5 {
            s.put(ch(n as u32 + 1));
            s.carriage_return();
            s.line_feed();
        }
        s.end_batch();
        assert_eq!(s.top(), Screen::MAX_HISTORY);
        assert_eq!(s.dropped(), (limit + 4 - Screen::MAX_HISTORY) as u64);
        // The newest rows are kept, in order, and the cursor still works.
        let last = s.rows()[s.top() - 1].cells[0].code;
        assert_eq!(last, limit as u32 + 4);
        assert_eq!(s.cursor().0 - s.top(), 1);
        assert!(s.rows().len() <= s.top() + 2);
    }

    #[test]
    fn fixed_mode_drops_history() {
        let mut s = Screen::new(4, 3, true);
        s.put(ch(1));
        for _ in 0..4 {
            s.line_feed();
        }
        s.put(ch(2));
        s.end_batch();
        assert_eq!(s.top(), 0);
        assert_eq!(s.cursor(), (2, 2));
        // The rows that scrolled off are counted, so absolute row numbers
        // (selection, find, the screen reader) follow the text.
        assert_eq!(s.dropped(), 2);
        assert!(
            s.rows()
                .iter()
                .all(|r| r.cells.first().map(|c| c.code) != Some(1))
        );
    }

    #[test]
    fn delete_back_wraps_and_shifts() {
        let mut s = Screen::new(4, 3, false);
        for i in 1..=6 {
            s.put(ch(i));
        }
        // cursor at (1,2); delete twice -> removes 6 then 5, then wraps to remove 4
        s.delete_back();
        s.delete_back();
        s.delete_back();
        assert_eq!(s.cursor(), (0, 3));
        assert_eq!(
            s.rows()[0].cells.iter().map(|c| c.code).collect::<Vec<_>>(),
            [1, 2, 3]
        );
    }

    #[test]
    fn delete_back_at_viewport_origin_is_noop() {
        let mut s = Screen::new(4, 3, false);
        s.delete_back();
        assert_eq!(s.cursor(), (0, 0));
    }

    #[test]
    fn insert_shifts_right_and_truncates() {
        let mut s = Screen::new(4, 3, false);
        for i in 1..=3 {
            s.put(ch(i));
        }
        s.home();
        s.insert_blank();
        let codes: Vec<_> = s.rows()[0].cells.iter().map(|c| c.code).collect();
        assert_eq!(codes, [0, 1, 2, 3]);
        s.insert_blank();
        let codes: Vec<_> = s.rows()[0].cells.iter().map(|c| c.code).collect();
        assert_eq!(codes, [0, 0, 1, 2]);
    }
}
