//! What a marked block can have done to it, beyond what hum-song brings.

use crate::fields::Field;
use hum_song::{Block, Column, Edit, EditError, Fx, Note, NoteCell, ParamCell, Pattern, Place, Track};
use std::ops::Range;

/// The loudest a volume can be, and what a note without one plays at.
pub const FULL: u8 = 0x7F;

/// The columns and rows of a block, whichever way round its corners are.
pub fn span(pattern: &Pattern, block: Block) -> (Vec<(usize, usize)>, Range<usize>) {
    let ends = |place: Place| (place.track, place.column);
    let (left, right) = (ends(block.first).min(ends(block.last)), ends(block.first).max(ends(block.last)));
    let (top, bottom) = (block.first.row.min(block.last.row), block.first.row.max(block.last.row));
    let columns = pattern.places().into_iter().filter(|place| (left..=right).contains(place)).collect();
    (columns, top as usize..(bottom as usize + 1).min(pattern.rows as usize))
}

/// The upper left corner first.
pub fn sorted(block: Block) -> Block {
    let (a, b) = (block.first, block.last);
    let left = (a.track, a.column).min((b.track, b.column));
    let right = (a.track, a.column).max((b.track, b.column));
    let corner = |(track, column), row| Place { track, column, row };
    Block { first: corner(left, a.row.min(b.row)), last: corner(right, a.row.max(b.row)) }
}

fn columns_mut(pattern: &mut Pattern, block: Block, mut change: impl FnMut(&TrackPart, &mut Column)) {
    let (columns, rows) = span(pattern, block);
    for (track, column) in columns {
        let Track { instrument, columns, .. } = &mut pattern.tracks[track];
        change(&TrackPart { instrument: *instrument, rows: rows.clone() }, &mut columns[column]);
    }
}

struct TrackPart {
    instrument: u8,
    rows: Range<usize>,
}

/// Every note of the block gets this instrument: none is written where the track's own is meant and the numbers
/// are hidden. Answers how many notes there were.
pub fn set_instrument(pattern: &mut Pattern, block: Block, number: u8) -> usize {
    let mut count = 0;
    columns_mut(pattern, block, |track, column| {
        let Column::Notes(notes) = column else { return };
        let written = if number == track.instrument && !notes.shown.instrument { 0 } else { number };
        for cell in notes.cells[track.rows.clone()].iter_mut().filter(|cell| matches!(cell.note, Note::Key(_))) {
            cell.instrument = written;
            count += 1;
        }
    });
    count
}

/// Every note gets this volume, and so does every volume that stands alone.
pub fn set_volume(pattern: &mut Pattern, block: Block, volume: u8) -> usize {
    let mut count = 0;
    columns_mut(pattern, block, |track, column| {
        let Column::Notes(notes) = column else { return };
        for cell in notes.cells[track.rows.clone()].iter_mut() {
            if matches!(cell.note, Note::Key(_)) || cell.volume.is_some() {
                cell.volume = Some(volume.min(FULL));
                count += 1;
            }
        }
    });
    count
}

fn loudness(cell: &NoteCell) -> Option<u8> {
    cell.volume.or(matches!(cell.note, Note::Key(_)).then_some(FULL))
}

/// Multiplies the volumes: by `from` in the first row, by `to` in the last one, and in between by what lies
/// between. A note without a volume is a full one.
pub fn scale(pattern: &mut Pattern, block: Block, from: f64, to: f64) -> usize {
    let mut count = 0;
    columns_mut(pattern, block, |track, column| {
        let Column::Notes(notes) = column else { return };
        let last = (track.rows.len().max(2) - 1) as f64;
        for (row, cell) in notes.cells[track.rows.clone()].iter_mut().enumerate() {
            if let Some(volume) = loudness(cell) {
                let by = from + (to - from) * row as f64 / last;
                cell.volume = Some((f64::from(volume) * by).round().clamp(0.0, f64::from(FULL)) as u8);
                count += 1;
            }
        }
    });
    count
}

/// A straight line from the first value of a field in the block to its last one, in every column that has two.
/// Answers how many columns that were.
pub fn ramp(pattern: &mut Pattern, block: Block, field: Field) -> Edit<usize> {
    let (columns, rows) = span(pattern, block);
    let mut count = 0;
    for (track, column) in columns {
        let done = match &mut pattern.tracks[track].columns[column] {
            Column::Notes(notes) => ramp_notes(&mut notes.cells[rows.clone()], field)?,
            Column::Param(param) if field == Field::Value => ramp_values(&mut param.cells[rows.clone()]),
            Column::Param(_) => false,
        };
        count += usize::from(done);
    }
    if count == 0 {
        return Err(EditError::BadValue("a ramp needs a value in two rows of the block".to_owned()));
    }
    Ok(count)
}

/// Fills `cells` between the first and the last one that `read` finds a number in.
fn line<T>(cells: &mut [T], read: impl Fn(&T) -> Option<f64>, mut write: impl FnMut(&mut T, f64)) -> bool {
    let first = cells.iter().position(|cell| read(cell).is_some());
    let last = cells.iter().rposition(|cell| read(cell).is_some());
    let (Some(first), Some(last)) = (first, last) else { return false };
    let (Some(from), Some(to)) = (read(&cells[first]), read(&cells[last])) else { return false };
    if first == last {
        return false;
    }
    for (step, cell) in cells[first..=last].iter_mut().enumerate() {
        write(cell, (from + (to - from) * step as f64 / (last - first) as f64).round());
    }
    true
}

fn ramp_notes(cells: &mut [NoteCell], field: Field) -> Edit<bool> {
    Ok(match field {
        Field::Pan => line(cells, |cell| cell.pan.map(f64::from), |cell, value| cell.pan = Some(value as u8)),
        Field::Effect(which) => {
            let which = usize::from(which);
            let letters: Vec<u8> = cells.iter().map(|cell| cell.fx[which].command).filter(|command| *command != 0).collect();
            if let (Some(first), Some(last)) = (letters.first(), letters.last()) {
                if first != last {
                    let (first, last) = (*first as char, *last as char);
                    return Err(EditError::BadValue(format!("no ramp from effect {first} to effect {last}")));
                }
            }
            let read = |cell: &NoteCell| (cell.fx[which].command != 0).then_some(f64::from(cell.fx[which].value));
            line(cells, read, |cell, value| cell.fx[which] = Fx { command: letters[0], value: value as u8 })
        }
        Field::Delay => {
            let read = |cell: &NoteCell| (cell.delay != 0).then_some(f64::from(cell.delay));
            line(cells, read, |cell, value| {
                if matches!(cell.note, Note::Key(_)) {
                    cell.delay = value as u8;
                }
            })
        }
        Field::Value => false,
        _ => {
            // Notes at the ends that say no volume are full ones; those between are not asked.
            let last = cells.len().saturating_sub(1);
            let ends = [0, last].map(|end| cells.get(end).and_then(loudness));
            let between = cells.iter().take(last).skip(1).filter(|cell| cell.volume.is_some()).count();
            if last == 0 || ends.iter().flatten().count() + between < 2 {
                return Ok(false);
            }
            (cells[0].volume, cells[last].volume) = (ends[0], ends[1]);
            line(cells, |cell| cell.volume.map(f64::from), |cell, value| cell.volume = Some(value as u8))
        }
    })
}

fn ramp_values(cells: &mut [ParamCell]) -> bool {
    let glide = cells.iter().find(|cell| cell.value.is_some()).is_some_and(|cell| cell.glide);
    let read = |cell: &ParamCell| cell.value.map(f64::from);
    line(cells, read, |cell, value| *cell = ParamCell { value: Some(value as u16), glide: cell.glide || glide })
}

/// The block at half its speed: an empty row after each of its rows, over what stands below it. What leaves the
/// pattern at its end is gone. Answers how many rows it has now.
pub fn stretch(pattern: &mut Pattern, block: Block) -> usize {
    let mut length = 0;
    let total = pattern.rows as usize;
    columns_mut(pattern, block, |track, column| {
        let (top, old) = (track.rows.start, track.rows.len());
        length = (old * 2).min(total - top);
        fn spread<T: Copy + Default>(cells: &mut [T], old: usize) {
            for row in (0..cells.len()).rev() {
                cells[row] = if row % 2 == 0 && row / 2 < old { cells[row / 2] } else { T::default() };
            }
        }
        match column {
            Column::Notes(notes) => spread(&mut notes.cells[top..top + length], old),
            Column::Param(param) => spread(&mut param.cells[top..top + length], old),
        }
    });
    length
}

/// The block at twice its speed: every second row is dropped, and the lower half is left empty.
pub fn shrink(pattern: &mut Pattern, block: Block) -> usize {
    let mut length = 0;
    columns_mut(pattern, block, |track, column| {
        length = track.rows.len().div_ceil(2);
        fn gather<T: Copy + Default>(cells: &mut [T]) {
            for row in 0..cells.len() {
                cells[row] = if row * 2 < cells.len() { cells[row * 2] } else { T::default() };
            }
        }
        match column {
            Column::Notes(notes) => gather(&mut notes.cells[track.rows.clone()]),
            Column::Param(param) => gather(&mut param.cells[track.rows.clone()]),
        }
    });
    length
}
