//! Copied cells, and how they find their columns in a pattern of another shape.

use crate::block_edit::span;
use hum_song::{Block, CellColumn, Column, Edit, Note, NoteCell, ParamCell, ParamTarget, Pattern, Place, Scope};

/// A block taken out of a pattern, with the tracks its columns came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub rows: usize,
    pub tracks: Vec<Vec<Copied>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub cells: CellColumn,
    /// The parameter of a column of values.
    target: Option<ParamTarget>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The cells replace those that are there.
    Over,
    /// The rows from the cursor on move down first.
    Insert,
    /// Only into fields that are empty.
    Mixed,
}

impl Clip {
    pub fn of(pattern: &Pattern, block: Block) -> Self {
        let (columns, rows) = span(pattern, block);
        let mut clip = Self { rows: rows.len(), tracks: Vec::new() };
        let mut last = None;
        for (track, column) in columns {
            if last != Some(track) {
                clip.tracks.push(Vec::new());
                last = Some(track);
            }
            let copied = match &pattern.tracks[track].columns[column] {
                Column::Notes(notes) => Copied { cells: CellColumn::Notes(notes.cells[rows.clone()].to_vec()), target: None },
                Column::Param(param) => {
                    Copied { cells: CellColumn::Param(param.cells[rows.clone()].to_vec()), target: Some(param.target) }
                }
            };
            clip.tracks.last_mut().expect("one was begun").push(copied);
        }
        clip
    }

    pub fn columns(&self) -> usize {
        self.tracks.iter().map(Vec::len).sum()
    }

    /// Where each column of the clip goes when it is pasted at a place: notes into note columns and values into
    /// columns of values, track by track. The first one goes to the column under the cursor if that takes it;
    /// after that a column of values looks for its own parameter first. None for those that find no column.
    fn places(&self, pattern: &Pattern, at: Place) -> Vec<(&Copied, Option<(usize, usize)>)> {
        let mut places = Vec::new();
        for (index, copied) in self.tracks.iter().enumerate() {
            let track = at.track + index;
            let columns = pattern.tracks.get(track).map_or(&[][..], |track| &track.columns);
            let mut taken = vec![false; columns.len()];
            // The first track of the clip begins at the cursor's column, the others at their first.
            let mut from = if index == 0 { at.column } else { 0 };
            for (nth, column) in copied.iter().enumerate() {
                let same_kind = |i: &usize| matches!(columns[*i], Column::Param(_)) == column.target.is_some();
                let own = |i: &usize| matches!(&columns[*i], Column::Param(param) if Some(param.target) == column.target);
                let free = |i: &usize| !taken[*i];
                let here = Some(from).filter(|i| index == 0 && nth == 0 && *i < columns.len()).filter(same_kind);
                let named = || (0..columns.len()).filter(free).find(own);
                let next = || (from..columns.len()).filter(free).find(same_kind);
                // The cursor may stand on the wrong kind of column with the right one before it.
                let before = || (0..columns.len()).filter(free).find(same_kind).filter(|_| index == 0 && nth == 0);
                let found = here.or_else(named).or_else(next).or_else(before);
                if let Some(i) = found {
                    taken[i] = true;
                    if column.target.is_none() {
                        from = i + 1;
                    }
                }
                places.push((column, found.map(|i| (track, i))));
            }
        }
        places
    }

    /// Answers how many columns found no place.
    pub fn paste(&self, pattern: &mut Pattern, at: Place, how: How) -> Edit<usize> {
        let places = self.places(pattern, at);
        let missed = places.iter().filter(|(_, place)| place.is_none()).count();
        for (copied, place) in places {
            let Some((track, column)) = place else { continue };
            if how == How::Insert {
                pattern.insert_rows(Scope::Column { track, column }, at.row, self.rows as u32)?;
            }
            let from = (at.row as usize).min(pattern.rows as usize);
            match (&mut pattern.tracks[track].columns[column], &copied.cells) {
                (Column::Notes(notes), CellColumn::Notes(new)) => {
                    let write = |(cell, new): (&mut NoteCell, &NoteCell)| {
                        *cell = if how == How::Mixed { mixed(*cell, *new) } else { *new };
                    };
                    notes.cells[from..].iter_mut().zip(new).for_each(write);
                }
                (Column::Param(param), CellColumn::Param(new)) => {
                    let write = |(cell, new): (&mut ParamCell, &ParamCell)| {
                        if how != How::Mixed || cell.value.is_none() {
                            *cell = *new;
                        }
                    };
                    param.cells[from..].iter_mut().zip(new).for_each(write);
                }
                _ => {}
            }
        }
        Ok(missed)
    }
}

/// What is there stays; the empty fields take what comes. A delay belongs to its note and comes only with it.
fn mixed(there: NoteCell, new: NoteCell) -> NoteCell {
    let mut cell = there;
    if there.note == Note::Empty {
        (cell.note, cell.delay) = (new.note, if there.delay == 0 { new.delay } else { there.delay });
    }
    if there.instrument == 0 {
        cell.instrument = new.instrument;
    }
    cell.volume = there.volume.or(new.volume);
    cell.pan = there.pan.or(new.pan);
    for (fx, new) in cell.fx.iter_mut().zip(new.fx) {
        if fx.command == 0 {
            *fx = new;
        }
    }
    cell
}
