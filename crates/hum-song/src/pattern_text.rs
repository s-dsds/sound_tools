//! A whole pattern as text: a line for each row, the row's number in hex, tracks between bars.
//!
//! ```text
//! 00: C-5 01 7F .. .. ... ... | ... .. .. .. .. ... ...  80~
//! 01: ... .. .. .. .. ... ... | E-4 02 .. .. .. O40 ...  ..
//! ```
//!
//! Columns of a track stand two spaces apart. The sparse form has only the rows with something in them, and in
//! those only what is there: `1C: C-5 01 7F | ... | 80`.

use crate::notation::{hex, words, Word};
use crate::{Column, NotationError, NoteCell, ParamCell, Pattern, Track};

/// The most rows a pattern may have: their numbers then fit four hex digits.
pub const MAX_ROWS: u32 = 0x1_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextForm {
    /// Every row and every part of every cell, lined up.
    Full,
    /// Only what is there.
    Sparse,
}

/// The cells that a line gives for one track, one for each column.
type TrackLine = Vec<AnyCell>;

#[derive(Clone, Copy)]
enum AnyCell {
    Note(NoteCell),
    Param(ParamCell),
}

impl Column {
    /// What a row holds. A row that is not there is empty: a song may be looked at before it is repaired.
    fn cell(&self, row: usize) -> AnyCell {
        match self {
            Column::Notes(notes) => AnyCell::Note(notes.cells.get(row).copied().unwrap_or_default()),
            Column::Param(param) => AnyCell::Param(param.cells.get(row).copied().unwrap_or_default()),
        }
    }

    fn text(&self, row: usize, form: TextForm) -> String {
        let digits = if let Column::Param(param) = self { param.digits } else { 0 };
        match (self.cell(row), form) {
            (AnyCell::Note(cell), TextForm::Full) => cell.to_string(),
            (AnyCell::Note(cell), TextForm::Sparse) => cell.short_text(),
            // The width of a value of its size with the sign for a glide.
            (AnyCell::Param(cell), TextForm::Full) => format!("{:<1$}", cell.text(digits), usize::from(digits) + 1),
            (AnyCell::Param(cell), TextForm::Sparse) => cell.text(digits),
        }
    }

    fn is_empty_at(&self, row: usize) -> bool {
        match self.cell(row) {
            AnyCell::Note(cell) => cell.is_empty(),
            AnyCell::Param(cell) => cell == ParamCell::default(),
        }
    }
}

impl Track {
    fn text(&self, row: usize, form: TextForm) -> String {
        let filled = self.columns.iter().rposition(|column| !column.is_empty_at(row)).map_or(1, |last| last + 1);
        let shown = if form == TextForm::Full { self.columns.len() } else { filled.min(self.columns.len()) };
        let texts: Vec<_> = self.columns[..shown].iter().map(|column| column.text(row, form)).collect();
        texts.join("  ")
    }

    fn is_empty_at(&self, row: usize) -> bool {
        self.columns.iter().all(|column| column.is_empty_at(row))
    }
}

impl Pattern {
    /// Digits of a row number.
    fn row_digits(&self) -> usize {
        format!("{:X}", self.rows.max(1) - 1).len().max(2)
    }

    /// One row as a line of text, with its number.
    pub fn row_text(&self, row: u32, form: TextForm) -> String {
        let at = row as usize;
        let filled = self.tracks.iter().rposition(|track| !track.is_empty_at(at)).map_or(0, |last| last + 1);
        let shown = if form == TextForm::Full { self.tracks.len() } else { filled };
        let tracks: Vec<_> = self.tracks[..shown].iter().map(|track| track.text(at, form)).collect();
        let line = format!("{row:0width$X}: {}", tracks.join(" | "), width = self.row_digits());
        line.trim_end().to_owned()
    }

    /// The cells as text. Together with the columns of the pattern it says everything about them:
    /// [`set_text`](Self::set_text) gives the same cells again.
    pub fn to_text(&self, form: TextForm) -> String {
        let is_there = |row: &u32| form == TextForm::Full || self.tracks.iter().any(|track| !track.is_empty_at(*row as usize));
        let mut text = String::new();
        for row in (0..self.rows).filter(is_there) {
            text.push_str(&self.row_text(row, form));
            text.push('\n');
        }
        text
    }

    /// All cells from a text; rows that it does not name become empty. After an error the pattern is as it was.
    ///
    /// A line without a row number is the row after the one before it. Empty lines and lines that begin with `#`
    /// are skipped. Tracks and columns that a line leaves out at its end are empty.
    pub fn set_text(&mut self, text: &str) -> Result<(), NotationError> {
        let lines = self.read(text)?;
        self.clear_all();
        self.put(lines);
        Ok(())
    }

    /// As [`set_text`](Self::set_text), but only the rows of the text change, and in them only the tracks for which
    /// the line has something: `08: | C-5 01` leaves the first track alone, and `08: ... | C-5 01` empties it.
    pub fn write_text(&mut self, text: &str) -> Result<(), NotationError> {
        let lines = self.read(text)?;
        self.put(lines);
        Ok(())
    }

    fn put(&mut self, lines: Vec<(usize, Vec<TrackLine>)>) {
        for (row, tracks) in lines {
            for (track, cells) in self.tracks.iter_mut().zip(tracks) {
                for (column, cell) in track.columns.iter_mut().zip(cells) {
                    match (column, cell) {
                        (Column::Notes(notes), AnyCell::Note(cell)) => notes.cells[row] = cell,
                        (Column::Param(param), AnyCell::Param(cell)) => param.cells[row] = cell,
                        _ => {}
                    }
                }
            }
        }
    }

    fn read(&self, text: &str) -> Result<Vec<(usize, Vec<TrackLine>)>, NotationError> {
        let mut lines: Vec<(usize, Vec<TrackLine>)> = Vec::new();
        let mut seen = vec![false; self.rows as usize];
        let mut next = 0;
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let fail = |(column, message)| NotationError { line: index + 1, column, message };
            let indent = line.chars().take_while(|c| c.is_whitespace()).count();
            let number = line.split_once(':').filter(|(number, _)| hex(number.trim()).is_some());
            let (row, cells, first_column) = match number {
                Some((number, cells)) => (hex(number.trim()).unwrap_or(0) as usize, cells, number.chars().count() + 2),
                None => (next, line, 1),
            };
            if row >= seen.len() {
                let last = self.rows.max(1) - 1;
                let message = format!("there is no row {row:02X}: the pattern has {} rows, 00 to {last:02X}", self.rows);
                return Err(fail((indent + 1, message)));
            }
            if std::mem::replace(&mut seen[row], true) {
                return Err(fail((indent + 1, format!("row {row:02X} is there twice"))));
            }
            lines.push((row, self.read_row(cells, first_column).map_err(fail)?));
            next = row + 1;
        }
        Ok(lines)
    }

    fn read_row(&self, text: &str, first_column: usize) -> Result<Vec<TrackLine>, (usize, String)> {
        let mut tracks = Vec::with_capacity(self.tracks.len());
        let mut column = first_column;
        for (index, piece) in text.split('|').enumerate() {
            let words = words(piece, column);
            match self.tracks.get(index) {
                Some(track) => tracks.push(read_track(track, index, &words)?),
                None => {
                    if let Some(word) = words.first() {
                        let message = format!("this is for track {}, but the pattern has {}", index + 1, self.tracks.len());
                        return Err((word.column, message));
                    }
                }
            }
            column += piece.chars().count() + 1;
        }
        Ok(tracks)
    }
}

/// `index` counts from 0. A piece without words gives no cells at all.
fn read_track(track: &Track, index: usize, words: &[Word]) -> Result<TrackLine, (usize, String)> {
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let mut rest = words;
    let mut cells = Vec::with_capacity(track.columns.len());
    for column in &track.columns {
        // With one column there is nothing to tell apart, and any spacing will do.
        let end = if track.columns.len() == 1 { None } else { rest.iter().skip(1).position(|word| word.gap) };
        let own = &rest[..end.map_or(rest.len(), |at| at + 1)];
        let taken = match column {
            Column::Notes(_) => {
                let (cell, taken) = NoteCell::read(own)?;
                cells.push(AnyCell::Note(cell));
                taken
            }
            Column::Param(_) => {
                let cell = match own.first() {
                    Some(word) => word.text.parse().map_err(|why| (word.column, why))?,
                    None => ParamCell::default(),
                };
                cells.push(AnyCell::Param(cell));
                own.len().min(1)
            }
        };
        rest = &rest[taken..];
    }
    match rest.first() {
        Some(word) => {
            let word_for = |column: &Column| if matches!(column, Column::Notes(_)) { "notes" } else { "values" };
            let columns: Vec<_> = track.columns.iter().map(word_for).collect();
            let has = match columns.join(", ") {
                none if none.is_empty() => "no columns".to_owned(),
                columns => format!("only columns for {columns}"),
            };
            Err((word.column, format!("\"{}\" is too much: track {} \"{}\" has {has}", word.text, index + 1, track.name)))
        }
        None => Ok(cells),
    }
}
