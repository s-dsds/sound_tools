//! The keys of the page. The host keeps them unless there is something here they are for.

use super::edit::{self, Chosen, Clip};
use super::{rows, Page, Tool};
use crate::core::Nudge;
use crate::editor::Ctx;
use string_engine::patch::{Degree, Groove, Step};
use string_engine::Kind;
use ui_kit::{Key, Shortcut, Ui};

const fn ctrl(letter: char) -> Shortcut {
    Shortcut { letter, shift: false }
}
/// What is of use while notes are chosen, while there are some to paste, and always.
static WITH_NOTES: [Shortcut; 3] = [ctrl('c'), ctrl('x'), ctrl('d')];
static TO_PASTE: [Shortcut; 1] = [ctrl('v')];
static ALWAYS: [Shortcut; 1] = [ctrl('a')];

/// Notes that are moved by the arrows, from where they were first: they pass over others without
/// wiping them out.
pub(super) struct Walk {
    from: Groove,
    which: Chosen,
    steps: isize,
    rows: isize,
    /// What came of it: if the pattern is another by now, the walk is over.
    now: Groove,
}

/// A note one row higher or lower; a single note on a guitar one note.
fn climb(kind: Kind, note: &mut Step, up: isize) {
    let place = rows::place_of(kind, note);
    match rows::rows(kind)[place.row] {
        rows::Row::Dead | rows::Row::Of(Degree::Walk) => {}
        rows::Row::One => {
            let rung = rows::rung(note.degree) as isize + up;
            note.degree = rows::LADDER[rung.clamp(0, rows::LADDER.len() as isize - 1) as usize];
        }
        _ => {
            let last = rows::rows(kind).len() as isize - 3;
            let row = (place.row as isize - up).clamp(0, last) as usize;
            let live = note.style;
            rows::put(kind, note, rows::Place { row, degree: note.degree }, live);
        }
    }
}

impl Page {
    pub(super) fn shortcuts(&mut self, ui: &mut Ui, ctx: &mut Ctx) {
        let some = !self.chosen.is_empty() && self.tool == Tool::Notes;
        if some {
            ui.own_keys(&[Key::Delete, Key::Backspace, Key::Left, Key::Right, Key::Up, Key::Down]);
            ui.own_shortcuts(&WITH_NOTES);
        }
        if some || self.brush.is_some() || self.menu.is_some() || self.tool != Tool::Notes {
            ui.own_keys(&[Key::Escape]);
        }
        ui.own_shortcuts(&ALWAYS);
        if self.clip.is_some() {
            ui.own_shortcuts(&TO_PASTE);
        }
        let slot = self.slot;
        if Ctx::key(ui, Key::Escape) {
            // One thing after the other.
            if self.menu.take().is_none() && self.brush.take().is_none() {
                if self.tool != Tool::Notes {
                    self.tool = Tool::Notes;
                } else {
                    self.chosen = Chosen::default();
                }
            }
        }
        if Ctx::shortcut(ui, 'a') {
            self.tool = Tool::Notes;
            self.chosen = Chosen::of(0..ctx.doc.grooves[slot].active().len()).there(&ctx.doc.grooves[slot]);
        }
        let groove = ctx.doc.grooves[slot];
        if Ctx::shortcut(ui, 'v') {
            self.paste(&groove, ctx);
        }
        if !some {
            return;
        }
        let which = self.chosen;
        if Ctx::shortcut(ui, 'c') || Ctx::shortcut(ui, 'x') || Ctx::shortcut(ui, 'd') {
            self.clip = Clip::of(&groove, which);
        }
        if Ctx::key(ui, Key::Delete) || Ctx::key(ui, Key::Backspace) || Ctx::shortcut(ui, 'x') {
            self.change(ctx, |g| edit::remove(g, which));
            self.menu = None;
        }
        if Ctx::shortcut(ui, 'd') {
            self.paste(&groove, ctx);
        }
        let way = |more: Key, less: Key| isize::from(Ctx::key(ui, more)) - isize::from(Ctx::key(ui, less));
        let (steps, rows) = (way(Key::Right, Key::Left), way(Key::Up, Key::Down));
        if (steps, rows) != (0, 0) {
            // With Shift by a beat.
            let steps = if ui.input.shift { steps * edit::beat(groove.grid) as isize } else { steps };
            self.walk(&groove, steps, rows, ctx);
        }
    }

    /// Puts the notes that were copied behind the chosen ones, or at the start.
    fn paste(&mut self, groove: &Groove, ctx: &mut Ctx) {
        let Some(clip) = self.clip.clone() else { return };
        let len = groove.active().len();
        let at = self.chosen.each().next().map_or(0, |first| first + clip.span);
        if at >= len {
            ctx.notify("No room behind these notes: the pattern ends there", false);
            return;
        }
        self.tool = Tool::Notes;
        self.chosen = self.change(ctx, |g| clip.paste(g, at));
        let there = self.chosen.len();
        if there < clip.len() {
            ctx.notify(format!("{there} of {} notes had room", clip.len()), false);
        }
    }

    fn walk(&mut self, groove: &Groove, steps: isize, rows: isize, ctx: &mut Ctx) {
        let fresh = || Walk { from: *groove, which: self.chosen, steps: 0, rows: 0, now: *groove };
        let mut walk = self.walk.take().filter(|w| w.now == *groove).unwrap_or_else(fresh);
        let (first, last) = (walk.which.each().next().unwrap_or(0), walk.which.each().next_back().unwrap_or(0));
        walk.steps = (walk.steps + steps).clamp(-(first as isize), (groove.active().len() - 1 - last.min(groove.active().len() - 1)) as isize);
        walk.rows += rows;
        let kind = ctx.kind;
        let (to, chosen) = edit::moved(&walk.from, walk.which, walk.steps, false, |note| {
            (0..walk.rows.unsigned_abs()).for_each(|_| climb(kind, note, walk.rows.signum()));
        });
        if to != *groove {
            // Notes that go on walking are one step to undo.
            self.nudge(ctx, Nudge::Step { slot: self.slot, step: first }, |g| *g = to);
        }
        walk.now = to;
        self.chosen = chosen;
        self.walk = Some(walk);
    }

    /// The pattern is another one now: what was chosen in it is gone.
    pub(super) fn forget_notes(&mut self) {
        (self.chosen, self.walk, self.fresh, self.menu) = (Chosen::default(), None, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::patch::Part;

    #[test]
    fn a_note_climbs_row_by_row_and_stops_at_the_last() {
        let mut bass = Step { on: true, ..Step::OFF };
        climb(Kind::Roots, &mut bass, 1);
        assert_eq!(bass.degree, Degree::Above);
        (0..30).for_each(|_| climb(Kind::Roots, &mut bass, 1));
        assert_eq!(bass.degree, Degree::Tenth);
        (0..30).for_each(|_| climb(Kind::Roots, &mut bass, -1));
        assert_eq!(bass.degree, Degree::LowFifth, "walking by itself is no note");
        let mut chord = Step { on: true, part: Part::High, ..Step::OFF };
        (0..30).for_each(|_| climb(Kind::Wacka, &mut chord, -1));
        assert_eq!(chord.part, Part::Low);
        let mut one = Step { on: true, part: Part::Note, ..Step::OFF };
        climb(Kind::Wacka, &mut one, 1);
        assert_eq!((one.part, one.degree), (Part::Note, Degree::Above));
    }
}
