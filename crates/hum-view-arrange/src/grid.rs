//! The length of a row, which is also the grid that the cursor and the mouse keep to.

use crate::edit;
use hum_song::Song;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A row of the finest pattern.
    Row,
    /// A part of a beat: 2 is a half.
    Part(u8),
    Beat,
    Bars(u8),
}

impl Step {
    /// All that make sense in this song, from the shortest to the longest.
    pub fn all(song: &Song) -> impl DoubleEndedIterator<Item = Step> + Clone {
        let finest = Self::finest(song);
        let parts = [4, 2].into_iter().filter(move |n| *n < finest && finest % n == 0).map(Step::Part);
        let row = (finest > 1).then_some(Step::Row);
        row.into_iter().chain(parts).chain([Step::Beat]).chain([1, 2, 4, 8, 16].map(Step::Bars))
    }

    fn finest(song: &Song) -> u8 {
        song.patterns.iter().map(|pattern| song.lpb_of(pattern)).fold(song.lpb.max(1), u8::max)
    }

    pub fn beats(self, song: &Song) -> f64 {
        match self {
            Step::Row => 1.0 / f64::from(Self::finest(song)),
            Step::Part(n) => 1.0 / f64::from(n),
            Step::Beat => 1.0,
            Step::Bars(n) => f64::from(n) * edit::bar(song),
        }
    }

    pub fn finer(self, song: &Song) -> Step {
        let now = self.beats(song);
        Self::all(song).rev().find(|step| step.beats(song) < now - edit::SAME).unwrap_or(self)
    }

    pub fn coarser(self, song: &Song) -> Step {
        let now = self.beats(song);
        Self::all(song).find(|step| step.beats(song) > now + edit::SAME).unwrap_or(self)
    }

    pub fn name(self) -> String {
        match self {
            Step::Row => "pattern row".into(),
            Step::Part(n) => format!("1/{n} beat"),
            Step::Beat => "beat".into(),
            Step::Bars(1) => "bar".into(),
            Step::Bars(n) => format!("{n} bars"),
        }
    }
}

/// The start of the cell that a beat lies in. Beats a hair before a line belong to the line.
pub fn down(beat: f64, step: f64) -> f64 {
    ((beat + edit::SAME) / step).floor() * step
}

/// The closest line of the grid.
pub fn near(beat: f64, step: f64) -> f64 {
    (beat / step).round() * step
}
