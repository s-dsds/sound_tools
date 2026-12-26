//! The rows a pattern is drawn in: which of them a note is in, what moving it to another one means, and
//! how much of the height each gets.
//!
//! On the basses a row is a note of the held chord, so that a line reads like a melody. On the guitars it
//! is the part of the chord that is struck; single notes have one high row, in which they go up and down.
//! At the bottom of both is what is dead: thumps, scratches, a knock on the wood.

use string_engine::patch::{Degree, Groove, Part, Step};
use string_engine::player::chords::{self, Chord};
use string_engine::player::styles::{self, Grip, Into, Means};
use string_engine::Kind;

/// Most rows an instrument has.
pub const MOST: usize = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    High,
    All,
    Low,
    /// Single notes on a guitar.
    One,
    /// One note of the chord.
    Of(Degree),
    Dead,
}

const GUITAR: [Row; 5] = [Row::High, Row::All, Row::Low, Row::One, Row::Dead];
const BASS: [Row; MOST] = {
    use Degree::*;
    use Row::Of;
    [
        Of(Tenth), Of(Octave), Of(Seventh), Of(Sixth), Of(Fifth), Of(Fourth), Of(Third), Of(Second), Of(Above), Of(Root), Of(Below),
        Of(LowSeventh), Of(LowFifth), Of(Walk), Row::Dead,
    ]
};

/// The notes in the row of single notes, from the bottom up.
pub const LADDER: [Degree; 13] = {
    use Degree::*;
    [LowFifth, LowSeventh, Below, Root, Above, Second, Third, Fourth, Fifth, Sixth, Seventh, Octave, Tenth]
};

/// The rows of an instrument, from the top down.
pub fn rows(kind: Kind) -> &'static [Row] {
    if kind.is_guitar() { &GUITAR } else { &BASS }
}

/// How high a note is on the [`LADDER`].
pub fn rung(degree: Degree) -> usize {
    LADDER.iter().position(|d| *d == degree).unwrap_or(3)
}

impl Row {
    pub fn name(self) -> &'static str {
        match self {
            Row::High => "high",
            Row::All => "all",
            Row::Low => "low",
            Row::One => "one note",
            Row::Dead => "dead",
            Row::Of(degree) => degree_name(degree),
        }
    }

    /// The same in a sentence: "all strings".
    pub fn words(self) -> &'static str {
        match self {
            Row::High => "the high strings",
            Row::All => "all strings",
            Row::Low => "the low strings",
            Row::One => "one note",
            Row::Dead => "dead strings",
            Row::Of(degree) => degree_words(degree),
        }
    }
}

pub fn degree_name(degree: Degree) -> &'static str {
    [
        "root", "2nd", "3rd", "4th", "5th", "6th", "7th", "octave", "10th", "low 5th", "low 7th", "below", "above", "walk",
    ][degree as usize]
}

pub fn degree_words(degree: Degree) -> &'static str {
    [
        "the root", "the second", "the third", "the fourth", "the fifth", "the sixth", "the seventh", "the octave",
        "the third over the octave", "the fifth below", "the seventh below", "half a step under the root", "half a step over the root",
        "walks by itself",
    ][degree as usize]
}

/// The chord that the engine calls `name`, to spell its notes: "Am7", "E9/B".
pub fn chord(name: &str) -> Option<Chord> {
    let name = name.split('/').next()?;
    let root = (0..12).filter(|n| name.starts_with(chords::note_name(*n))).max_by_key(|n| chords::note_name(*n).len())?;
    let suffix = &name[chords::note_name(root).len()..];
    let quality = chords::ALL.iter().position(|q| q.suffix == suffix)?;
    Some(Chord::new(root, quality as u8))
}

/// Where a note is: its row, and in the row of single notes which one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub row: usize,
    pub degree: Degree,
}

/// Whether a style has no note in it.
pub fn is_dead(kind: Kind, style: u8) -> bool {
    let manner = styles::manner(kind, style);
    matches!(manner.grip, Grip::Dead(_)) || manner.means == Means::Knock
}

/// Whether a style plays one note whatever the chord.
pub fn is_line(kind: Kind, style: u8) -> bool {
    let manner = styles::manner(kind, style);
    manner.line && manner.into == Into::Straight
}

fn index(kind: Kind, row: Row) -> usize {
    rows(kind).iter().position(|r| *r == row).unwrap_or(0)
}

/// Where a note is drawn.
pub fn place_of(kind: Kind, step: &Step) -> Place {
    let row = if is_dead(kind, step.style) {
        Row::Dead
    } else if !kind.is_guitar() {
        Row::Of(step.degree)
    } else if is_line(kind, step.style) {
        Row::One
    } else {
        match step.part {
            Part::All => Row::All,
            Part::High => Row::High,
            Part::Low => Row::Low,
            Part::Note => Row::One,
        }
    };
    Place { row: index(kind, row), degree: step.degree }
}

/// Where a note of `style` goes if it is put at `place`: nothing that rings is in the dead row, and
/// what is dead is nowhere else.
pub fn fitting(kind: Kind, style: u8, place: Place, last: Place) -> Place {
    let dead = index(kind, Row::Dead);
    if is_dead(kind, style) {
        return Place { row: dead, ..place };
    }
    let place = if place.row != dead {
        place
    } else if last.row < dead {
        last
    } else {
        Place { row: index(kind, if kind.is_guitar() { Row::All } else { Row::Of(Degree::Root) }), degree: Degree::Root }
    };
    if kind.is_guitar() && is_line(kind, style) { Place { row: index(kind, Row::One), ..place } } else { place }
}

/// Puts a note at a place. `live` is the style it takes when it leaves the dead row.
pub fn put(kind: Kind, step: &mut Step, place: Place, live: u8) {
    let Some(row) = rows(kind).get(place.row) else { return };
    if *row == Row::Dead {
        if !is_dead(kind, step.style) {
            step.style = styles::ghost(kind);
        }
        return;
    }
    let live = if is_dead(kind, live) { 0 } else { live };
    if is_dead(kind, step.style) {
        step.style = live;
    }
    let part = match row {
        Row::High => Part::High,
        Row::All => Part::All,
        Row::Low => Part::Low,
        Row::One => {
            (step.part, step.degree) = (Part::Note, place.degree);
            return;
        }
        Row::Of(degree) => {
            step.degree = *degree;
            return;
        }
        Row::Dead => return,
    };
    step.part = part;
    if is_line(kind, step.style) {
        // It would go on playing a single note.
        step.style = if is_line(kind, live) { 0 } else { live };
    }
}

/// The least share of the height a row has.
const IDLE: f32 = 0.043;

/// The share of the height each row has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shares([f32; MOST]);

impl Shares {
    /// Rows with notes get more, the others stay wide enough to be read and drawn in. A style that is about
    /// to be drawn with has room too, if it goes into one row only.
    pub fn of(kind: Kind, groove: &Groove, brush: Option<u8>) -> Self {
        let mut used = [false; MOST];
        if let Some(style) = brush.filter(|style| is_dead(kind, *style) || (kind.is_guitar() && is_line(kind, *style))) {
            used[place_of(kind, &Step { style, ..Step::OFF }).row.min(MOST - 1)] = true;
        }
        for step in groove.active().iter().filter(|s| s.on) {
            used[place_of(kind, step).row.min(MOST - 1)] = true;
        }
        let mut shares = [0.0; MOST];
        let n = rows(kind).len();
        let busy = used.iter().filter(|u| **u).count();
        // What a row without notes has on a bass: enough for its name. The others have the rest.
        let rest = ((1.0 - IDLE * (n - busy) as f32) / busy.max(1) as f32).min(0.15);
        for ((share, row), used) in shares.iter_mut().zip(rows(kind)).zip(used) {
            *share = match (row, used) {
                _ if !kind.is_guitar() => if used { rest } else { IDLE },
                (Row::One, true) => 2.4,
                (Row::All, true) => 1.2,
                (_, true) => 1.0,
                (Row::One, false) => 0.9,
                (_, false) => 0.6,
            };
        }
        let sum: f32 = shares.iter().sum();
        Self(shares.map(|s| s / sum))
    }

    /// Goes some of the way to `goal`. True as long as it is not there.
    pub fn glide(&mut self, goal: &Self, by: f32) -> bool {
        let far = self.0.iter().zip(&goal.0).any(|(a, b)| (a - b).abs() > 1e-3);
        if far {
            self.0.iter_mut().zip(&goal.0).for_each(|(a, b)| *a += (b - *a) * by.clamp(0.0, 1.0));
        } else {
            *self = *goal;
        }
        far
    }

    /// Top and height of a row, for a height of 1 in all.
    pub fn row(&self, i: usize) -> (f32, f32) {
        let i = i.min(MOST - 1);
        (self.0[..i].iter().sum(), self.0[i])
    }

    /// The row at a height.
    pub fn at(&self, y: f32, rows: usize) -> usize {
        let mut under = 0.0;
        for (i, share) in self.0.iter().enumerate().take(rows) {
            under += share;
            if y < under {
                return i;
            }
        }
        rows.saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::factory_patches;

    #[test]
    fn every_factory_note_has_a_row_and_stays_the_same_there() {
        for kind in Kind::INSTRUMENTS {
            for step in factory_patches(kind).iter().flat_map(|p| p.grooves).flat_map(|g| g.steps).filter(|s| s.on) {
                let place = place_of(kind, &step);
                let mut again = step;
                put(kind, &mut again, place, 0);
                assert_eq!((again.style, again.degree), (step.style, step.degree), "{kind:?}");
                assert_eq!(place_of(kind, &again), place);
            }
        }
    }

    #[test]
    fn a_note_is_what_the_row_says_wherever_it_is_put() {
        for kind in Kind::INSTRUMENTS {
            for style in 0..12 {
                for row in 0..rows(kind).len() {
                    let place = Place { row, degree: Degree::Fifth };
                    let mut step = Step { on: true, style, ..Step::OFF };
                    put(kind, &mut step, place, 0);
                    assert_eq!(place_of(kind, &step).row, row, "{kind:?}, style {style}");
                    let there = fitting(kind, style, place, place);
                    let mut step = Step { on: true, style, ..Step::OFF };
                    put(kind, &mut step, there, 0);
                    assert_eq!(step.style, style, "{kind:?}: a brush keeps its style, {style} in row {row}");
                }
            }
        }
    }

    #[test]
    fn the_name_of_a_chord_spells_its_notes() {
        let spelled = |name: &str, degree| chord(name).map(|c| chords::note_name(c.root + c.degree(degree).rem_euclid(12) as u8));
        assert_eq!(spelled("Am7", Degree::Third), Some("C"));
        assert_eq!(spelled("E9/B", Degree::LowFifth), Some("B"));
        assert_eq!(["", "A D G", "?"].map(|name| spelled(name, Degree::Root)), [None; 3]);
    }

    #[test]
    fn rows_fill_the_height_and_those_in_use_are_the_largest() {
        for kind in Kind::INSTRUMENTS {
            let n = rows(kind).len();
            for groove in factory_patches(kind).iter().flat_map(|p| p.grooves) {
                let shares = Shares::of(kind, &groove, None);
                let (top, h) = shares.row(n - 1);
                assert!((top + h - 1.0).abs() < 1e-4);
                for i in 0..n {
                    let (top, h) = shares.row(i);
                    assert!(h * 288.0 >= 11.0, "{kind:?}: row {i} is {:.1} high", h * 288.0);
                    assert_eq!(shares.at(top + 0.5 * h, n), i);
                }
                assert_eq!((shares.at(-1.0, n), shares.at(9.0, n)), (0, n - 1));
            }
        }
    }

    #[test]
    fn rows_glide_to_their_new_height_and_stop_there() {
        let mut now = Shares::of(Kind::Roots, &Groove::empty(), None);
        let mut line = Groove::empty();
        line.steps[0] = Step { on: true, degree: Degree::Fifth, ..Step::OFF };
        let goal = Shares::of(Kind::Roots, &line, None);
        let frames = (0..200).take_while(|_| now.glide(&goal, 0.3)).count();
        assert!((3..40).contains(&frames) && now == goal, "{frames}");
    }
}
