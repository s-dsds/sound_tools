//! A pattern and a lane, made ready for playing. Both know nothing of the rest of the song, so that a plan can take
//! them over from the plan before it for as long as the song has the same pattern or lane.

use crate::effects;
use hum_song::{Column, EnvTarget, EnvelopeId, Lane, NoteCell, ParamColumn, ParamTarget, Pattern, Point, Shape};
use std::sync::Arc;

/// A point of a line that moves a parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    /// Rows from the pattern's top, or beats from the song's start.
    pub at: f64,
    /// 0 to 1.
    pub value: f64,
    /// How it goes on to the next.
    pub shape: Shape,
}

/// Curves and parameter columns are played by the same code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Has a value everywhere: that of the first point before it, that of the last behind it.
    Curve,
    /// Has no value before its first cell, and says each cell's value even if it is the one before.
    Column,
}

#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub target: ParamTarget,
    pub kind: Kind,
    /// Which one in its pattern: the track and column, or for a curve its number twice.
    pub place: (u32, u32),
    /// Sorted, and at least one.
    pub spots: Vec<Spot>,
}

/// Which note column a user means by it, in any pattern: tracks stand in another order in each, but the second column
/// of the first track that plays instrument 3 is the same place in all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    instrument: u8,
    /// Which of the tracks with this instrument, and which of its note columns.
    nth: u32,
    column: u32,
}

/// A note column that is not muted.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Heard {
    pub track: u32,
    pub column: u32,
    pub place: Place,
    /// Nothing is written in it.
    pub blank: bool,
}

#[derive(Debug)]
pub(crate) struct Score {
    pub source: Arc<Pattern>,
    pub notes: Vec<Heard>,
    /// Curves first, then parameter columns: at one frame the later wins.
    pub lines: Vec<Line>,
    /// Some cell holds a command that changes the tempo.
    pub changes_tempo: bool,
}

#[derive(Debug)]
pub(crate) struct Drawn {
    pub id: EnvelopeId,
    pub target: EnvTarget,
    pub spots: Vec<Spot>,
}

#[derive(Debug)]
pub(crate) struct LaneScore {
    pub source: Arc<Lane>,
    pub envelopes: Vec<Drawn>,
}

impl Score {
    pub fn new(source: &Arc<Pattern>) -> Self {
        let mut score = Self { source: source.clone(), notes: Vec::new(), lines: Vec::new(), changes_tempo: false };
        for (n, curve) in (0..).zip(&source.curves) {
            score.lines.push(Line { target: curve.target, kind: Kind::Curve, place: (n, n), spots: spots(&curve.points) });
        }
        for (t, track) in (0..).zip(&source.tracks).filter(|(_, track)| !track.muted) {
            let before = source.tracks.iter().take(t as usize).filter(|other| other.instrument == track.instrument).count();
            let mut place = Place { instrument: track.instrument, nth: before as u32, column: 0 };
            for (c, column) in (0..).zip(&track.columns) {
                match column {
                    Column::Notes(notes) => {
                        let blank = notes.cells.iter().all(|cell| *cell == NoteCell::default());
                        score.notes.push(Heard { track: t, column: c, place, blank });
                        place.column += 1;
                        score.changes_tempo |= notes.cells.iter().any(effects::changes_tempo);
                    }
                    Column::Param(column) => {
                        let spots = cells(column, source.rows);
                        score.lines.push(Line { target: column.target, kind: Kind::Column, place: (t, c), spots });
                    }
                }
            }
        }
        score.lines.retain(|line| !line.spots.is_empty());
        score
    }

    /// Empty where the pattern has none.
    pub fn cell(&self, track: u32, column: u32, row: u32) -> NoteCell {
        match self.source.tracks.get(track as usize).and_then(|t| t.columns.get(column as usize)) {
            Some(Column::Notes(notes)) => notes.cells.get(row as usize).copied().unwrap_or_default(),
            _ => NoteCell::default(),
        }
    }

    pub fn instrument(&self, track: u32) -> u8 {
        self.source.tracks.get(track as usize).map_or(0, |track| track.instrument)
    }

    pub fn is_muted(&self, track: u32) -> bool {
        self.source.tracks.get(track as usize).map_or(true, |track| track.muted)
    }
}

impl LaneScore {
    pub fn new(source: &Arc<Lane>) -> Self {
        let drawn = |e: &hum_song::Envelope| Drawn { id: e.id, target: e.target, spots: spots(&e.points) };
        let envelopes = source.envelopes.iter().map(drawn).filter(|e| !e.spots.is_empty()).collect();
        Self { source: source.clone(), envelopes }
    }
}

/// The player relies on the order, and a file can hold anything.
fn spots(points: &[Point]) -> Vec<Spot> {
    let spot = |p: &Point| Spot { at: p.at, value: f64::from(p.value).clamp(0.0, 1.0), shape: p.shape };
    let mut spots: Vec<Spot> = points.iter().filter(|p| p.at.is_finite() && p.value.is_finite()).map(spot).collect();
    spots.sort_by(|a, b| a.at.total_cmp(&b.at));
    spots
}

fn cells(column: &ParamColumn, rows: u32) -> Vec<Spot> {
    let cells = (0u32..rows).zip(&column.cells);
    let mut spots: Vec<Spot> = cells
        .filter_map(|(row, cell)| {
            let shape = if cell.glide { Shape::Line } else { Shape::Hold };
            cell.value.map(|value| Spot { at: f64::from(row), value: f64::from(value) / f64::from(u16::MAX), shape })
        })
        .collect();
    // Below the last value there is none to glide to.
    if let Some(last) = spots.last_mut() {
        last.shape = Shape::Hold;
    }
    spots
}
