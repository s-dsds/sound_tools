//! Printing: on the grid, at a place in pixels, and frames of box characters.

use crate::cells::{Cell, Label};
use crate::font::boxes::{self, Arms};
use crate::{Cells, Color, Rect, Screen};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// The lines a frame is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Border {
    #[default]
    Single,
    Double,
}

impl Border {
    /// Top left, top right, bottom left, bottom right, level, upright.
    const fn chars(self) -> [char; 6] {
        match self {
            Border::Single => ['┌', '┐', '└', '┘', '─', '│'],
            Border::Double => ['╔', '╗', '╚', '╝', '═', '║'],
        }
    }
}

/// For each row of a glyph its eight pixels as masks, all bits set where one is lit. Whole pages of
/// text go through here on every frame, and like this eight pixels take a few instructions.
static LIT: [[u32; 8]; 256] = {
    let mut lit = [[0; 8]; 256];
    let mut i = 0;
    while i < 256 * 8 {
        if (i / 8) & (0x80 >> (i % 8)) != 0 {
            lit[i / 8][i % 8] = u32::MAX;
        }
        i += 1;
    }
    lit
};

impl Screen {
    /// One character in one cell. A background of [`Color::NONE`] leaves what is behind it.
    pub fn put(&mut self, col: i32, row: i32, ch: char, fg: Color, bg: Color) {
        let place = Cells::new(col, row, 1, 1).pixels(self.font);
        self.put_glyph(place, col, row, ch, fg, bg);
        if !self.labels.is_empty() && bg.a == 255 {
            self.forget_labels(place.intersect(self.clip));
        }
    }

    /// Prints from a cell to the right, one cell for each character, and gives the column after it.
    /// It does not go on in the next row.
    pub fn print(&mut self, col: i32, row: i32, text: &str, fg: Color, bg: Color) -> i32 {
        let mut place = Cells::new(col, row, 1, 1).pixels(self.font);
        let (start, mut at) = (place.x, col);
        for ch in text.chars() {
            self.put_glyph(place, at, row, ch, fg, bg);
            place.x = place.x.saturating_add(place.w);
            at = at.saturating_add(1);
        }
        if !self.labels.is_empty() && bg.a == 255 {
            self.forget_labels(Rect::new(start, place.y, place.x.saturating_sub(start), place.h).intersect(self.clip));
        }
        at
    }

    /// Prints so that the text ends before the column `end`.
    pub fn print_right(&mut self, end: i32, row: i32, text: &str, fg: Color, bg: Color) {
        let len = text.chars().count() as i32;
        self.print(end.saturating_sub(len), row, text, fg, bg);
    }

    /// Prints in the first row of a rectangle and fills the rest of that row with the background. Text
    /// that is too long ends with an ellipsis.
    pub fn print_in(&mut self, cells: Cells, align: Align, text: &str, fg: Color, bg: Color) {
        if !self.shows(cells) {
            return;
        }
        let text = fit(text, cells.cols);
        let free = cells.cols - text.chars().count() as i32;
        let before = match align {
            Align::Left => 0,
            Align::Center => free / 2,
            Align::Right => free,
        };
        self.fill_cells(cells.line(0), ' ', fg, bg);
        self.print(cells.col + before, cells.row, &text, fg, bg);
    }

    /// True if any of these cells lies inside the clip.
    pub fn shows(&self, cells: Cells) -> bool {
        !cells.pixels(self.font).intersect(self.clip).is_empty()
    }

    /// The same character in every cell.
    pub fn fill_cells(&mut self, cells: Cells, ch: char, fg: Color, bg: Color) {
        let place = cells.pixels(self.font);
        let seen = place.intersect(self.clip);
        if seen.is_empty() {
            return;
        }
        if bg.a == 255 {
            self.forget_labels(seen);
        }
        let (left, top) = self.cell_under(seen.x, seen.y);
        let (right, bottom) = self.cell_under(seen.right() - 1, seen.bottom() - 1);
        for row in top..=bottom {
            for col in left..=right {
                self.put_glyph(Cells::new(col, row, 1, 1).pixels(self.font), col, row, ch, fg, bg);
            }
        }
    }

    /// Box characters along the edge of a rectangle, with a title in the top line. What is inside
    /// stays as it is.
    pub fn frame(&mut self, cells: Cells, border: Border, title: Option<&str>, fg: Color, bg: Color) {
        if cells.cols < 2 || cells.rows < 2 || !self.shows(cells) {
            return;
        }
        let [top_left, top_right, bottom_left, bottom_right, level, upright] = border.chars();
        let (right, bottom) = (cells.right() - 1, cells.bottom() - 1);
        for (row, left_end, right_end) in [(cells.row, top_left, top_right), (bottom, bottom_left, bottom_right)] {
            self.fill_cells(Cells::new(cells.col + 1, row, cells.cols - 2, 1), level, fg, bg);
            self.put(cells.col, row, left_end, fg, bg);
            self.put(right, row, right_end, fg, bg);
        }
        for col in [cells.col, right] {
            self.fill_cells(Cells::new(col, cells.row + 1, 1, cells.rows - 2), upright, fg, bg);
        }
        if let Some(title) = title.filter(|title| !title.is_empty() && cells.cols >= 5) {
            self.print(cells.col + 1, cells.row, &format!(" {} ", fit(title, cells.cols - 4)), fg, bg);
        }
    }

    /// A line of box characters to the right. It joins the frames and lines it meets.
    pub fn rule_h(&mut self, col: i32, row: i32, cols: i32, border: Border, fg: Color, bg: Color) {
        for i in col.saturating_neg().max(0)..cols.min(self.cols().saturating_sub(col)) {
            self.join(col + i, row, border, [false, i < cols - 1, false, i > 0], fg, bg);
        }
    }

    /// A line of box characters down. It joins the frames and lines it meets.
    pub fn rule_v(&mut self, col: i32, row: i32, rows: i32, border: Border, fg: Color, bg: Color) {
        for i in row.saturating_neg().max(0)..rows.min(self.rows().saturating_sub(row)) {
            self.join(col, row + i, border, [i > 0, false, i < rows - 1, false], fg, bg);
        }
    }

    /// Adds lines to the character in a cell. `new` says to which sides: top, right, bottom, left.
    fn join(&mut self, col: i32, row: i32, border: Border, new: [bool; 4], fg: Color, bg: Color) {
        let weight = 1 + border as u8;
        let plain = border.chars()[if new[1] || new[3] { 4 } else { 5 }];
        let there: Option<Arms> = self.cell(col, row).and_then(|cell| boxes::arms(cell.ch));
        let joined = there.map(|arms| std::array::from_fn(|side| if new[side] { weight } else { arms[side] }));
        self.put(col, row, joined.and_then(boxes::with_arms).unwrap_or(plain), fg, bg);
    }

    /// Prints with the top left corner at any pixel: for names that do not sit on the grid. Gives the
    /// pixel after the last character. [`Screen::runs`] and [`Screen::find_px`] know the text.
    pub fn print_px(&mut self, x: i32, y: i32, text: &str, fg: Color, bg: Color) -> i32 {
        self.print_big(x, y, 1, text, fg, bg)
    }

    /// Like [`Screen::print_px`], with every pixel of the font as a square of `scale` by `scale`.
    pub fn print_big(&mut self, x: i32, y: i32, scale: i32, text: &str, fg: Color, bg: Color) -> i32 {
        let scale = scale.clamp(1, 256);
        let (w, h) = (self.font.width() * scale, self.font.height() * scale);
        let label = Label { x, y, font: self.font, scale, text: text.chars().collect(), fg, bg };
        let mut place = Rect::new(x, y, w, h);
        for ch in &label.text {
            if !place.intersect(self.clip).is_empty() {
                self.paint(place, bg);
                for (gy, bits) in (0..).zip(self.font.glyph(*ch)) {
                    for gx in (0..8).filter(|gx| bits & (0x80 >> gx) != 0) {
                        self.paint(Rect::new(place.x + gx * scale, place.y + gy * scale, scale, scale), fg);
                    }
                }
            }
            place.x = place.x.saturating_add(w);
        }
        let seen = Rect::new(x, y, place.x.saturating_sub(x), h).intersect(self.clip);
        if !seen.is_empty() {
            if bg.a == 255 {
                self.forget(seen);
            }
            self.labels.push(label);
        }
        place.x
    }

    /// Draws a glyph in its cell and notes it in the grid.
    #[inline]
    fn put_glyph(&mut self, place: Rect, col: i32, row: i32, ch: char, fg: Color, bg: Color) {
        let glyph = self.font.glyph(ch);
        let clip = self.clip;
        if clip.covers(place) && fg.a == 255 && bg.a == 255 {
            let ground = u32::from_ne_bytes(bg.bytes());
            let change = u32::from_ne_bytes(fg.bytes()) ^ ground;
            let start = self.at(place.x, place.y);
            for (bits, row) in glyph.iter().zip(self.px[start..].chunks_mut(self.w as usize)) {
                for (pixel, lit) in row[..8].iter_mut().zip(&LIT[*bits as usize]) {
                    *pixel = (ground ^ (change & lit)).to_ne_bytes();
                }
            }
        } else {
            let seen = place.intersect(clip);
            if seen.is_empty() {
                return;
            }
            for y in seen.y..seen.bottom() {
                let bits = glyph[(y - place.y) as usize];
                for x in seen.x..seen.right() {
                    self.blend(x, y, bg);
                    if bits & (0x80 >> (x - place.x)) != 0 {
                        self.blend(x, y, fg);
                    }
                }
            }
        }
        // The other font's cells below this one can no longer be read.
        self.grids[1 - self.font.index()].cover(self.font, col, row);
        self.grids[self.font.index()].set(col, row, Cell { ch, fg, bg });
    }
}

/// The text, or as much of it as goes into so many cells with an ellipsis.
pub(crate) fn fit(text: &str, cols: i32) -> String {
    let cols = cols.max(0) as usize;
    match text.chars().count() {
        len if len <= cols => text.to_string(),
        _ if cols == 0 => String::new(),
        _ => text.chars().take(cols - 1).chain(['…']).collect(),
    }
}
