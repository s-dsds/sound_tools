//! The rows of a pattern: grounds, numbers and cells.

use crate::cursor::Cursor;
use crate::fields::{Field, Fields};
use crate::layout::{ColumnBox, Grid, TrackBox};
use hum_screen::{Cells, Color, Rect, Screen, Theme};
use hum_song::{Block, Column, Note, NoteCell, ParamCell, Pattern, Track};
use std::ops::Range;

/// What stands out among the rows.
pub struct Marks {
    pub cursor: Option<Cursor>,
    /// With its upper left corner first.
    pub block: Option<Block>,
    pub play: Option<u32>,
    /// Rows in a beat and in a bar.
    pub beat: u32,
    pub bar: u32,
    /// Shown for looking at only: dimmed.
    pub read_only: bool,
}

/// The colour of each field.
#[derive(Clone, Copy)]
struct Ink {
    note: Color,
    instrument: Color,
    volume: Color,
    pan: Color,
    delay: Color,
    effect: Color,
    value: Color,
    dots: Color,
}

impl Ink {
    fn bright(theme: &Theme) -> Self {
        Self {
            note: theme.text,
            instrument: theme.dim,
            volume: theme.note,
            pan: theme.good,
            delay: theme.dim,
            effect: theme.audio,
            value: theme.control,
            dots: theme.background.mix(theme.faint, 0.75),
        }
    }

    /// For tracks that are muted, and for the pattern beside.
    fn quiet(theme: &Theme) -> Self {
        let (text, less) = (theme.background.mix(theme.dim, 0.75), theme.faint);
        let dots = theme.background.mix(theme.faint, 0.45);
        Self { note: text, instrument: less, volume: less, pan: less, delay: less, effect: less, value: less, dots }
    }
}

pub struct RowPainter<'a> {
    theme: &'a Theme,
    pattern: &'a Pattern,
    grid: &'a Grid,
    marks: Marks,
    bright: Ink,
    quiet: Ink,
    /// For columns that hide the number of the instrument: the rows whose note is for another one than the track's.
    foreign: Vec<Vec<bool>>,
}

impl<'a> RowPainter<'a> {
    pub fn new(theme: &'a Theme, pattern: &'a Pattern, grid: &'a Grid, marks: Marks) -> Self {
        let foreign = grid.layout.columns.iter().map(|at| foreign(&pattern.tracks[at.track], at.column)).collect();
        Self { theme, pattern, grid, marks, bright: Ink::bright(theme), quiet: Ink::quiet(theme), foreign }
    }

    /// `rows` says for a line which rows it shows: one, or several of a finer pattern.
    pub fn paint(&self, screen: &mut Screen, rows: impl Fn(i32) -> Option<Range<u32>>) {
        let grid = self.grid;
        let end = grid.layout.width.min(grid.left + grid.room());
        screen.with_font(grid.font, |screen| {
            for line in 0..grid.cells.rows {
                let Some(rows) = rows(line) else { continue };
                let y = grid.cells.row + line;
                let ground = self.ground(&rows);
                if ground != self.theme.background {
                    let cols = grid.numbers + end - grid.left;
                    let all = Cells::new(grid.cells.col, y, cols, 1).pixels(grid.font);
                    // Not beyond the line behind the last track, which is drawn in the middle of its cell.
                    let over = if end == grid.layout.width { grid.font.width() / 2 } else { 0 };
                    screen.fill_rect(Rect { w: all.w - over, ..all }, ground);
                }
                self.number(screen, y, &rows, ground);
                screen.clipped(grid.tracks_rect(), |screen| {
                    self.block_ground(screen, y, &rows);
                    self.cells(screen, y, &rows, ground);
                });
            }
        });
    }

    fn ground(&self, rows: &Range<u32>) -> Color {
        let is = |row: Option<u32>| row.is_some_and(|row| rows.contains(&row));
        if is(self.marks.play) {
            self.theme.play_row()
        } else if is(self.marks.cursor.map(|cursor| cursor.row)) {
            self.theme.cursor_row()
        } else if rows.start % self.marks.bar.max(1) == 0 {
            self.theme.raised
        } else if rows.start % self.marks.beat.max(1) == 0 {
            self.theme.panel
        } else {
            self.theme.background
        }
    }

    fn number(&self, screen: &mut Screen, y: i32, rows: &Range<u32>, ground: Color) {
        let theme = self.theme;
        let row = rows.start;
        let fg = if self.marks.play == Some(row) {
            theme.live
        } else if self.marks.cursor.is_some_and(|cursor| cursor.row == row) {
            theme.accent
        } else if self.marks.read_only {
            theme.faint
        } else if row % self.marks.beat.max(1) == 0 {
            theme.text
        } else {
            theme.dim
        };
        let digits = self.grid.numbers - 2;
        for i in 0..digits {
            let digit = row >> (4 * (digits - 1 - i)) & 0xF;
            screen.put(self.grid.cells.col + 1 + i, y, hex(digit as u8), fg, ground);
        }
    }

    fn block_in(&self, rows: &Range<u32>) -> Option<Block> {
        self.marks.block.filter(|block| (block.first.row..=block.last.row).contains(&rows.start))
    }

    fn block_ground(&self, screen: &mut Screen, y: i32, rows: &Range<u32>) {
        let Some(block) = self.block_in(rows) else { return };
        let Some((from, to)) = self.grid.layout.span(&block) else { return };
        let cells = Cells::new(self.grid.col(from), y, to - from, 1).pixels(self.grid.font);
        screen.fill_rect(Rect { x: cells.x - 4, w: cells.w + 8, ..cells }, self.theme.selection());
    }

    /// `ground` is what the line was painted with: characters on a known colour are drawn much faster.
    fn cells(&self, screen: &mut Screen, y: i32, rows: &Range<u32>, ground: Color) {
        let grid = self.grid;
        let block = self.block_in(rows);
        let (left, right) = (grid.left, grid.left + grid.room());
        let in_sight = |column: &ColumnBox| column.at + column.width > left && column.at < right;
        for (column, foreign) in grid.layout.columns.iter().zip(&self.foreign).filter(|(column, _)| in_sight(column)) {
            let track = &self.pattern.tracks[column.track];
            let ink = if track.muted || self.marks.read_only { &self.quiet } else { &self.bright };
            let is_marked = block.is_some_and(|block| {
                let ends = |place: hum_song::Place| (place.track, place.column);
                (ends(block.first)..=ends(block.last)).contains(&(column.track, column.column))
            });
            let ground = if is_marked { self.theme.selection() } else { ground };
            let mut pen = Pen { screen, col: grid.col(column.at), row: y, ink, under: None, theme: self.theme, ground };
            if let Some(cursor) = self.marks.cursor.filter(|cursor| rows.contains(&cursor.row)) {
                if (cursor.track, cursor.column) == (column.track, column.column) {
                    let stop = column.fields.stops().find(|(stop, ..)| *stop == cursor.stop);
                    pen.under = stop.map(|(_, at, width)| at..at + width);
                }
            }
            // Of several rows in one line the first that says something is shown.
            let rows = rows.start as usize..rows.end as usize;
            match &track.columns[column.column] {
                Column::Notes(notes) => {
                    let shown = rows.clone().find(|row| notes.cells.get(*row).is_some_and(|cell| !cell.is_empty())).unwrap_or(rows.start);
                    notes.cells.get(shown).into_iter().for_each(|cell| pen.note(&column.fields, cell));
                    if foreign.get(shown) == Some(&true) {
                        // Between the note and what is behind it.
                        pen.put(3, '*', pen.ink.value);
                    }
                }
                Column::Param(param) => {
                    let cells = &param.cells[rows];
                    let cell = cells.iter().find(|cell| cell.value.is_some()).or(cells.first());
                    cell.into_iter().for_each(|cell| pen.value(param.digits, cell));
                }
            }
        }
        for track in grid.layout.tracks.iter().filter(|track| track.strip && track.at + track.width > left && track.at < right) {
            self.strip(screen, y, rows, track);
        }
    }

    /// A folded track shows where it has something.
    fn strip(&self, screen: &mut Screen, y: i32, rows: &Range<u32>, track: &TrackBox) {
        let content = &self.pattern.tracks[track.track];
        let says = |row: usize| {
            content.columns.iter().any(|column| match column {
                Column::Notes(notes) => notes.cells.get(row).is_some_and(|cell| !cell.is_empty()),
                Column::Param(param) => param.cells.get(row).is_some_and(|cell| cell.value.is_some()),
            })
        };
        let ink = if content.muted || self.marks.read_only { &self.quiet } else { &self.bright };
        let is_cursor = self.marks.cursor.is_some_and(|cursor| cursor.track == track.track && rows.contains(&cursor.row));
        let (ch, fg) = if rows.clone().any(|row| says(row as usize)) { ('■', ink.instrument) } else { ('·', ink.dots) };
        let (fg, bg) = if is_cursor { (self.theme.on_accent, self.theme.accent) } else { (fg, Color::NONE) };
        screen.put(self.grid.col(track.at + 1), y, ch, fg, bg);
    }
}

/// Writes one cell of the pattern. What lies under the cursor is written on the cursor's colour.
struct Pen<'a> {
    screen: &'a mut Screen,
    /// Where the column begins, and the line.
    col: i32,
    row: i32,
    ink: &'a Ink,
    under: Option<Range<i32>>,
    theme: &'a Theme,
    ground: Color,
}

impl Pen<'_> {
    fn put(&mut self, at: i32, ch: char, color: Color) {
        let is_under = self.under.as_ref().is_some_and(|under| under.contains(&at));
        let (fg, bg) = if is_under { (self.theme.on_accent, self.theme.accent) } else { (color, self.ground) };
        self.screen.put(self.col + at, self.row, ch, fg, bg);
    }

    fn dots(&mut self, at: i32, count: i32) {
        (0..count).for_each(|i| self.put(at + i, '·', self.ink.dots));
    }

    fn byte(&mut self, at: i32, value: Option<u8>, color: Color) {
        match value {
            Some(value) => {
                self.put(at, hex(value >> 4), color);
                self.put(at + 1, hex(value & 0xF), color);
            }
            None => self.dots(at, 2),
        }
    }

    fn note(&mut self, fields: &Fields, cell: &NoteCell) {
        for (field, at, width) in fields.iter() {
            match field {
                Field::Note => match note_chars(cell.note) {
                    Some(chars) => (0..3).for_each(|i| self.put(at + i as i32, chars[i], self.ink.note)),
                    None => self.dots(at, width),
                },
                Field::Instrument => self.byte(at, Some(cell.instrument).filter(|number| *number != 0), self.ink.instrument),
                Field::Volume => self.byte(at, cell.volume, self.ink.volume),
                Field::Pan => self.byte(at, cell.pan, self.ink.pan),
                Field::Delay => self.byte(at, Some(cell.delay).filter(|delay| *delay != 0), self.ink.delay),
                Field::Effect(which) => {
                    let fx = cell.fx[usize::from(which)];
                    if fx.command == 0 {
                        self.dots(at, width);
                    } else {
                        self.put(at, char::from(fx.command), self.ink.effect);
                        self.byte(at + 1, Some(fx.value), self.ink.effect);
                    }
                }
                Field::Value | Field::Strip => {}
            }
        }
    }

    fn value(&mut self, digits: u8, cell: &ParamCell) {
        let digits = i32::from(digits);
        match cell.value {
            Some(value) => {
                for i in 0..digits {
                    self.put(i, hex((value >> (12 - 4 * i) & 0xF) as u8), self.ink.value);
                }
                // The line down to the next value.
                if cell.glide {
                    self.put(digits, '↓', self.ink.value);
                }
            }
            None => self.dots(0, digits),
        }
    }
}

/// For a column that hides the number of the instrument: the rows with a note that another one than the track's plays.
/// Empty for all other columns.
fn foreign(track: &Track, column: usize) -> Vec<bool> {
    let Some(Column::Notes(notes)) = track.columns.get(column).filter(|_| !track.collapsed) else { return Vec::new() };
    if notes.shown.instrument {
        return Vec::new();
    }
    let mut plays = track.instrument;
    let is_foreign = |cell: &NoteCell| {
        plays = if cell.instrument != 0 { cell.instrument } else { plays };
        matches!(cell.note, Note::Key(_)) && plays != track.instrument
    };
    notes.cells.iter().map(is_foreign).collect()
}

fn hex(digit: u8) -> char {
    char::from(b"0123456789ABCDEF"[usize::from(digit & 0xF)])
}

/// How a note is written: C-5, C#5; a key that went up; a sound that stops, or fades.
fn note_chars(note: Note) -> Option<[char; 3]> {
    const NAMES: [[char; 2]; 12] = [
        ['C', '-'], ['C', '#'], ['D', '-'], ['D', '#'], ['E', '-'], ['F', '-'],
        ['F', '#'], ['G', '-'], ['G', '#'], ['A', '-'], ['A', '#'], ['B', '-'],
    ];
    Some(match note {
        Note::Empty => return None,
        Note::Key(key) => {
            let [name, sharp] = NAMES[usize::from(key % 12)];
            [name, sharp, hex(key / 12)]
        }
        Note::Off => ['=', '=', '='],
        Note::Cut => ['^', '^', '^'],
        Note::Fade => ['~', '~', '~'],
    })
}
