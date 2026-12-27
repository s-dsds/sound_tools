//! What was written on the screen: a grid of characters for each font, and labels between the cells.

use crate::font::boxes;
use crate::{Color, Font, Rect, Screen};

/// One cell as it was printed. Empty cells hold a space and no colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
}

impl Cell {
    pub const EMPTY: Cell = Cell { ch: ' ', fg: Color::NONE, bg: Color::NONE };
}

/// A piece of text on the screen, wherever it stands and in whichever font.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRun {
    /// Its top left corner in pixels.
    pub x: i32,
    pub y: i32,
    pub font: Font,
    /// How many pixels wide a pixel of the font is.
    pub scale: i32,
    pub text: String,
    /// The colours of its first character.
    pub fg: Color,
    pub bg: Color,
}

/// A text printed at a place in pixels. Characters that were painted over are spaces.
#[derive(Clone)]
pub(crate) struct Label {
    pub x: i32,
    pub y: i32,
    pub font: Font,
    pub scale: i32,
    pub text: Vec<char>,
    pub fg: Color,
    pub bg: Color,
}

impl Label {
    fn char_rect(&self, i: usize) -> Rect {
        let (w, h) = (self.font.width() * self.scale, self.font.height() * self.scale);
        Rect::new(self.x.saturating_add(w.saturating_mul(i as i32)), self.y, w, h)
    }
}

#[derive(Clone, Default)]
pub(crate) struct Grid {
    cols: i32,
    rows: i32,
    cells: Vec<Cell>,
    /// Something was written since it was cleared.
    used: bool,
}

impl Grid {
    pub fn resize(&mut self, cols: i32, rows: i32) {
        *self = Self { cols, rows, cells: vec![Cell::EMPTY; (cols * rows) as usize], used: false };
    }

    pub fn clear(&mut self) {
        if self.used {
            self.cells.fill(Cell::EMPTY);
            self.used = false;
        }
    }

    fn at(&self, col: i32, row: i32) -> Option<usize> {
        let inside = col >= 0 && row >= 0 && col < self.cols && row < self.rows;
        inside.then(|| (row * self.cols + col) as usize)
    }

    #[inline]
    pub fn set(&mut self, col: i32, row: i32, cell: Cell) {
        if let Some(at) = self.at(col, row) {
            self.cells[at] = cell;
            self.used = true;
        }
    }

    pub fn get(&self, col: i32, row: i32) -> Option<Cell> {
        self.at(col, row).map(|at| self.cells[at])
    }

    fn row(&self, row: i32) -> &[Cell] {
        match self.at(0, row) {
            Some(at) => &self.cells[at..at + self.cols as usize],
            None => &[],
        }
    }

    /// A cell of the other font was printed on these: they are emptied.
    #[inline]
    pub fn cover(&mut self, by: Font, col: i32, row: i32) {
        if self.used {
            match by {
                Font::Tall => [row * 2, row * 2 + 1].into_iter().for_each(|row| self.set(col, row, Cell::EMPTY)),
                Font::Dense => self.set(col, row.div_euclid(2), Cell::EMPTY),
            }
        }
    }

    /// Empties the cells that lie in the rectangle with every pixel.
    fn forget(&mut self, font: Font, rect: Rect) {
        if !self.used {
            return;
        }
        let (w, h) = (font.width(), font.height());
        let first = (rect.x + w - 1).div_euclid(w).max(0);
        let after = rect.right().div_euclid(w).min(self.cols);
        for row in (rect.y + h - 1).div_euclid(h).max(0)..rect.bottom().div_euclid(h).min(self.rows) {
            if first < after {
                let start = (row * self.cols) as usize;
                self.cells[start + first as usize..start + after as usize].fill(Cell::EMPTY);
            }
        }
    }
}

impl Screen {
    /// A cell of the chosen font, if the grid has it.
    pub fn cell(&self, col: i32, row: i32) -> Option<Cell> {
        self.grids[self.font.index()].get(col, row)
    }

    /// The text in `len` cells of the chosen font, spaces and all; shorter at the edge of the screen.
    pub fn text_at(&self, col: i32, row: i32, len: i32) -> String {
        (col..col.saturating_add(len)).map_while(|col| self.cell(col, row)).map(|cell| cell.ch).collect()
    }

    /// The first cell of a text in the chosen font: the uppermost, then the leftmost place.
    pub fn find(&self, text: &str) -> Option<(i32, i32)> {
        find_in(&self.grids[self.font.index()], text).next()
    }

    /// Every cell where the text begins in the chosen font, in reading order.
    pub fn find_all(&self, text: &str) -> Vec<(i32, i32)> {
        find_in(&self.grids[self.font.index()], text).collect()
    }

    /// Where a text begins in pixels, in whichever font and also between the cells. To click on it,
    /// add a few pixels.
    pub fn find_px(&self, text: &str) -> Option<(i32, i32)> {
        let on_grid = Font::ALL.into_iter().find_map(|font| {
            let (col, row) = find_in(&self.grids[font.index()], text).next()?;
            Some((col * font.width(), row * font.height()))
        });
        let wanted: Vec<char> = text.chars().collect();
        on_grid.or_else(|| {
            self.labels.iter().find_map(|label| {
                let at = positions(&label.text, &wanted).next()?;
                Some((label.char_rect(at).x, label.y))
            })
        })
    }

    /// The whole grid of the chosen font as lines of text, without the spaces at their ends.
    pub fn dump_text(&self) -> String {
        self.dump_text_in(self.font)
    }

    pub fn dump_text_in(&self, font: Font) -> String {
        let grid = &self.grids[font.index()];
        let line = |row| grid.row(row).iter().map(|cell| cell.ch).collect::<String>().trim_end().to_string();
        (0..grid.rows).map(line).collect::<Vec<_>>().join("\n")
    }

    /// All text there is, of both fonts and also between the cells, from top to bottom and left to
    /// right. Frames are left out; two spaces or more divide one piece from the next.
    pub fn runs(&self) -> Vec<TextRun> {
        let mut runs = Vec::new();
        for font in Font::ALL {
            let grid = &self.grids[font.index()];
            for row in 0..if grid.used { grid.rows } else { 0 } {
                let cells = grid.row(row);
                let chars: Vec<char> = cells.iter().map(|c| if *c == Cell::EMPTY { '\0' } else { c.ch }).collect();
                for (start, text) in pieces(&chars) {
                    let (x, y) = (start as i32 * font.width(), row * font.height());
                    runs.push(TextRun { x, y, font, scale: 1, text, fg: cells[start].fg, bg: cells[start].bg });
                }
            }
        }
        for label in &self.labels {
            for (start, text) in pieces(&label.text) {
                let Label { y, font, scale, fg, bg, .. } = *label;
                runs.push(TextRun { x: label.char_rect(start).x, y, font, scale, text, fg, bg });
            }
        }
        runs.sort_by_key(|run| (run.y, run.x));
        runs
    }

    /// Opaque paint is on this rectangle now: text that lies in it can no longer be seen.
    pub(crate) fn forget(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        for font in Font::ALL {
            self.grids[font.index()].forget(font, rect);
        }
        self.forget_labels(rect);
    }

    pub(crate) fn forget_labels(&mut self, rect: Rect) {
        self.labels.retain_mut(|label| {
            for i in 0..label.text.len() {
                if rect.covers(label.char_rect(i)) {
                    label.text[i] = ' ';
                }
            }
            label.text.iter().any(|ch| *ch != ' ')
        });
    }
}

fn find_in<'a>(grid: &'a Grid, text: &str) -> impl Iterator<Item = (i32, i32)> + 'a {
    let wanted: Vec<char> = text.chars().collect();
    (0..grid.rows).flat_map(move |row| {
        let line: Vec<char> = grid.row(row).iter().map(|cell| cell.ch).collect();
        let found: Vec<usize> = positions(&line, &wanted).collect();
        found.into_iter().map(move |col| (col as i32, row))
    })
}

fn positions<'a>(line: &'a [char], wanted: &'a [char]) -> impl Iterator<Item = usize> + 'a {
    let size = wanted.len().max(1);
    line.windows(size).enumerate().filter(move |(_, part)| *part == wanted).map(|(at, _)| at)
}

/// Cuts a line at two spaces, at frames and where nothing was printed.
fn pieces(line: &[char]) -> Vec<(usize, String)> {
    let gap = |i: usize| match line.get(i) {
        None | Some('\0') => true,
        Some(' ') => !matches!(line.get(i + 1), Some(c) if !matches!(c, ' ' | '\0') && boxes::arms(*c).is_none()),
        Some(ch) => boxes::arms(*ch).is_some(),
    };
    let mut pieces: Vec<(usize, String)> = Vec::new();
    let mut open = false;
    for (i, ch) in line.iter().enumerate() {
        if gap(i) {
            open = false;
        } else if open {
            pieces.last_mut().expect("one is open").1.push(*ch);
        } else if *ch != ' ' {
            pieces.push((i, ch.to_string()));
            open = true;
        }
    }
    pieces
}
