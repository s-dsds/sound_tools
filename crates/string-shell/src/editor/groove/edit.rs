//! What can be done to a pattern, apart from drawing it.

use string_engine::patch::{Grid, Groove, Step, Stroke, STEPS};

/// The least force a drawn note may have: less could not be seen or taken hold of again.
pub const SOFTEST: f32 = 0.05;

/// Some of the steps of a pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chosen(u64);

impl Chosen {
    pub fn one(i: usize) -> Self {
        Self::of([i])
    }
    pub fn of(all: impl IntoIterator<Item = usize>) -> Self {
        Self(all.into_iter().filter(|i| *i < STEPS).fold(0, |bits, i| bits | 1 << i))
    }
    pub fn has(self, i: usize) -> bool {
        i < STEPS && self.0 & 1 << i != 0
    }
    pub fn turn(&mut self, i: usize) {
        self.0 ^= Self::one(i).0;
    }
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    /// Those with a note on them.
    pub fn there(self, groove: &Groove) -> Self {
        Self::of(self.each().filter(|i| groove.active().get(*i).is_some_and(|s| s.on)))
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn len(self) -> usize {
        self.0.count_ones() as usize
    }
    pub fn each(self) -> impl DoubleEndedIterator<Item = usize> {
        (0..STEPS).filter(move |i| self.has(*i))
    }
}

/// Steps in a beat, for lines and numbers.
pub fn beat(grid: Grid) -> usize {
    match grid {
        Grid::Eighth => 2,
        Grid::EighthTriplet => 3,
        Grid::Sixteenth => 4,
        Grid::SixteenthTriplet => 6,
    }
}

/// Steps from note `i` to the next one, going round the end.
pub fn until_next(groove: &Groove, i: usize) -> usize {
    let steps = groove.active();
    let n = steps.len();
    (1..=n).find(|k| steps[(i + k) % n].on).unwrap_or(n)
}

/// How many steps later the note of step `i` ends: at the next note, by its own length, or where the
/// pattern ends.
pub fn sounds_for(groove: &Groove, i: usize) -> f32 {
    let steps = groove.active();
    let Some(step) = steps.get(i) else { return 0.0 };
    let next = steps[i + 1..].iter().position(|s| s.on).map_or(steps.len() - i, |n| n + 1);
    step.length.min(next as f32)
}

/// How long the last note goes on ringing over the start of the pattern, in steps.
pub fn rings_over(groove: &Groove) -> Option<(usize, f32)> {
    let steps = groove.active();
    let last = steps.iter().rposition(|s| s.on)?;
    let over = steps[last].length.min(until_next(groove, last) as f32) - (steps.len() - last) as f32;
    (over > 0.02).then_some((last, over))
}

/// Puts `note` on step `i`. The foot's line is drawn apart from the notes, and stays.
pub fn put(groove: &mut Groove, i: usize, note: Step) {
    if let Some(step) = groove.steps.get_mut(i) {
        *step = Step { on: true, wah: step.wah, ..note };
    }
}

pub fn remove(groove: &mut Groove, which: Chosen) {
    which.each().for_each(|i| groove.steps[i].on = false);
}

/// Sets the force of the notes among the steps `from..=to`.
pub fn level(groove: &mut Groove, from: usize, to: usize, level: f32) {
    for step in groove.steps[from.min(to).min(STEPS - 1)..=from.max(to).min(STEPS - 1)].iter_mut().filter(|s| s.on) {
        step.velocity = level.clamp(SOFTEST, 1.0);
    }
}

/// Makes notes harder or softer.
pub fn force(groove: &mut Groove, which: Chosen, by: f32) {
    for i in which.each() {
        let step = &mut groove.steps[i];
        step.velocity = (step.velocity + by).clamp(SOFTEST, 1.0);
    }
}

/// Moves the pedal's line through the steps `from..=to`, from the height it has at `from`.
pub fn draw_wah(groove: &mut Groove, from: usize, to: usize, level: f32) {
    let start = if from == to { level } else { groove.steps[from.min(STEPS - 1)].wah };
    let n = from.abs_diff(to);
    for k in 0..=n {
        let i = if to >= from { from + k } else { from - k };
        if let Some(step) = groove.steps.get_mut(i) {
            step.wah = start + (level - start) * if n == 0 { 1.0 } else { k as f32 / n as f32 };
        }
    }
}

/// The notes `which` of `groove`, `by` steps later, each changed by `change`; `keep` leaves the old ones
/// where they are. All stay in the pattern. What lies where they come to is gone.
pub fn moved(groove: &Groove, which: Chosen, by: isize, keep: bool, mut change: impl FnMut(&mut Step)) -> (Groove, Chosen) {
    let which = which.there(groove);
    let (Some(first), Some(last)) = (which.each().next(), which.each().next_back()) else { return (*groove, which) };
    let by = by.clamp(-(first as isize), (groove.active().len() - 1 - last) as isize);
    let mut out = *groove;
    if !keep {
        remove(&mut out, which);
    }
    for i in which.each() {
        let mut note = groove.steps[i];
        change(&mut note);
        put(&mut out, i.wrapping_add_signed(by), note);
    }
    (out, Chosen::of(which.each().map(|i| i.wrapping_add_signed(by))))
}

/// Notes that were copied, by how many steps they are after the first.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    notes: Vec<(usize, Step)>,
    /// How many steps to go on by, to put it there again: whole beats, if it is longer than half of one.
    pub span: usize,
}

impl Clip {
    pub fn of(groove: &Groove, which: Chosen) -> Option<Self> {
        let which = which.there(groove);
        let first = which.each().next()?;
        let notes: Vec<(usize, Step)> = which.each().map(|i| (i - first, groove.steps[i])).collect();
        let long = notes.last()?.0 + 1;
        let beat = beat(groove.grid);
        let span = if 2 * long <= beat || long == 1 { long } else { long.next_multiple_of(beat) };
        Some(Self { notes, span })
    }

    pub fn len(&self) -> usize {
        self.notes.len()
    }

    /// Puts it down from step `at` on, as far as there is room. The steps it is on now.
    pub fn paste(&self, groove: &mut Groove, at: usize) -> Chosen {
        let len = groove.active().len();
        let there = || self.notes.iter().filter(|(i, _)| at + i < len);
        there().for_each(|(i, note)| put(groove, at + i, *note));
        Chosen::of(there().map(|(i, _)| at + i))
    }
}

/// Twice as long, the second half like the first; as far as there is room.
pub fn double(groove: &mut Groove) {
    let len = groove.active().len();
    if 2 * len <= STEPS {
        groove.steps.copy_within(..len, len);
        groove.len = 2 * len as u8;
    }
}

/// Only the first half.
pub fn halve(groove: &mut Groove) {
    groove.len = groove.active().len().div_ceil(2) as u8;
}

/// Everything twice as far apart: the same at half the speed.
pub fn stretch(groove: &mut Groove) {
    let old = *groove;
    let len = (2 * old.active().len()).min(STEPS);
    for i in 0..len {
        let step = old.steps[i / 2];
        groove.steps[i] = Step { on: step.on && i % 2 == 0, length: (2.0 * step.length).min(Step::LONGEST), ..step };
    }
    groove.len = len as u8;
}

/// Everything twice as near; notes between fall out.
pub fn squeeze(groove: &mut Groove) {
    let old = *groove;
    let len = old.active().len().div_ceil(2);
    for i in 0..len {
        let step = old.steps[2 * i];
        groove.steps[i] = Step { length: (0.5 * step.length).max(Step::SHORTEST), ..step };
    }
    groove.len = len as u8;
}

/// Moves every step `by` later, round the end.
pub fn rotate(groove: &mut Groove, by: isize) {
    let len = groove.active().len();
    groove.steps[..len].rotate_right(by.rem_euclid(len as isize) as usize);
}

/// Moves all notes by semitones.
pub fn transpose(groove: &mut Groove, by: i8) {
    groove.steps.iter_mut().filter(|s| s.on).for_each(|s| s.shift = (s.shift + by).clamp(-12, 12));
}

/// The hand goes as the direction of the player says, not as was drawn.
pub fn free_strokes(groove: &mut Groove) {
    groove.steps.iter_mut().for_each(|s| s.stroke = Stroke::Auto);
}

/// Takes all notes out. Grid, length and name stay.
pub fn clear(groove: &mut Groove) {
    groove.steps = [Step::OFF; STEPS];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(on: &[usize]) -> Groove {
        let mut g = Groove::empty();
        on.iter().for_each(|i| g.steps[*i].on = true);
        g
    }

    fn on(g: &Groove) -> Vec<usize> {
        (0..STEPS).filter(|i| g.steps[*i].on).collect()
    }

    #[test]
    fn a_note_lasts_until_the_next_at_most() {
        let mut g = some(&[0, 2, 15]);
        for i in [0, 2, 15] {
            g.steps[i].length = 5.0;
        }
        assert_eq!([0, 2, 15, 99].map(|i| sounds_for(&g, i)), [2.0, 5.0, 1.0, 0.0]);
        assert_eq!(rings_over(&g), None, "the first note ends it");
        g.steps[0].on = false;
        assert_eq!(rings_over(&g), Some((15, 2.0)), "it ends at the next one in the next round");
        assert_eq!((until_next(&g, 15), until_next(&some(&[3]), 3)), (3, 16));
        assert_eq!(rings_over(&Groove::empty()), None);
    }

    #[test]
    fn force_is_drawn_only_where_there_are_notes() {
        let mut g = some(&[1, 3]);
        level(&mut g, 0, 40, 0.0);
        assert_eq!(on(&g), [1, 3]);
        assert_eq!((g.steps[0].velocity, g.steps[3].velocity), (Step::OFF.velocity, SOFTEST));
        force(&mut g, Chosen::of([1, 3]), 9.0);
        assert_eq!(g.steps[1].velocity, 1.0);
    }

    #[test]
    fn the_pedal_is_drawn_without_gaps_however_fast_the_pointer_moves() {
        let mut g = Groove::empty();
        draw_wah(&mut g, 4, 4, 1.0);
        draw_wah(&mut g, 4, 0, 0.0);
        assert_eq!(g.steps[..5].iter().map(|s| s.wah).collect::<Vec<_>>(), [0.0, 0.25, 0.5, 0.75, 1.0]);
        draw_wah(&mut g, 30, 40, 0.0);
    }

    #[test]
    fn notes_move_together_and_none_falls_out() {
        let mut g = some(&[2, 4, 9]);
        g.steps[4].style = 7;
        g.steps[5].wah = 0.9;
        let (there, which) = moved(&g, Chosen::of([2, 4, 8]), 1, false, |s| s.velocity = 0.3);
        assert_eq!((on(&there), which), (vec![3, 5, 9], Chosen::of([3, 5])));
        assert_eq!((there.steps[5].style, there.steps[5].wah, there.steps[5].velocity), (7, 0.9, 0.3), "the foot's line stays");
        let (far, _) = moved(&g, Chosen::of([2, 4]), 99, false, |_| {});
        assert_eq!(on(&far), [9, 13, 15]);
        let (left, _) = moved(&g, Chosen::of([2, 4]), -9, false, |_| {});
        assert_eq!(on(&left), [0, 2, 9]);
        let (copies, _) = moved(&g, Chosen::of([2]), 5, true, |_| {});
        assert_eq!(on(&copies), [2, 4, 7, 9]);
        assert_eq!(moved(&g, Chosen::default(), 5, false, |_| {}).0, g);
    }

    #[test]
    fn what_is_copied_goes_on_in_whole_beats() {
        let mut g = some(&[0, 1, 2, 5]);
        let clip = |g: &Groove, all: &[usize]| Clip::of(g, Chosen::of(all.iter().copied()));
        assert_eq!([&[1][..], &[0, 1], &[0, 1, 2], &[0, 5]].map(|all| clip(&g, all).unwrap().span), [1, 2, 4, 8]);
        assert_eq!(clip(&g, &[7]), None);
        let there = clip(&g, &[0, 1, 2]).unwrap().paste(&mut g, 14);
        assert_eq!((there, on(&g)), (Chosen::of([14, 15]), vec![0, 1, 2, 5, 14, 15]));
    }

    #[test]
    fn patterns_double_turn_and_empty() {
        let mut g = some(&[0, 3]);
        g.len = 4;
        double(&mut g);
        assert_eq!((g.len, on(&g)), (8, vec![0, 3, 4, 7]));
        rotate(&mut g, 1);
        assert_eq!(on(&g), [0, 1, 4, 5]);
        rotate(&mut g, -1);
        assert_eq!(on(&g), [0, 3, 4, 7]);
        double(&mut g);
        double(&mut g);
        double(&mut g);
        assert_eq!(g.len, 32, "there is no more room");
        halve(&mut g);
        assert_eq!(g.len, 16);
        clear(&mut g);
        assert!(g.is_empty() && g.len == 16);
    }

    #[test]
    fn a_stretched_pattern_can_be_squeezed_again() {
        let mut g = some(&[0, 3, 6]);
        g.len = 8;
        g.steps[3].length = 1.5;
        let before = g;
        stretch(&mut g);
        assert_eq!((g.len, g.active().iter().filter(|s| s.on).count(), g.steps[6].length), (16, 3, 3.0));
        squeeze(&mut g);
        assert_eq!(g.active(), before.active());
        let mut full = some(&(0..32).collect::<Vec<_>>());
        full.len = 32;
        stretch(&mut full);
        assert_eq!((full.len, on(&full).len()), (32, 16));
        let mut one = some(&[0]);
        one.len = 1;
        squeeze(&mut one);
        halve(&mut one);
        assert_eq!(one.len, 1);
    }

    #[test]
    fn a_pattern_is_transposed_as_far_as_steps_go() {
        let mut g = some(&[0, 3]);
        g.steps[3].shift = 10;
        transpose(&mut g, 5);
        assert_eq!((g.steps[0].shift, g.steps[3].shift, g.steps[1].shift), (5, 12, 0));
    }
}
