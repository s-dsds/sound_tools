//! A column of values as a graph beside its digits: a bar for each row, a line through glides. The mouse draws in it.

use crate::layout::{ColumnBox, Grid};
use crate::mouse::Drag;
use crate::PatternView;
use hum_screen::{Rect, Screen, Theme};
use hum_song::{Column, ParamCell, Pattern};

/// The value from 0 to 1 that a column has in a row: written there, held since a row above, or on its way to one below.
fn value_in(cells: &[ParamCell], row: usize) -> Option<f32> {
    let share = |value: u16| f32::from(value) / 65535.0;
    let from = cells[..=row.min(cells.len().checked_sub(1)?)].iter().rposition(|cell| cell.value.is_some())?;
    let value = share(cells[from].value?);
    if !cells[from].glide || from == row {
        return Some(value);
    }
    let next = cells[from + 1..].iter().position(|cell| cell.value.is_some()).map(|i| from + 1 + i);
    let Some(to) = next else { return Some(value) };
    let end = share(cells[to].value?);
    Some(value + (end - value) * (row - from) as f32 / (to - from) as f32)
}

impl PatternView {
    pub(crate) fn draw_graphs(&self, theme: &Theme, screen: &mut Screen, pattern: &Pattern, grid: &Grid) {
        for column in grid.layout.columns.iter().filter(|column| column.graph.is_some()) {
            if let Column::Param(param) = &pattern.tracks[column.track].columns[column.column] {
                let quiet = pattern.tracks[column.track].muted;
                screen.clipped(grid.tracks_rect(), |screen| draw(theme, screen, grid, column, &param.cells, quiet));
            }
        }
    }
}

fn draw(theme: &Theme, screen: &mut Screen, grid: &Grid, column: &ColumnBox, cells: &[ParamCell], quiet: bool) {
    let Some((at, width)) = column.graph else { return };
    let (cell_w, cell_h) = (grid.font.width(), grid.font.height());
    let (x, w) = (grid.col(at) * cell_w, width * cell_w);
    let top = grid.cells.pixels(grid.font).y;
    let ink = if quiet { theme.faint } else { theme.control };
    let y_of = |row: usize| top + ((row as i64 - grid.top) as i32) * cell_h;
    let x_of = |value: f32| x + (value * (w - 1) as f32).round() as i32;
    let lines = grid.cells.rows.max(0) as usize;
    let first = grid.top.max(0) as usize;
    let last = (first + lines).min(cells.len());
    if first >= last {
        return;
    }
    screen.vline(x, y_of(first), (last - first) as i32 * cell_h, theme.grid);
    screen.vline(x + w - 1, y_of(first), (last - first) as i32 * cell_h, theme.grid);
    for row in first..last {
        let Some(value) = value_in(cells, row) else { continue };
        let is_set = cells[row].value.is_some();
        // One pixel stays free between two rows, so that rows can be counted.
        let bar = Rect::new(x + 1, y_of(row), x_of(value) - x, cell_h - 1);
        screen.fill_rect(bar, ink.alpha(if is_set { 110 } else { 45 }));
        if is_set {
            screen.fill_rect(Rect { x: bar.right() - 2, w: 2, ..bar }, ink);
        }
    }
    // Glides that begin above and reach into the picture are drawn too.
    let start = cells[..first].iter().rposition(|cell| cell.value.is_some()).unwrap_or(first);
    let set = (start..cells.len()).filter_map(|row| cells[row].value.map(|value| (row, f32::from(value) / 65535.0)));
    let mut before: Option<(usize, f32)> = None;
    for (row, value) in set {
        if let Some((from, old)) = before.filter(|(from, _)| cells[*from].glide) {
            let middle = cell_h / 2;
            screen.line(x_of(old), y_of(from) + middle, x_of(value), y_of(row) + middle, ink);
        }
        before = Some((row, value));
        if row >= last {
            break;
        }
    }
}

/// What the mouse does to the values it is dragged over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Draw,
    /// One line from where the drag began.
    Straight,
    Erase,
}

/// The cells after a stroke from one row to another. `digits` is how finely values are written.
pub fn stroke(cells: &mut [ParamCell], how: Stroke, from: (i64, f32), to: (i64, f32), digits: u8) {
    let write = |value: f32| {
        let value = value.clamp(0.0, 1.0);
        Some(if digits == 2 { (value * 255.0).round() as u16 * 0x101 } else { (value * 65535.0).round() as u16 })
    };
    let (first, last) = if from.0 <= to.0 { (from, to) } else { (to, from) };
    let span = (last.0 - first.0).max(1) as f32;
    for row in first.0..=last.0 {
        let Some(cell) = usize::try_from(row).ok().and_then(|row| cells.get_mut(row)) else { continue };
        let is_end = row == first.0 || row == last.0;
        *cell = match how {
            Stroke::Erase => ParamCell::default(),
            // A glide does what lies between its ends.
            Stroke::Straight if !is_end => ParamCell::default(),
            Stroke::Straight => {
                let value = if row == first.0 { first.1 } else { last.1 };
                ParamCell { value: write(value), glide: row == first.0 && first.0 != last.0 }
            }
            Stroke::Draw if first.0 == last.0 => ParamCell { value: write(to.1), glide: false },
            Stroke::Draw => {
                let value = first.1 + (last.1 - first.1) * (row - first.0) as f32 / span;
                ParamCell { value: write(value), glide: false }
            }
        };
    }
}

impl PatternView {
    /// The outline of a block that is being dragged, where it would be dropped.
    pub(crate) fn draw_drop(&self, theme: &Theme, screen: &mut Screen, pattern: &Pattern, grid: &Grid) {
        let Drag::Move { from, to, .. } = self.drag else { return };
        let Some(block) = self.mark.map(crate::block_edit::sorted).filter(|_| from != to) else { return };
        let Some(block) = crate::blocks::moved(pattern, block, to.0 - from.0, to.1 as isize - from.1 as isize) else { return };
        let Some((left, right)) = grid.layout.span(&block) else { return };
        let (cell_w, cell_h) = (grid.font.width(), grid.font.height());
        let top = grid.cells.pixels(grid.font).y + (i64::from(block.first.row) - grid.top) as i32 * cell_h;
        let rows = (block.last.row - block.first.row + 1) as i32;
        let rect = Rect::new(grid.col(left) * cell_w - 4, top, (right - left) * cell_w + 8, rows * cell_h);
        screen.clipped(grid.tracks_rect(), |screen| screen.rect(rect, theme.accent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<ParamCell> {
        let cell = |word: &str| ParamCell {
            value: u16::from_str_radix(word.trim_end_matches('>'), 16).ok().map(|value| value * 0x101),
            glide: word.ends_with('>'),
        };
        text.split(' ').map(cell).collect()
    }

    #[test]
    fn a_value_holds_until_the_next_one_and_glides_only_where_it_shall() {
        let cells = cells(".. 40 .. C0> .. .. .. 00 ..");
        assert_eq!(value_in(&cells, 0), None);
        assert!((value_in(&cells, 2).unwrap() - 64.0 / 255.0).abs() < 1e-4);
        assert!((value_in(&cells, 5).unwrap() - 96.0 / 255.0).abs() < 1e-4, "half way down");
        assert_eq!(value_in(&cells, 8), Some(0.0));
    }

    #[test]
    fn a_stroke_fills_the_rows_that_the_mouse_jumped_over() {
        let mut row = cells(".. .. .. .. ..");
        stroke(&mut row, Stroke::Draw, (0, 0.0), (4, 1.0), 2);
        assert_eq!(row, cells("00 40 80 BF FF"));
        stroke(&mut row, Stroke::Erase, (1, 0.0), (2, 0.0), 2);
        assert_eq!(row, cells("00 .. .. BF FF"));
    }

    #[test]
    fn a_straight_stroke_is_two_values_and_a_glide_whichever_way_it_is_drawn() {
        let mut row = cells(".. 11 22 33 ..");
        stroke(&mut row, Stroke::Straight, (4, 0.0), (0, 1.0), 2);
        assert_eq!(row, cells("FF> .. .. .. 00"));
    }
}
