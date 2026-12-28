//! Changing a pattern. Every function either does all of its work or refuses and changes nothing, and every column
//! keeps one cell for each row.
//!
//! Rows, tracks and columns count from 0 here.

use crate::room;
use crate::{Column, Edit, EditError, Fx, MachineId, Note, NoteCell, NoteColumn, ParamCell, ParamColumn, ParamTarget};
use crate::{Pattern, Shown, Track, MAX_ROWS, TOP_KEY};
use serde::{Deserialize, Serialize};

/// What a new track is made of: `TrackSpec::notes("Bass", 3, 2).value(cutoff)` is a track with two note columns for
/// instrument 3 and a column for a parameter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackSpec {
    pub name: String,
    pub instrument: u8,
    pub columns: Vec<ColumnSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnSpec {
    Notes,
    /// `digits` is 2 or 4.
    Param { target: ParamTarget, digits: u8 },
}

impl TrackSpec {
    pub fn notes(name: &str, instrument: u8, columns: usize) -> Self {
        Self { name: name.to_owned(), instrument, columns: vec![ColumnSpec::Notes; columns] }
    }

    /// A track without notes; add to it with [`value`](Self::value).
    pub fn values(name: &str) -> Self {
        Self::notes(name, 0, 0)
    }

    /// One more column, for a parameter, in two digits.
    pub fn value(mut self, machine: MachineId, param: u32) -> Self {
        self.columns.push(ColumnSpec::Param { target: ParamTarget { machine, param }, digits: 2 });
        self
    }

    /// As [`value`](Self::value), in four digits.
    pub fn fine_value(mut self, machine: MachineId, param: u32) -> Self {
        self.columns.push(ColumnSpec::Param { target: ParamTarget { machine, param }, digits: 4 });
        self
    }

    pub(crate) fn build(&self, rows: u32) -> Edit<Track> {
        let columns = self.columns.iter().map(|column| column.build(rows)).collect::<Edit<_>>()?;
        Ok(Track { name: self.name.clone(), instrument: self.instrument, muted: false, collapsed: false, columns })
    }
}

impl ColumnSpec {
    pub(crate) fn build(&self, rows: u32) -> Edit<Column> {
        let rows = rows as usize;
        Ok(match *self {
            ColumnSpec::Notes => Column::Notes(NoteColumn { cells: vec![NoteCell::default(); rows], shown: Shown::default() }),
            ColumnSpec::Param { digits, .. } if digits != 2 && digits != 4 => {
                return Err(EditError::BadValue(format!("a value column has 2 or 4 digits, not {digits}")));
            }
            ColumnSpec::Param { target, digits } => {
                Column::Param(ParamColumn { target, cells: vec![ParamCell::default(); rows], digits })
            }
        })
    }

    pub fn target(&self) -> Option<ParamTarget> {
        match self {
            ColumnSpec::Notes => None,
            ColumnSpec::Param { target, .. } => Some(*target),
        }
    }
}

/// One cell of a pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub track: usize,
    pub column: usize,
    pub row: u32,
}

/// A rectangle of cells, both corners included. Its columns are all those from the first to the last, across tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub first: Place,
    pub last: Place,
}

/// Cells taken out of a pattern, to be put somewhere else.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cells {
    /// All of the same length.
    pub columns: Vec<CellColumn>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellColumn {
    Notes(Vec<NoteCell>),
    Param(Vec<ParamCell>),
}

impl Cells {
    pub fn rows(&self) -> usize {
        self.columns.first().map_or(0, CellColumn::len)
    }

    /// Leaves out what is beyond this many rows and columns, for pasting near the edge of a pattern.
    pub fn crop(&mut self, rows: usize, columns: usize) {
        self.columns.truncate(columns);
        self.columns.iter_mut().for_each(|column| match column {
            CellColumn::Notes(cells) => cells.truncate(rows),
            CellColumn::Param(cells) => cells.truncate(rows),
        });
    }
}

impl CellColumn {
    fn len(&self) -> usize {
        match self {
            CellColumn::Notes(cells) => cells.len(),
            CellColumn::Param(cells) => cells.len(),
        }
    }
}

/// What rows are inserted into or taken out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// All tracks, and the curves over the pattern.
    Pattern,
    Track(usize),
    Column { track: usize, column: usize },
}

impl NoteCell {
    /// The cell as it can be written, or why it cannot. Effect letters become capitals.
    pub fn checked(mut self) -> Edit<Self> {
        let bad = |why: String| Err(EditError::BadValue(why));
        match self.note {
            Note::Key(key) if key > TOP_KEY => return bad(format!("key {key} is above B-9, the highest note (key {TOP_KEY})")),
            _ => {}
        }
        if let Some(volume) = self.volume.filter(|&v| v > 0x7F) {
            return bad(format!("the volume goes from 00 to 7F, not {volume:02X}"));
        }
        if let Some(pan) = self.pan.filter(|&p| p > 0x80) {
            return bad(format!("the pan goes from 00 to 80, not {pan:02X}"));
        }
        for fx in &mut self.fx {
            fx.command = fx.command.to_ascii_uppercase();
            if fx.command == 0 {
                *fx = Fx::default();
            } else if !fx.command.is_ascii_alphanumeric() {
                return bad(format!("effect command {} is neither a letter nor a digit", fx.command));
            }
        }
        Ok(self)
    }
}

impl Column {
    pub fn len(&self) -> usize {
        match self {
            Column::Notes(notes) => notes.cells.len(),
            Column::Param(param) => param.cells.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn resize(&mut self, rows: usize) {
        match self {
            Column::Notes(notes) => notes.cells.resize(rows, NoteCell::default()),
            Column::Param(param) => param.cells.resize(rows, ParamCell::default()),
        }
    }

    fn clear(&mut self, rows: std::ops::Range<usize>) {
        match self {
            Column::Notes(notes) => notes.cells[rows].fill(NoteCell::default()),
            Column::Param(param) => param.cells[rows].fill(ParamCell::default()),
        }
    }

    /// Moves the cells from `row` on; what leaves the column at its end is gone.
    fn shift(&mut self, row: usize, count: usize, insert: bool) {
        fn shift<T: Default + Clone>(cells: &mut [T], count: usize, insert: bool) {
            let count = count.min(cells.len());
            if insert {
                cells.rotate_right(count);
                cells[..count].fill(T::default());
            } else {
                cells.rotate_left(count);
                let kept = cells.len() - count;
                cells[kept..].fill(T::default());
            }
        }
        match self {
            Column::Notes(notes) => shift(&mut notes.cells[row..], count, insert),
            Column::Param(param) => shift(&mut param.cells[row..], count, insert),
        }
    }
}

impl Pattern {
    fn check_row(&self, row: u32) -> Edit<usize> {
        if row < self.rows {
            Ok(row as usize)
        } else {
            Err(EditError::NoRow { row, rows: self.rows })
        }
    }

    pub fn column(&self, track: usize, column: usize) -> Edit<&Column> {
        let columns = &self.tracks.get(track).ok_or(EditError::NoTrack(track))?.columns;
        columns.get(column).ok_or(EditError::NoColumn { track, column })
    }

    pub(crate) fn column_mut(&mut self, track: usize, column: usize) -> Edit<&mut Column> {
        let columns = &mut self.tracks.get_mut(track).ok_or(EditError::NoTrack(track))?.columns;
        columns.get_mut(column).ok_or(EditError::NoColumn { track, column })
    }

    pub fn note(&self, at: Place) -> Edit<NoteCell> {
        let row = self.check_row(at.row)?;
        match self.column(at.track, at.column)? {
            Column::Notes(notes) => Ok(notes.cells[row]),
            Column::Param(_) => Err(EditError::WrongColumn { track: at.track, column: at.column, wanted: "notes" }),
        }
    }

    pub fn set_note(&mut self, at: Place, cell: NoteCell) -> Edit {
        let (row, cell) = (self.check_row(at.row)?, cell.checked()?);
        match self.column_mut(at.track, at.column)? {
            Column::Notes(notes) => notes.cells[row] = cell,
            Column::Param(_) => return Err(EditError::WrongColumn { track: at.track, column: at.column, wanted: "notes" }),
        }
        Ok(())
    }

    pub fn value(&self, at: Place) -> Edit<ParamCell> {
        let row = self.check_row(at.row)?;
        match self.column(at.track, at.column)? {
            Column::Param(param) => Ok(param.cells[row]),
            Column::Notes(_) => Err(EditError::WrongColumn { track: at.track, column: at.column, wanted: "values" }),
        }
    }

    pub fn set_value(&mut self, at: Place, cell: ParamCell) -> Edit {
        let row = self.check_row(at.row)?;
        match self.column_mut(at.track, at.column)? {
            Column::Param(param) => param.cells[row] = cell,
            Column::Notes(_) => return Err(EditError::WrongColumn { track: at.track, column: at.column, wanted: "values" }),
        }
        Ok(())
    }

    /// Reads one cell from text, whatever its column holds.
    pub fn set_cell_text(&mut self, at: Place, text: &str) -> Edit {
        match self.column(at.track, at.column)? {
            Column::Notes(_) => self.set_note(at, text.parse()?),
            Column::Param(_) => self.set_value(at, text.trim().parse().map_err(EditError::BadValue)?),
        }
    }

    /// All cells of the pattern as one block, or nothing if it has no columns.
    pub fn all(&self) -> Option<Block> {
        let first = self.tracks.iter().position(|track| !track.columns.is_empty())?;
        let last = self.tracks.iter().rposition(|track| !track.columns.is_empty())?;
        let last_column = self.tracks[last].columns.len() - 1;
        Some(Block {
            first: Place { track: first, column: 0, row: 0 },
            last: Place { track: last, column: last_column, row: self.rows.checked_sub(1)? },
        })
    }

    /// Every column of the pattern as (track, column), from left to right.
    pub fn places(&self) -> Vec<(usize, usize)> {
        let tracks = self.tracks.iter().enumerate();
        tracks.flat_map(|(track, t)| (0..t.columns.len()).map(move |column| (track, column))).collect()
    }

    /// The columns and rows of a block, with its corners in any order.
    fn inside(&self, block: Block) -> Edit<(Vec<(usize, usize)>, std::ops::Range<usize>)> {
        let Block { first, last } = block;
        self.column(first.track, first.column)?;
        self.column(last.track, last.column)?;
        let (a, b) = (self.check_row(first.row)?, self.check_row(last.row)?);
        let (left, right) = ((first.track, first.column), (last.track, last.column));
        let (left, right) = (left.min(right), left.max(right));
        let columns = self.places().into_iter().filter(|place| (left..=right).contains(place)).collect();
        Ok((columns, a.min(b)..a.max(b) + 1))
    }

    pub fn read_block(&self, block: Block) -> Edit<Cells> {
        let (columns, rows) = self.inside(block)?;
        let read = |&(track, column): &(usize, usize)| {
            Ok(match self.column(track, column)? {
                Column::Notes(notes) => CellColumn::Notes(notes.cells[rows.clone()].to_vec()),
                Column::Param(param) => CellColumn::Param(param.cells[rows.clone()].to_vec()),
            })
        };
        Ok(Cells { columns: columns.iter().map(read).collect::<Edit<_>>()? })
    }

    /// Puts cells over those that are there, `at` being the upper left one. All of them must fit, and notes go only
    /// into note columns; [`Cells::crop`] cuts a block down to the room there is.
    pub fn write_block(&mut self, at: Place, cells: &Cells) -> Edit {
        self.column(at.track, at.column)?;
        let top = self.check_row(at.row)?;
        let end = top + cells.rows();
        if end > self.rows as usize {
            return Err(EditError::NoRow { row: end as u32 - 1, rows: self.rows });
        }
        let places: Vec<_> = self.places().into_iter().filter(|&place| place >= (at.track, at.column)).collect();
        if cells.columns.len() > places.len() {
            return Err(EditError::NoTrack(self.tracks.len()));
        }
        let mut ready = Vec::with_capacity(cells.columns.len());
        for (&(track, column), new) in places.iter().zip(&cells.columns) {
            if new.len() != cells.rows() {
                return Err(EditError::BadValue("the columns of the block are not of the same length".to_owned()));
            }
            ready.push(match (self.column(track, column)?, new) {
                (Column::Notes(_), CellColumn::Notes(cells)) => {
                    CellColumn::Notes(cells.iter().map(|cell| cell.checked()).collect::<Edit<_>>()?)
                }
                (Column::Param(_), CellColumn::Param(cells)) => CellColumn::Param(cells.clone()),
                (Column::Param(_), _) => return Err(EditError::WrongColumn { track, column, wanted: "notes" }),
                (Column::Notes(_), _) => return Err(EditError::WrongColumn { track, column, wanted: "values" }),
            });
        }
        for ((track, column), new) in places.into_iter().zip(ready) {
            match (self.column_mut(track, column)?, new) {
                (Column::Notes(notes), CellColumn::Notes(new)) => notes.cells[top..end].copy_from_slice(&new),
                (Column::Param(param), CellColumn::Param(new)) => param.cells[top..end].copy_from_slice(&new),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn clear_block(&mut self, block: Block) -> Edit {
        let (columns, rows) = self.inside(block)?;
        for (track, column) in columns {
            self.column_mut(track, column)?.clear(rows.clone());
        }
        Ok(())
    }

    /// Clears every cell; tracks and columns stay.
    pub fn clear_all(&mut self) {
        self.tracks.iter_mut().flat_map(|track| &mut track.columns).for_each(|column| column.clear(0..column.len()));
    }

    /// Moves the notes of a block by semitones. If one of them would leave the range, none moves.
    pub fn transpose_block(&mut self, block: Block, semitones: i32) -> Edit {
        let (columns, rows) = self.inside(block)?;
        let moved = |key: u8| i32::from(key).checked_add(semitones).filter(|key| (0..=i32::from(TOP_KEY)).contains(key));
        for change in [false, true] {
            for &(track, column) in &columns {
                let Column::Notes(notes) = self.column_mut(track, column)? else { continue };
                for row in rows.clone() {
                    let Note::Key(key) = notes.cells[row].note else { continue };
                    match moved(key) {
                        Some(key) if change => notes.cells[row].note = Note::Key(key as u8),
                        Some(_) => {}
                        None => return Err(EditError::KeyOutOfRange { track, column, row: row as u32 }),
                    }
                }
            }
        }
        Ok(())
    }

    fn scope(&self, scope: Scope) -> Edit<Vec<(usize, usize)>> {
        match scope {
            Scope::Pattern => Ok(self.places()),
            Scope::Track(track) if track >= self.tracks.len() => Err(EditError::NoTrack(track)),
            Scope::Track(track) => Ok(self.places().into_iter().filter(|place| place.0 == track).collect()),
            Scope::Column { track, column } => self.column(track, column).map(|_| vec![(track, column)]),
        }
    }

    /// Makes room at `row`: the cells from there on move down, and the last ones leave the pattern, whose size stays.
    pub fn insert_rows(&mut self, scope: Scope, row: u32, count: u32) -> Edit {
        self.shift_rows(scope, row, count, true)
    }

    /// Takes rows out: the cells below move up, and empty ones come in at the end.
    pub fn delete_rows(&mut self, scope: Scope, row: u32, count: u32) -> Edit {
        self.shift_rows(scope, row, count, false)
    }

    fn shift_rows(&mut self, scope: Scope, row: u32, count: u32, insert: bool) -> Edit {
        let from = self.check_row(row)?;
        for (track, column) in self.scope(scope)? {
            self.column_mut(track, column)?.shift(from, count as usize, insert);
        }
        if scope == Scope::Pattern {
            let (start, count) = (f64::from(row), f64::from(count));
            for curve in &mut self.curves {
                if !insert {
                    curve.points.retain(|point| point.at < start || point.at >= start + count);
                }
                for point in curve.points.iter_mut().filter(|point| point.at >= start) {
                    point.at += if insert { count } else { -count };
                }
            }
        }
        Ok(())
    }

    /// Cells beyond the new end are gone; new rows are empty.
    pub fn resize(&mut self, rows: u32) -> Edit {
        check_rows(rows)?;
        room::check_size(&self.name, rows, room::columns(self)).map_err(EditError::BadValue)?;
        self.tracks.iter_mut().flat_map(|track| &mut track.columns).for_each(|column| column.resize(rows as usize));
        self.rows = rows;
        Ok(())
    }

    pub fn remove_track(&mut self, track: usize) -> Edit<Track> {
        if track >= self.tracks.len() {
            return Err(EditError::NoTrack(track));
        }
        Ok(self.tracks.remove(track))
    }

    /// `to` is where the track is afterwards.
    pub fn move_track(&mut self, from: usize, to: usize) -> Edit {
        if to >= self.tracks.len() {
            return Err(EditError::NoTrack(to));
        }
        let track = self.remove_track(from)?;
        self.tracks.insert(to, track);
        Ok(())
    }

    pub fn remove_column(&mut self, track: usize, column: usize) -> Edit<Column> {
        self.column(track, column)?;
        Ok(self.tracks[track].columns.remove(column))
    }

    /// Moves a column within its track or into another one, whatever machine it is for. `to` is where it is
    /// afterwards.
    pub fn move_column(&mut self, from: (usize, usize), to: (usize, usize)) -> Edit {
        self.column(from.0, from.1)?;
        let room = self.tracks.get(to.0).ok_or(EditError::NoTrack(to.0))?.columns.len();
        let last = if from.0 == to.0 { room - 1 } else { room };
        if to.1 > last {
            return Err(EditError::NoColumn { track: to.0, column: to.1 });
        }
        let column = self.remove_column(from.0, from.1)?;
        self.tracks[to.0].columns.insert(to.1, column);
        Ok(())
    }
}

pub(crate) fn check_rows(rows: u32) -> Edit {
    if (1..=MAX_ROWS).contains(&rows) {
        return Ok(());
    }
    Err(EditError::BadValue(format!("a pattern has 1 to {MAX_ROWS} rows, not {rows}")))
}
