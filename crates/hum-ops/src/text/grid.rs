//! A pattern as a grid, like the screen: a head with the names of the columns, then a line for each row with something in
//! it. Rows, volumes and values are hex as on the screen; a value is in its own words where these say the same.
//!
//! ```text
//! row: Drums (01) | Drums:2 | Bass (02)   | Bass.Cutoff
//! 00:  C-3 .. 7F  | ...     | D-3 .. 60   | 35%~
//! 04:  ...        | D-3     | ...         | ..
//! 10-3F = 00-0F
//! ```

use super::find::target_name;
use super::head::{heads, needs_track_lines, track_name, voices, At};
use super::names::quote;
use super::points;
use super::units::shortest;
use super::value::{Scale, Voice};
use hum_song::{Column, NoteCell, ParamCell, Pattern, Shown, Song};
use std::collections::HashMap;
use std::ops::Range;

/// What of a pattern to write.
#[derive(Clone, Debug, Default)]
pub struct View {
    /// All columns if nothing is said.
    pub places: Option<Vec<At>>,
    pub rows: Option<Range<u32>>,
    /// Every row, also empty ones, and no short form for bars that come again.
    pub full: bool,
    /// Also what only matters on the screen, so that the pattern can be made anew from the text.
    pub all: bool,
}

/// The digits of a row's number.
pub fn row_name(pattern: &Pattern, row: u32) -> String {
    let width = format!("{:X}", pattern.rows.max(1) - 1).len().max(2);
    format!("{row:0width$X}")
}

fn note_cell(column: &Column, row: u32) -> NoteCell {
    match column {
        Column::Notes(notes) => notes.cells.get(row as usize).copied().unwrap_or_default(),
        Column::Param(_) => NoteCell::default(),
    }
}

fn value_cell(column: &Column, row: u32) -> ParamCell {
    match column {
        Column::Param(param) => param.cells.get(row as usize).copied().unwrap_or_default(),
        Column::Notes(_) => ParamCell::default(),
    }
}

/// Nothing if the cell is empty.
type CellText = Option<String>;

/// The lines of the pattern, without a last line break.
pub fn show(song: &Song, voice: &mut dyn Voice, pattern: &Pattern, view: &View) -> String {
    let places = view.places.clone().unwrap_or_else(|| pattern.places());
    let rows = view.rows.clone().unwrap_or(0..pattern.rows);
    let rows = rows.start.min(pattern.rows)..rows.end.min(pattern.rows);
    let mut lines = Vec::new();
    let with_tracks = needs_track_lines(pattern);
    if with_tracks {
        lines.extend((0..pattern.tracks.len()).map(|index| track_line(pattern, index)));
    }
    let mut columns: Vec<Vec<CellText>> = Vec::with_capacity(places.len());
    for &(t, c) in &places {
        let column = &pattern.tracks[t].columns[c];
        columns.push(match column {
            Column::Notes(_) => {
                rows.clone().map(|row| Some(note_cell(column, row)).filter(|cell| !cell.is_empty()).map(|cell| cell.short_text())).collect()
            }
            Column::Param(param) => {
                let (cells, legend) = value_texts(song, voice, param, rows.clone());
                lines.extend(legend);
                cells
            }
        });
    }
    if !places.is_empty() {
        lines.extend(grid_lines(song, pattern, &places, view.full, rows, &columns, with_tracks));
    }
    if view.all {
        lines.extend(places.iter().filter_map(|&at| shown_line(pattern, at)));
    }
    let curves = pattern.curves.iter().filter(|_| view.places.is_none());
    lines.extend(curves.map(|curve| {
        let mut scale = Scale::new(song, voice, curve.target);
        let value = |share: f32| scale.as_mut().map_or(share.to_string(), |scale| scale.exact_share(share));
        let line = format!("curve {}  {}", target_name(song, curve.target), points::show(&curve.points, |at| curve_row(pattern, at), value));
        line.trim_end().to_owned()
    }));
    lines.join("\n")
}

/// A place between rows is written with the part behind the row: `1C+0.5`.
fn curve_row(pattern: &Pattern, at: f64) -> String {
    let row = at.max(0.0).floor().min(f64::from(u16::MAX));
    let name = row_name(pattern, row as u32);
    let rest = shortest(at - row, |rest| row + rest == at);
    if rest == 0.0 { name } else { format!("{name}+{rest}") }
}

fn track_line(pattern: &Pattern, index: usize) -> String {
    let track = &pattern.tracks[index];
    let muted = if track.muted { " muted" } else { "" };
    let collapsed = if track.collapsed { " collapsed" } else { "" };
    format!("track {} ({:02X}){muted}{collapsed}", quote(&track.name), track.instrument)
}

/// The parts that a column shows when nobody said otherwise: the usual ones and those that are in use.
pub fn shown_by_itself(column: &Column) -> Shown {
    let Column::Notes(notes) = column else { return Shown::default() };
    let usual = Shown::default();
    let used = |is_used: &dyn Fn(&NoteCell) -> bool| notes.cells.iter().any(is_used);
    Shown {
        pan: used(&|cell| cell.pan.is_some()),
        delay: used(&|cell| cell.delay != 0),
        effects: if used(&|cell| cell.fx[1].command != 0) { 2 } else { usual.effects },
        ..usual
    }
}

fn shown_line(pattern: &Pattern, (t, c): At) -> Option<String> {
    let track = &pattern.tracks[t];
    let Column::Notes(notes) = &track.columns[c] else { return None };
    if notes.shown == shown_by_itself(&track.columns[c]) {
        return None;
    }
    let voice = voices(track).iter().position(|&column| column == c)? + 1;
    Some(format!("show {}:{voice} {}", track_name(pattern, t), shown_words(notes.shown)))
}

pub fn shown_words(shown: Shown) -> String {
    let effects = format!("fx{}", shown.effects.min(2));
    let parts = [(shown.instrument, "ins"), (shown.volume, "vol"), (shown.pan, "pan"), (shown.delay, "delay"), (true, &*effects)];
    parts.into_iter().filter(|part| part.0).map(|part| part.1).collect::<Vec<_>>().join(" ")
}

/// Hex digits alone would be read as hex, and a sign at the end as one of ours.
fn words_in_cell(words: String) -> String {
    let is_clear = words.contains(|c: char| !c.is_ascii_hexdigit()) && !words.starts_with(['.', '-', '=']);
    if is_clear { words } else { format!("={words}") }
}

fn value_texts(song: &Song, voice: &mut dyn Voice, param: &hum_song::ParamColumn, rows: Range<u32>) -> (Vec<CellText>, Option<String>) {
    let mut scale = Scale::new(song, voice, param.target).ok();
    let mut known: HashMap<u16, Option<String>> = HashMap::new();
    let mut has_hex = false;
    let column = Column::Param(param.clone());
    let cells = rows.map(|row| {
        let cell = value_cell(&column, row);
        if cell == ParamCell::default() {
            return None;
        }
        let words = cell.value.and_then(|value| {
            known.entry(value).or_insert_with(|| scale.as_mut()?.cell_words(value).map(words_in_cell)).clone()
        });
        has_hex |= words.is_none() && cell.value.is_some();
        let glide = if cell.glide { "~" } else { "" };
        Some(words.map_or_else(|| cell.text(param.digits), |words| words + glide))
    });
    let cells = cells.collect();
    let legend = scale.filter(|_| has_hex).map(|mut scale| {
        let marks = [0x00u16, 0x40, 0x80, 0xC0, 0xFF].map(|mark| {
            let share = f64::from(mark) / 255.0;
            let plain = song.target(param.target).map_or(0.0, |param| param.min + share * (param.max - param.min));
            format!("{mark:02X} = {}", scale.show(plain))
        });
        format!("; {}: {}", target_name(song, param.target), marks.join(", "))
    });
    (cells, legend)
}

fn grid_lines(song: &Song, pattern: &Pattern, places: &[At], full: bool, rows: Range<u32>, columns: &[Vec<CellText>], known: bool) -> Vec<String> {
    let head = heads(song, pattern, places, known);
    let empty = |&(t, c): &At| if matches!(pattern.tracks[t].columns[c], Column::Notes(_)) { "..." } else { ".." };
    let empty: Vec<&str> = places.iter().map(empty).collect();
    let widest = |index: usize| columns[index].iter().flatten().map(|text| text.chars().count()).max().unwrap_or(0);
    let widths: Vec<usize> = (0..head.len()).map(|index| widest(index).max(head[index].chars().count()).max(3)).collect();
    let label_width = row_name(pattern, 0).len().max(3) + 1;
    let line = |label: &str, cells: Vec<&str>| {
        let cells: Vec<_> = cells.iter().zip(&widths).map(|(cell, width)| format!("{cell:<width$}")).collect();
        format!("{:<label_width$} {}", format!("{label}:"), cells.join(" | ")).trim_end().to_owned()
    };
    let mut lines = vec![line("row", head.iter().map(String::as_str).collect())];
    let bar = u32::from(song.lpb_of(pattern)) * u32::from(song.beats_per_bar.max(1));
    let repeats = if full { Vec::new() } else { repeats(columns, rows.clone(), bar) };
    let is_empty = |row: u32| columns.iter().all(|column| column[(row - rows.start) as usize].is_none());
    let mut row = rows.start;
    while row < rows.end {
        if let Some((to, from)) = repeats.iter().find(|(to, _)| to.start == row) {
            let name = |rows: &Range<u32>| format!("{}-{}", row_name(pattern, rows.start), row_name(pattern, rows.end - 1));
            lines.push(format!("{} = {}", name(to), name(from)));
            row = to.end;
            continue;
        }
        if full || !is_empty(row) {
            let cells = columns.iter().zip(&empty).map(|(column, empty)| column[(row - rows.start) as usize].as_deref().unwrap_or(empty));
            lines.push(line(&row_name(pattern, row), cells.collect()));
        }
        row += 1;
    }
    lines
}

/// Bars that are the same as bars before them, as (these rows, those rows).
fn repeats(columns: &[Vec<CellText>], rows: Range<u32>, bar: u32) -> Vec<(Range<u32>, Range<u32>)> {
    let count = (rows.end - rows.start) / bar.max(1);
    let cells = |index: u32| columns.iter().map(move |column| &column[(index * bar) as usize..((index + 1) * bar) as usize]);
    let same = |a: u32, b: u32| cells(a).eq(cells(b));
    let filled = |index: u32| (0..bar as usize).filter(|&row| cells(index).any(|column| column[row].is_some())).count();
    let mut found = Vec::new();
    let mut index = 1;
    while index < count {
        let run = |back: u32| (index..count).take_while(|&here| same(here, here - back)).count() as u32;
        // The longest way on, and of equal ones the nearest pattern.
        let best = (1..=index).map(|back| (run(back), back)).max_by_key(|&(length, back)| (length, std::cmp::Reverse(back)));
        let Some((length, back)) = best.filter(|&(length, _)| length > 0) else {
            index += 1;
            continue;
        };
        // One line is worth it only where it stands for several.
        if (index..index + length).map(filled).sum::<usize>() < 2 {
            index += length;
            continue;
        }
        let at = |index: u32| rows.start + index * bar;
        found.push((at(index)..at(index + length), at(index - back)..at(index - back + back.min(length))));
        index += length;
    }
    found
}
