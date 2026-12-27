//! Rectangles: of pixels, and of text cells.

use crate::Font;

/// A rectangle of pixels. The right and bottom edges are the first pixels outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }

    pub const fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }

    pub const fn center(self) -> (i32, i32) {
        (self.x.saturating_add(self.w / 2), self.y.saturating_add(self.h / 2))
    }

    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    /// True if the other one lies inside with every pixel. An empty one lies nowhere.
    pub const fn covers(self, other: Rect) -> bool {
        !other.is_empty()
            && other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    /// What both have in common; empty if that is nothing.
    pub fn intersect(self, other: Rect) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let w = self.right().min(other.right()).saturating_sub(x).max(0);
        let h = self.bottom().min(other.bottom()).saturating_sub(y).max(0);
        Self { x, y, w, h }
    }

    /// Smaller by so many pixels on every side; larger if below zero.
    pub const fn inset(self, by: i32) -> Self {
        let twice = by.saturating_mul(2);
        Self {
            x: self.x.saturating_add(by),
            y: self.y.saturating_add(by),
            w: self.w.saturating_sub(twice),
            h: self.h.saturating_sub(twice),
        }
    }
}

/// A rectangle of text cells, in columns and rows of whichever font is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cells {
    pub col: i32,
    pub row: i32,
    pub cols: i32,
    pub rows: i32,
}

impl Cells {
    pub const fn new(col: i32, row: i32, cols: i32, rows: i32) -> Self {
        Self { col, row, cols, rows }
    }

    /// The first column to the right of it.
    pub const fn right(self) -> i32 {
        self.col.saturating_add(self.cols)
    }

    /// The first row below it.
    pub const fn bottom(self) -> i32 {
        self.row.saturating_add(self.rows)
    }

    pub const fn is_empty(self) -> bool {
        self.cols <= 0 || self.rows <= 0
    }

    pub const fn contains(self, col: i32, row: i32) -> bool {
        col >= self.col && row >= self.row && col < self.right() && row < self.bottom()
    }

    /// Smaller by so many cells on every side: what is inside a frame is `inset(1)`.
    pub const fn inset(self, by: i32) -> Self {
        self.inset_xy(by, by)
    }

    pub const fn inset_xy(self, cols: i32, rows: i32) -> Self {
        Self { col: self.col + cols, row: self.row + rows, cols: self.cols - 2 * cols, rows: self.rows - 2 * rows }
    }

    /// One row of it, counted from its top.
    pub const fn line(self, row: i32) -> Self {
        Self { row: self.row + row, rows: 1, ..self }
    }

    /// The first `rows` rows, and what is left below them.
    pub fn split_top(self, rows: i32) -> (Self, Self) {
        let rows = rows.clamp(0, self.rows.max(0));
        (Self { rows, ..self }, Self { row: self.row + rows, rows: self.rows - rows, ..self })
    }

    /// What is left above, and the last `rows` rows.
    pub fn split_bottom(self, rows: i32) -> (Self, Self) {
        self.split_top(self.rows - rows.clamp(0, self.rows.max(0)))
    }

    /// The first `cols` columns, and what is left beside them.
    pub fn split_left(self, cols: i32) -> (Self, Self) {
        let cols = cols.clamp(0, self.cols.max(0));
        (Self { cols, ..self }, Self { col: self.col + cols, cols: self.cols - cols, ..self })
    }

    /// What is left beside them, and the last `cols` columns.
    pub fn split_right(self, cols: i32) -> (Self, Self) {
        self.split_left(self.cols - cols.clamp(0, self.cols.max(0)))
    }

    /// A rectangle of this size in the middle of this one, no larger than it.
    pub fn centered(self, cols: i32, rows: i32) -> Self {
        let (cols, rows) = (cols.min(self.cols), rows.min(self.rows));
        Self { col: self.col + (self.cols - cols) / 2, row: self.row + (self.rows - rows) / 2, cols, rows }
    }

    /// The cells of another font at the same place. Where they do not line up it is all that are touched.
    pub fn to_font(self, from: Font, to: Font) -> Self {
        let (from, to) = (from.height(), to.height());
        let row = self.row.saturating_mul(from).div_euclid(to);
        let end = self.bottom().saturating_mul(from).saturating_add(to - 1).div_euclid(to);
        Self { row, rows: end - row, ..self }
    }

    /// The pixels it covers in a font.
    pub const fn pixels(self, font: Font) -> Rect {
        let (w, h) = (font.width(), font.height());
        Rect {
            x: self.col.saturating_mul(w),
            y: self.row.saturating_mul(h),
            w: self.cols.saturating_mul(w),
            h: self.rows.saturating_mul(h),
        }
    }
}
