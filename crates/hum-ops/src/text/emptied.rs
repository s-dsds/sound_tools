//! What the lines of a text (`hits`, `line`, `slices`) emptied. Such a line says all of its column from `at=` to `to=`,
//! and without `to=` to the pattern's end, also when `once` lets its own marks end long before. Whoever meant one bar
//! only is told here what went with it.

use super::grid::row_name;
use super::head::At;
use super::names::list;
use super::pattern::{column_names, Op};
use super::units::count;
use hum_song::{Column, NoteCell, ParamCell, Pattern, PatternId, Song};

/// The cells of one column that a line emptied and nothing filled again.
#[derive(Clone, Debug, PartialEq)]
pub struct Emptied {
    pub at: At,
    pub rows: Vec<u32>,
    /// The line did not begin at the top: it was meant for a part of the pattern.
    pub is_part: bool,
}

fn is_full(pattern: &Pattern, (t, c): At, row: u32) -> bool {
    match &pattern.tracks[t].columns[c] {
        Column::Notes(notes) => notes.cells[row as usize] != NoteCell::default(),
        Column::Param(param) => param.cells[row as usize] != ParamCell::default(),
    }
}

/// The cells with something in them that the lines are going to empty.
pub fn full(pattern: &Pattern, ops: &[Op]) -> Vec<Emptied> {
    let ranges = ops.iter().filter_map(|op| match op {
        Op::ClearRows(at, rows) => Some((*at, rows.clone())),
        _ => None,
    });
    ranges.map(|(at, rows)| Emptied { at, is_part: rows.start > 0, rows: rows.filter(|&row| is_full(pattern, at, row)).collect() }).collect()
}

/// Those of them that are empty now.
pub fn since(pattern: &Pattern, mut full: Vec<Emptied>) -> Vec<Emptied> {
    full.iter_mut().for_each(|one| one.rows.retain(|&row| !is_full(pattern, one.at, row)));
    full.retain(|one| !one.rows.is_empty());
    full
}

/// For the answer: ` Emptied 5 cells: Bass 24-3F.`, and how to keep them if the line was meant for a part.
pub fn in_words(song: &Song, id: PatternId, emptied: &[Emptied]) -> String {
    let (Some(pattern), false) = (song.pattern(id), emptied.is_empty()) else { return String::new() };
    let place = |one: &Emptied| {
        let [first, last] = [one.rows[0], one.rows[one.rows.len() - 1]].map(|row| row_name(pattern, row));
        let rows = if first == last { first } else { format!("{first}-{last}") };
        format!("{} {rows}", column_names(song, id, &[one.at]).join(""))
    };
    let cells = count(emptied.iter().map(|one| one.rows.len()).sum(), "cell");
    let mut told = format!(" Emptied {cells}: {}.", list(&emptied.iter().map(place).collect::<Vec<_>>()));
    if emptied.iter().any(|one| one.is_part) {
        told += " A line says all of its column from at= on, to the end of the pattern without to=, with once too. To keep what \
                 is behind it, take this back (history action=undo) and give to=, or write single rows as a grid.";
    }
    told
}

/// `Horns:2 row 3C`.
pub fn place_name(song: &Song, id: PatternId, at: At, row: u32) -> String {
    let row = song.pattern(id).map_or(String::new(), |pattern| row_name(pattern, row));
    format!("{} row {row}", column_names(song, id, &[at]).join(""))
}
