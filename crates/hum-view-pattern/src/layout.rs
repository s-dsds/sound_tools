//! Where tracks, columns and rows are on the screen, and what lies under the mouse.

use crate::cursor::Cursor;
use crate::fields::{Field, Fields, Stop};
use hum_screen::{Cells, Font, Rect, Screen};
use hum_song::{Block, Column, ParamTarget, Pattern, Place, Song};

/// Between two columns of a track.
const COLUMN_GAP: i32 = 2;
/// Between two tracks: a blank, the line, a blank.
const TRACK_GAP: i32 = 3;
const STRIP: i32 = 3;
/// Room for a track's name even if its cells are narrow.
const NARROWEST: i32 = 8;
/// A name of a parameter up to this long stands in one line; a longer one may take two.
const NAME: usize = 9;
/// The widest that the name of a parameter or its machine makes a column.
const LONG_NAME: usize = 16;
const GRAPH: i32 = 14;

/// Places count in cells from the left end of all tracks.
#[derive(Clone, Copy, Debug)]
pub struct TrackBox {
    pub track: usize,
    pub at: i32,
    pub width: i32,
    /// Folded away, or without columns.
    pub strip: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ColumnBox {
    pub track: usize,
    pub column: usize,
    pub at: i32,
    pub width: i32,
    pub fields: Fields,
    /// Where its graph begins and how wide it is.
    pub graph: Option<(i32, i32)>,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub tracks: Vec<TrackBox>,
    pub columns: Vec<ColumnBox>,
    pub width: i32,
    /// The name of a parameter takes two lines.
    pub tall: bool,
}

impl Layout {
    pub fn of(song: &Song, pattern: &Pattern, has_graph: impl Fn(ParamTarget) -> bool) -> Self {
        let mut layout = Self::default();
        let mut at = TRACK_GAP - 1;
        for (track, content) in pattern.tracks.iter().enumerate() {
            let strip = content.collapsed || content.columns.is_empty();
            let mut end = at;
            let mut machine = song.instrument(content.instrument).map(|instrument| instrument.machine);
            for (column, shown) in content.columns.iter().enumerate().filter(|_| !strip) {
                let from = if column == 0 { at } else { end + COLUMN_GAP };
                let fields = Fields::of(shown);
                let (mut width, mut graph) = (fields.width(), None);
                if let Column::Param(param) = shown {
                    // One more for the sign of a glide.
                    width += 1;
                    if has_graph(param.target) {
                        graph = Some((from + width + 1, GRAPH));
                        width += 1 + GRAPH;
                    }
                    let wide = |name: &str| name.chars().count().min(LONG_NAME) as i32;
                    let (above, name) = name_lines(param_name(song, param.target), width);
                    layout.tall |= !above.is_empty();
                    width = width.max(wide(above)).max(wide(name));
                    // The name of another machine than the track's stands above.
                    if machine != Some(param.target.machine) {
                        machine = Some(param.target.machine);
                        width = width.max(wide(song.machine(param.target.machine).map_or("gone", |machine| &machine.name)));
                    }
                }
                layout.columns.push(ColumnBox { track, column, at: from, width, fields, graph });
                end = from + width;
            }
            let width = if strip { STRIP } else { (end - at).max(NARROWEST) };
            layout.tracks.push(TrackBox { track, at, width, strip });
            at += width + TRACK_GAP;
        }
        layout.width = at - 1;
        layout
    }

    pub fn column(&self, track: usize, column: usize) -> Option<&ColumnBox> {
        self.columns.iter().find(|c| c.track == track && c.column == column)
    }

    /// From where to where a block reaches.
    pub fn span(&self, block: &Block) -> Option<(i32, i32)> {
        let place = |place: &Place| {
            let column = self.column(place.track, place.column).map(|column| (column.at, column.width));
            column.or(self.tracks.get(place.track).map(|track| (track.at, track.width)))
        };
        let ((from, _), (to, width)) = (place(&block.first)?, place(&block.last)?);
        Some((from, to + width))
    }

    /// How far to scroll sideways so that the cursor's track is seen, or at least its column.
    pub fn reveal(&self, left: i32, room: i32, cursor: &Cursor) -> i32 {
        let Some(track) = self.tracks.get(cursor.track) else { return 0 };
        let (mut from, mut to) = (track.at - 2, track.at + track.width + 1);
        if to - from > room {
            if let Some(column) = self.column(cursor.track, cursor.column) {
                (from, to) = (column.at - 2, column.at + column.width + 1);
            }
        }
        let left = left.min((self.width - room).max(0));
        if from < left || to - from > room {
            return from;
        }
        if to <= left + room {
            return left;
        }
        // Only to where a track or a column begins, so that nothing is cut at the left.
        let starts = self.tracks.iter().map(|track| track.at).chain(self.columns.iter().map(|column| column.at));
        starts.map(|at| at - 2).filter(|start| *start >= to - room).min().map_or(from, |start| start.min(from))
    }
}

/// The name of a parameter as it stands over a column at least so wide: what is in the line above, and the lower line.
pub fn name_lines(name: &str, width: i32) -> (&str, &str) {
    let long = |text: &str| text.chars().count();
    if long(name) <= NAME.max(width as usize) {
        return ("", name);
    }
    let halves = name.match_indices(' ').map(|(at, _)| (name[..at].trim_end(), name[at..].trim_start()));
    // A number belongs to the word before it: "Distortion 1", "Drive".
    let torn = |below: &str| if below.starts_with(|ch: char| ch.is_ascii_digit()) { 3 } else { 0 };
    halves.min_by_key(|(above, below)| long(above).max(long(below)) + torn(below)).unwrap_or(("", name))
}

/// The last word of a parameter's place: "Cutoff" of "Filter/Cutoff".
pub fn param_name(song: &Song, target: ParamTarget) -> &str {
    let param = song.machine(target.machine).and_then(|machine| machine.params.iter().find(|param| param.id == target.param));
    param.map_or("gone", |param| param.name.rsplit('/').next().unwrap_or(&param.name))
}

/// A pattern as it lies on the screen.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub layout: Layout,
    /// The font of the rows. Its cells are what `cells` counts in.
    pub font: Font,
    /// The rows, with their numbers in front.
    pub cells: Cells,
    /// The names above the tracks, in cells of the screen's font.
    pub heads: Cells,
    /// Columns that the row numbers take.
    pub numbers: i32,
    /// The row of the pattern in the uppermost line.
    pub top: i64,
    /// Cells scrolled away at the left.
    pub left: i32,
}

/// What is under the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// Among the rows, even beside a cell: the nearest one.
    Cell(Cursor),
    /// In the graph of a column: the row, and the value from 0 to 1.
    Graph { track: usize, column: usize, row: i64, value: f32 },
    Number { row: u32 },
    /// The names over a track. `end`: at its right end, where the mute mark is.
    Head { track: usize, end: bool },
}

impl Grid {
    /// The screen column in which a place of the layout lies.
    pub fn col(&self, at: i32) -> i32 {
        self.cells.col + self.numbers + at - self.left
    }

    /// Cells for tracks, without the numbers.
    pub fn room(&self) -> i32 {
        (self.cells.cols - self.numbers).max(0)
    }

    /// The pixels of the tracks: all that scrolls sideways.
    pub fn tracks_rect(&self) -> Rect {
        let rows = self.cells.pixels(self.font);
        let shift = self.numbers * self.font.width();
        Rect::new(rows.x + shift, rows.y, rows.w - shift, rows.h)
    }

    /// Scrolls to a row: in the middle if `centred`, else only as far as it takes to keep it in a middle band.
    pub fn scroll_to(&mut self, row: i64, rows: u32, centred: bool) {
        let lines = i64::from(self.cells.rows.max(1));
        let margin = if centred { lines / 2 } else { lines / 3 };
        let lowest = if centred { row - margin } else { row + margin + 1 - lines };
        self.top = self.top.max(lowest).min(row - margin);
        self.keep_inside(rows);
    }

    pub fn keep_inside(&mut self, rows: u32) {
        self.top = self.top.min(i64::from(rows) - i64::from(self.cells.rows)).max(0);
    }

    /// The row of the pattern under a pixel, perhaps one that it does not have.
    pub fn row_at(&self, y: i32) -> i64 {
        self.top + i64::from((y - self.cells.pixels(self.font).y).div_euclid(self.font.height()))
    }

    /// The nearest cell to a pixel, wherever that is.
    pub fn cell_at(&self, x: i32, y: i32, rows: u32) -> Cursor {
        let row = self.row_at(y).clamp(0, i64::from(rows.saturating_sub(1))) as u32;
        let at = x.div_euclid(self.font.width()) - self.col(0);
        let far = |from: i32, width: i32| (from - at).max(at - (from + width - 1)).max(0);
        let Some(track) = self.layout.tracks.iter().min_by_key(|track| far(track.at, track.width)) else {
            return Cursor { row, stop: Stop::Strip, ..Cursor::default() };
        };
        let columns = self.layout.columns.iter().filter(|column| column.track == track.track);
        match columns.min_by_key(|column| far(column.at, column.width)) {
            Some(c) => Cursor { track: c.track, column: c.column, stop: c.fields.at(at - c.at), row },
            None => Cursor { track: track.track, column: 0, stop: Stop::Strip, row },
        }
    }

    /// The value that a pixel stands for in the graph of a column.
    pub fn value_at(&self, track: usize, column: usize, x: i32) -> Option<f32> {
        let (at, width) = self.layout.column(track, column)?.graph?;
        let (from, size) = (self.col(at) * self.font.width(), width * self.font.width());
        Some(((x - from) as f32 / (size - 1) as f32).clamp(0.0, 1.0))
    }

    pub fn hit(&self, screen_font: Font, x: i32, y: i32, rows: u32) -> Option<Hit> {
        let inside = self.cells.pixels(self.font).contains(x, y);
        let at = x.div_euclid(self.font.width()) - self.col(0);
        if self.heads.pixels(screen_font).contains(x, y) {
            let over = |track: &&TrackBox| at >= track.at - 1 && at <= track.at + track.width;
            let track = self.layout.tracks.iter().find(over).filter(|_| at >= self.left)?;
            let first_line = y.div_euclid(screen_font.height()) == self.heads.row;
            let end = first_line && (at >= track.at + track.width - 4 || track.strip);
            return Some(Hit::Head { track: track.track, end });
        }
        if !inside {
            return None;
        }
        let row = self.row_at(y);
        if !self.tracks_rect().contains(x, y) {
            return u32::try_from(row).ok().filter(|row| *row < rows).map(|row| Hit::Number { row });
        }
        let drawn = |c: &&ColumnBox| c.graph.is_some_and(|(from, width)| at >= from && at < from + width);
        if let Some(c) = self.layout.columns.iter().find(drawn).filter(|_| row >= 0 && row < i64::from(rows)) {
            let value = self.value_at(c.track, c.column, x)?;
            return Some(Hit::Graph { track: c.track, column: c.column, row, value });
        }
        Some(Hit::Cell(self.cell_at(x, y, rows)))
    }

    /// The field of a column under a pixel, for changing its number with the wheel.
    pub fn field_at(&self, x: i32, y: i32, rows: u32) -> Option<(Cursor, Field)> {
        let row = self.row_at(y);
        let at = x.div_euclid(self.font.width()) - self.col(0);
        let c = self.layout.columns.iter().find(|c| at >= c.at && at < c.at + c.width)?;
        let (field, ..) = c.fields.iter().find(|(_, from, width)| at - c.at >= *from && at - c.at < from + width)?;
        let row = u32::try_from(row).ok().filter(|row| *row < rows)?;
        Some((Cursor { track: c.track, column: c.column, stop: c.fields.at(at - c.at), row }, field))
    }
}

/// The cells of another font that cover the same pixels, as far as whole ones go.
pub fn in_font(screen: &Screen, cells: Cells, font: Font) -> Cells {
    let rect = screen.rect_of(cells);
    Cells::new(rect.x / font.width(), rect.y / font.height(), rect.w / font.width(), rect.h / font.height())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_broken_where_both_lines_are_short_and_never_before_a_number_without_need() {
        let broken = |name| name_lines(name, 5);
        assert_eq!(broken("Cutoff"), ("", "Cutoff"));
        assert_eq!(broken("FX Filter Cutoff"), ("FX Filter", "Cutoff"));
        assert_eq!(broken("Filter 2 Cutoff"), ("Filter 2", "Cutoff"));
        assert_eq!(broken("Distortion 1 Drive"), ("Distortion 1", "Drive"));
        assert_eq!(broken("Decelerations"), ("", "Decelerations"), "one word stays one");
        assert_eq!(name_lines("FX Filter Cutoff", 20), ("", "FX Filter Cutoff"), "there is room for it in one line");
    }
}
