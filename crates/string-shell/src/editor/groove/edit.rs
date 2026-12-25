//! What can be done to a pattern, apart from drawing it.

use string_engine::patch::{Grid, Groove, Step, STEPS};
use ui_kit::Rect;

/// The least a drawn step may have: less could not be seen or taken hold of again.
pub const SOFTEST: f32 = 0.05;

/// The step at `x` of `len` steps spread over `lane`; outside of it the nearest one.
pub fn step_at(lane: Rect, len: usize, x: f32) -> usize {
    let at = (x - lane.x) / lane.w.max(1.0) * len as f32;
    (at.max(0.0) as usize).min(len.max(1) - 1)
}

/// The loudness (or the place of the pedal) at height `y` of `bars`.
pub fn level_at(bars: Rect, y: f32) -> f32 {
    ((bars.bottom() - y) / bars.h.max(1.0)).clamp(0.0, 1.0)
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

/// How many steps later the note of step `i` ends: at the next note, or by its own length.
pub fn sounds_for(groove: &Groove, i: usize) -> f32 {
    let steps = groove.active();
    let Some(step) = steps.get(i) else { return 0.0 };
    let next = steps[i + 1..].iter().position(|s| s.on).map_or(steps.len() - i, |n| n + 1);
    step.length.min(next as f32)
}

/// Turns the steps `from..=to` on, as `brush`, as loud as `level`.
pub fn paint(groove: &mut Groove, from: usize, to: usize, brush: Step, level: f32) {
    for step in groove.steps[from.min(to)..=from.max(to).min(STEPS - 1)].iter_mut() {
        if !step.on {
            // The pedal's line is drawn apart from the notes, and stays.
            *step = Step { on: true, wah: step.wah, ..brush };
        }
        step.velocity = level.max(SOFTEST);
    }
}

/// Sets the loudness of the notes among the steps `from..=to`.
pub fn level(groove: &mut Groove, from: usize, to: usize, level: f32) {
    for step in groove.steps[from.min(to)..=from.max(to).min(STEPS - 1)].iter_mut().filter(|s| s.on) {
        step.velocity = level.max(SOFTEST);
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

/// Twice as long, the second half like the first; as far as there is room.
pub fn double(groove: &mut Groove) {
    let len = groove.active().len();
    if 2 * len <= STEPS {
        groove.steps.copy_within(..len, len);
        groove.len = 2 * len as u8;
    }
}

/// Moves every step `by` later, round the end.
pub fn rotate(groove: &mut Groove, by: isize) {
    let len = groove.active().len();
    groove.steps[..len].rotate_right(by.rem_euclid(len as isize) as usize);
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
    fn the_pointer_finds_steps_and_heights_also_from_outside() {
        let lane = Rect::new(100.0, 0.0, 160.0, 50.0);
        assert_eq!([0.0, 100.0, 115.0, 259.0, 900.0].map(|x| step_at(lane, 16, x)), [0, 0, 1, 15, 15]);
        assert_eq!([-10.0, 0.0, 25.0, 50.0, 99.0].map(|y| level_at(lane, y)), [1.0, 1.0, 0.5, 0.0, 0.0]);
        assert_eq!(step_at(Rect::default(), 0, 5.0), 0);
    }

    #[test]
    fn a_note_lasts_until_the_next_at_most() {
        let mut g = some(&[0, 2, 15]);
        g.steps[0].length = 5.0;
        g.steps[2].length = 5.0;
        g.steps[15].length = 5.0;
        assert_eq!([0, 2, 15, 99].map(|i| sounds_for(&g, i)), [2.0, 5.0, 1.0, 0.0]);
    }

    #[test]
    fn painting_adds_notes_and_levelling_does_not() {
        let mut g = some(&[1]);
        g.steps[1].style = 3;
        g.steps[2].wah = 0.9;
        paint(&mut g, 3, 1, Step { style: 7, wah: 0.0, ..Step::OFF }, 0.6);
        assert_eq!((on(&g), g.steps[1].style, g.steps[2].style, g.steps[2].wah), (vec![1, 2, 3], 3, 7, 0.9));
        level(&mut g, 0, 40, 0.0);
        assert_eq!(on(&g), [1, 2, 3]);
        assert_eq!((g.steps[0].velocity, g.steps[3].velocity), (Step::OFF.velocity, SOFTEST));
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
        clear(&mut g);
        assert!(g.is_empty() && g.len == 32);
    }
}
