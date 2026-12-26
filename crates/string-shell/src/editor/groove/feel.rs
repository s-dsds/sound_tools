//! What sort of pattern one is, by what is in it: to find a skank among a hundred others.

use super::{edit, rows};
use string_engine::params::{groove, GROOVE};
use string_engine::patch::{Degree, Grid, Groove};
use string_engine::{Kind, Patch};

/// Most sorts an instrument has.
#[cfg(test)]
const MOST: usize = 8;

/// What counts about a pattern.
struct Traits {
    /// Notes in a bar, dead ones and all.
    dense: f32,
    /// Of all notes the dead ones, 0..=1; the rest is of those that ring.
    dead: f32,
    /// How many of them are between two beats, on the second and fourth, and single ones on a guitar.
    off: f32,
    back: f32,
    single: f32,
    /// How many different notes of the chord.
    notes: usize,
    walks: bool,
    /// Every beat is struck; the first one is; the third; and the second half of the third, as breaks do.
    steps: bool,
    one: bool,
    three: bool,
    late: bool,
    /// In threes, by the grid or by the swing it comes with.
    threes: bool,
}

fn traits(kind: Kind, g: &Groove, swing: f32) -> Traits {
    let beat = edit::beat(g.grid);
    let steps = g.active();
    let is_live = |i: usize| steps.get(i).is_some_and(|s| s.on && !rows::is_dead(kind, s.style));
    let live: Vec<usize> = (0..steps.len()).filter(|i| is_live(*i)).collect();
    let all = steps.iter().filter(|s| s.on).count() as f32;
    let share = |is: &dyn Fn(usize) -> bool| live.iter().filter(|i| is(**i)).count() as f32 / live.len().max(1) as f32;
    let mut notes: Vec<u8> = live.iter().map(|i| steps[*i].degree as u8).collect();
    notes.sort_unstable();
    notes.dedup();
    Traits {
        dense: all * (4 * beat) as f32 / steps.len() as f32,
        dead: (all - live.len() as f32) / all.max(1.0),
        off: share(&|i| i % beat != 0 && (beat % 2 != 0 || i % beat == beat / 2)),
        back: share(&|i| i % beat == 0 && i / beat % 2 == 1),
        single: share(&|i| rows::rows(kind)[rows::place_of(kind, &steps[i]).row] == rows::Row::One),
        notes: notes.len(),
        walks: live.iter().any(|i| steps[*i].degree == Degree::Walk),
        steps: (0..steps.len()).step_by(beat).all(is_live),
        one: is_live(0),
        three: is_live(2 * beat),
        late: beat == 4 && is_live(10) && !is_live(8),
        threes: matches!(g.grid, Grid::EighthTriplet | Grid::SixteenthTriplet) || swing > 0.44,
    }
}

type Sort = (&'static str, fn(&Traits) -> bool);

const OFFBEAT: [Sort; 7] = [
    ("Skank", |t| t.off >= 0.6 && t.single < 0.5),
    ("Two & four", |t| t.back >= 0.5 && t.single < 0.5),
    ("Scratchy", |t| t.dead >= 0.4),
    ("Lines", |t| t.single >= 0.6),
    ("Shuffle", |t| t.threes),
    ("Sparse", |t| t.dense <= 3.0),
    ("Busy", |t| t.dense >= 9.0),
];

const WACKA: [Sort; 7] = [
    ("Scratchy", |t| t.dead >= 0.4),
    ("On the one", |t| t.one && t.single < 0.5 && t.dead < 0.4),
    ("Off-beats", |t| t.off >= 0.5 && t.single < 0.5),
    ("Two & four", |t| t.back >= 0.5 && t.single < 0.5),
    ("Lines", |t| t.single >= 0.6),
    ("Sparse", |t| t.dense <= 3.0),
    ("Busy", |t| t.dense >= 12.0),
];

const UPRIGHT: [Sort; 8] = [
    ("Walking", |t| t.walks || (t.steps && t.notes >= 4)),
    ("Steppers", |t| t.steps && t.notes < 4 && !t.walks),
    ("One drop", |t| !t.one && t.three),
    ("Two-step", |t| t.one && t.late),
    ("Ghosts", |t| t.dead >= 0.25),
    ("Shuffle", |t| t.threes),
    ("Sparse", |t| t.dense <= 2.5),
    ("Busy", |t| t.dense >= 8.0),
];

const ROOTS: [Sort; 8] = [
    ("One drop", |t| !t.one && t.three),
    ("Steppers", |t| t.steps && t.notes < 4 && !t.walks),
    ("Walking", |t| t.walks || (t.steps && t.notes >= 4)),
    ("Two-step", |t| t.one && t.late),
    ("Off-beats", |t| t.off >= 0.5),
    ("Tuneful", |t| t.notes >= 6),
    ("Sparse", |t| t.dense <= 2.5),
    ("Busy", |t| t.dense >= 8.0),
];

fn sorts(kind: Kind) -> &'static [Sort] {
    match kind {
        Kind::Offbeat => &OFFBEAT,
        Kind::Wacka => &WACKA,
        Kind::Upright => &UPRIGHT,
        Kind::Roots => &ROOTS,
        Kind::Dubwise => &[],
    }
}

/// The sorts there are, by name.
pub fn names(kind: Kind) -> impl Iterator<Item = &'static str> {
    sorts(kind).iter().map(|(name, _)| *name)
}

/// Which of them a pattern of `patch` is, a bit for each.
pub fn of(patch: &Patch, g: &Groove) -> u16 {
    let traits = traits(patch.kind, g, patch.values[GROOVE.at(groove::SWING)]);
    sorts(patch.kind).iter().enumerate().fold(0, |bits, (i, (_, is))| bits | u16::from(is(&traits)) << i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::factory_patches;
    use string_engine::patch::Step;

    fn pattern(on: &[usize]) -> Groove {
        let mut g = Groove::empty();
        on.iter().for_each(|i| g.steps[*i] = Step { on: true, ..Step::OFF });
        g
    }

    fn said(kind: Kind, g: &Groove) -> Vec<&'static str> {
        let bits = of(&Patch::init(kind), g);
        names(kind).enumerate().filter(|(i, _)| bits & 1 << i != 0).map(|(_, name)| name).collect()
    }

    #[test]
    fn patterns_are_called_what_musicians_call_them() {
        assert_eq!(said(Kind::Offbeat, &pattern(&[2, 6, 10, 14])), ["Skank"]);
        assert_eq!(said(Kind::Offbeat, &pattern(&[4, 12])), ["Two & four", "Sparse"]);
        assert_eq!(said(Kind::Roots, &pattern(&[0, 4, 8, 12])), ["Steppers"]);
        assert_eq!(said(Kind::Roots, &pattern(&[4, 8, 10])), ["One drop"]);
        assert_eq!(said(Kind::Upright, &pattern(&[0, 10])), ["Two-step", "Sparse"]);
        assert!(said(Kind::Roots, &Groove::empty()).iter().all(|s| *s == "Sparse"));
    }

    #[test]
    fn each_sort_finds_some_factory_patterns_but_never_most_of_them() {
        for kind in Kind::INSTRUMENTS {
            assert!(names(kind).count() <= MOST);
            let all: Vec<u16> =
                factory_patches(kind).iter().flat_map(|p| p.grooves.iter().filter(|g| !g.is_empty()).map(|g| of(p, g))).collect();
            for (i, name) in names(kind).enumerate() {
                let n = all.iter().filter(|bits| **bits & 1 << i != 0).count();
                println!("{kind:?} {name}: {n} of {}", all.len());
                assert!(n >= 3 && 3 * n < 2 * all.len(), "{kind:?} {name}: {n} of {}", all.len());
            }
            let lost = all.iter().filter(|bits| **bits == 0).count();
            println!("{kind:?}: {lost} without a name");
        }
    }
}
