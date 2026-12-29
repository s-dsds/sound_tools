//! Chords that a line half ends. A `line` that begins with `===`, or with fewer notes than are held, speaks for as many
//! columns as it writes there: the other notes of a chord that an earlier line or pattern began sound on. Whoever wrote it
//! is told so, and that `===+` ends them all.

use super::find::pattern_name;
use super::grid::row_name;
use super::head::{voices, At};
use super::names::list;
use super::pattern::{column_names, Op, Stroke};
use super::strokes::{Ends, First};
use hum_song::{Column, Note, NoteCell, Pattern, PatternId, Song};
use std::ops::Range;

/// A `line` of notes.
pub struct Melody {
    /// Its first column.
    pub at: At,
    pub rows: Range<u32>,
    pub ends: Ends,
}

/// `===+` ends all columns to its right, also those that lines after it have made. What the text says there stays.
pub fn end_later_columns(pattern: &Pattern, melodies: &[Melody], ops: &[Op]) -> Vec<Op> {
    let mut more = Vec::new();
    for Melody { at, ends, .. } in melodies {
        let later = voices(&pattern.tracks[at.0]).into_iter().filter(|&column| column >= at.1).skip(ends.width);
        for place in later.map(|column| (at.0, column)) {
            let is_said = |row: u32| ops.iter().any(|op| matches!(op, Op::Cell(other, at, _) if (*other, *at) == (place, row)));
            more.extend(ends.all.iter().filter(|(row, _)| !is_said(*row)).map(|&(row, cell)| Op::Cell(place, row, Stroke::Note(cell))));
        }
    }
    more
}

/// More lines than this say nothing new.
const MOST: usize = 6;

fn cells(pattern: &Pattern, (t, c): At) -> &[NoteCell] {
    match &pattern.tracks[t].columns[c] {
        Column::Notes(notes) => &notes.cells,
        Column::Param(_) => &[],
    }
}

/// The last note or end of a note before a row.
fn last(cells: &[NoteCell], before: usize) -> Option<(usize, Note)> {
    cells[..before.min(cells.len())].iter().rposition(|cell| cell.note != Note::Empty).map(|row| (row, cells[row].note))
}

fn last_key(cells: &[NoteCell], before: usize) -> Option<usize> {
    cells[..before.min(cells.len())].iter().rposition(|cell| matches!(cell.note, Note::Key(_)))
}

/// What each line leaves sounding, for the answer. Notes of one chord are those that begin in the same row; a column with a
/// line of its own there is a voice of its own, and may be held on purpose.
pub fn warn(song: &Song, id: PatternId, melodies: &[Melody]) -> Vec<String> {
    let Some(pattern) = song.pattern(id) else { return Vec::new() };
    let mut told = Vec::new();
    // Each note once: its column, and the row if it began in this pattern.
    let mut known: Vec<(At, Option<usize>)> = Vec::new();
    for Melody { at, ends, .. } in melodies {
        let Some((row, first)) = ends.first else { continue };
        let has_line = |place: At| melodies.iter().any(|other| other.at == place && other.rows.contains(&row));
        let others = voices(&pattern.tracks[at.0]).into_iter().filter(|&column| column > at.1).map(|column| (at.0, column));
        let silent = |place: &At| cells(pattern, *place)[row as usize].note == Note::Empty && !has_line(*place);
        let others: Vec<At> = others.filter(silent).collect();
        let began = last_key(cells(pattern, *at), row as usize);
        let (mut here, mut open) = (Vec::new(), Vec::new());
        for &place in &others {
            let began_at = last(cells(pattern, place), row as usize).map(|(start, _)| start);
            if known.contains(&(place, began_at)) {
                continue;
            }
            let cells = cells(pattern, place);
            match last(cells, row as usize) {
                Some((start, note @ Note::Key(_))) if Some(start) == began => {
                    let end = cells[row as usize..].iter().position(|cell| cell.note != Note::Empty);
                    let end = end.map_or("the end of the pattern".to_owned(), |rows| format!("row {}", row_name(pattern, row + rows as u32)));
                    known.push((place, began_at));
                    here.push(format!("{} {note} to {end}", column_names(song, id, &[place]).join("")));
                }
                None => open.push(place),
                _ => {}
            }
        }
        let place = column_names(song, id, &[*at]).join("");
        let row = row_name(pattern, row);
        let (begins, cure) = match first {
            First::Off => (
                format!("line {place} begins with a note-off in row {row}, which ends the note of its own column alone"),
                "Write ===+ there to end the notes of all columns to its right too.",
            ),
            First::Notes => (
                format!("line {place} begins in row {row} with fewer notes than the chord before it had"),
                "Put a ===+ before it to end the notes of all columns, if that is not meant.",
            ),
        };
        if !here.is_empty() {
            told.push(format!("{begins}; of the chord before it sound on: {}. {cure}", list(&here)));
        }
        // A pattern that begins with a note-off may be there to follow itself.
        let before = song.patterns.iter().filter(|other| other.id != id || first == First::Off);
        if let Some((names, columns)) = left_open(song, before.map(|other| &**other), pattern, *at, &open) {
            known.extend(columns.iter().map(|&place| (place, None)));
            let columns = list(&column_names(song, id, &columns));
            told.push(format!("{begins}. Where this pattern comes behind {names}, whose last chord is not ended, that sounds on in {columns}. {cure}"));
        }
    }
    told.truncate(MOST);
    told
}

/// The patterns that end with a chord of this track still sounding, and which of the columns hold it.
fn left_open<'a>(
    song: &Song,
    before: impl Iterator<Item = &'a Pattern>,
    pattern: &Pattern,
    at: At,
    places: &[At],
) -> Option<(String, Vec<At>)> {
    let voice = |place: At| voices(&pattern.tracks[place.0]).iter().position(|&column| column == place.1);
    let instrument = pattern.tracks[at.0].instrument;
    let (mut names, mut open) = (Vec::new(), Vec::new());
    // The track that a pattern has for the instrument, as the sequencer finds it.
    let nth = pattern.tracks[..at.0].iter().filter(|track| track.instrument == instrument).count();
    for other in before {
        let there = other.tracks.iter().enumerate().filter(|(_, track)| track.instrument == instrument).nth(nth);
        let Some((t, track)) = there.filter(|(_, track)| !track.muted) else { continue };
        let of = |place: At| voices(track).get(voice(place)?).map(|&column| cells(other, (t, column)));
        let Some(began) = of(at).and_then(|cells| last_key(cells, cells.len())) else { continue };
        let held = |place: &&At| {
            of(**place).and_then(|cells| last(cells, cells.len())).is_some_and(|(row, note)| row == began && matches!(note, Note::Key(_)))
        };
        let held: Vec<At> = places.iter().filter(held).copied().collect();
        if !held.is_empty() {
            names.push(pattern_name(song, other.id));
            open.extend(held);
        }
    }
    open.sort_unstable();
    open.dedup();
    let more = names.len().saturating_sub(3);
    names.truncate(3);
    let names = if more > 0 { format!("{} or {more} more", names.join(", ")) } else { names.join(" or ") };
    (!open.is_empty()).then_some((names, open))
}
