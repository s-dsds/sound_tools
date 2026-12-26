//! The pointer on the stage: what it would do where it is, and what it does.
//!
//! In an empty cell it puts a note; pulled to the right that gets longer, up and down harder and softer.
//! The middle of a note moves it, its upper edge is its force, its right end its length. With a brush in
//! the hand every cell that is passed gets a note of that style.

use super::rows::{self, Place};
use super::stage::{self, Cells};
use super::{edit, edit::Chosen, Brush, Drag, Page, Tool};
use crate::core::Nudge;
use crate::editor::Ctx;
use string_engine::params::{play, PLAY};
use string_engine::patch::{Groove, Step};
use string_engine::Kind;
use ui_kit::{Interaction, MouseCursor, Pos, Rect, Ui};

/// How far the pointer moves before a click is a drag.
pub const STILL: f32 = 4.0;
/// How far a new note is pulled up or down for all of its force.
const PULL: f32 = 130.0;
/// A notch of the wheel.
const NOTCH: f32 = 0.04;

/// Which part of a note the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Middle,
    Force,
    End,
}

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Note(usize, Grip),
    Cell(usize, Place),
    /// The foot's line, over an empty cell.
    Line(usize, Place),
}

/// What of a pattern is under `at`.
pub fn aim(cells: &Cells, kind: Kind, groove: &Groove, at: Pos, line: bool) -> Aim {
    let (i, place) = (cells.step_at(at.x), cells.place_at(at.y));
    let mut end = None;
    for k in (0..cells.len).filter(|k| groove.steps[*k].on) {
        let block = cells.note(groove, k);
        let there = rows::place_of(kind, &groove.steps[k]);
        // A soft note is low in its row, but all of the row is its; not so with single notes.
        let row = cells.row(there.row);
        let same = if rows::rows(kind)[there.row] == rows::Row::One {
            at.y > block.y - 4.0 && at.y < block.bottom() + 4.0
        } else {
            at.y >= row.y - 2.0 && at.y < row.bottom() + 2.0
        };
        if !same || at.x < block.x - 1.5 || at.x > block.right() + 4.5 {
            continue;
        }
        let edge = (0.3 * block.h).min(5.0);
        if at.x > block.right() + 1.5 {
            end = Some(k);
        } else if block.w > 16.0 && at.x > block.right() - 6.0 {
            return Aim::Note(k, Grip::End);
        } else if block.h > 12.0 && (at.y - block.y).abs() < edge {
            return Aim::Note(k, Grip::Force);
        } else {
            return Aim::Note(k, Grip::Middle);
        }
    }
    match end {
        Some(k) => Aim::Note(k, Grip::End),
        None if line && (cells.foot_y(groove, at.x) - at.y).abs() < 5.0 => Aim::Line(i, place),
        None => Aim::Cell(i, place),
    }
}

/// The notes whose blocks a rectangle touches.
fn within(cells: &Cells, groove: &Groove, rect: Rect) -> Chosen {
    Chosen::of((0..cells.len).filter(|i| groove.steps[*i].on).filter(|i| {
        let common = cells.note(groove, *i).intersect(&rect);
        common.w > 0.0 && common.h > 0.0
    }))
}

/// The rectangle between two points.
pub fn between(a: Pos, b: Pos) -> Rect {
    Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
}

/// A length pulled to `to`: whole steps hold the pointer a little.
fn snapped(to: f32) -> f32 {
    if (to - to.round()).abs() < 0.13 && to > 0.5 { to.round() } else { to }
}

/// Moves a note by rows, for several at once: only among those of its sort.
fn shifted(kind: Kind, note: &mut Step, from: Place, to: Place, live: u8) {
    use rows::Row;
    let all = rows::rows(kind);
    let place = rows::place_of(kind, note);
    let sort = |row: Row| match row {
        Row::Of(string_engine::patch::Degree::Walk) | Row::Dead => 0,
        Row::One => 1,
        _ => 2,
    };
    match sort(all[place.row]) {
        0 => {}
        1 => {
            if from.row == to.row {
                let rung = rows::rung(note.degree) as isize + rows::rung(to.degree) as isize - rows::rung(from.degree) as isize;
                note.degree = rows::LADDER[rung.clamp(0, rows::LADDER.len() as isize - 1) as usize];
            }
        }
        _ => {
            let last = all.iter().rposition(|row| sort(*row) == 2).unwrap_or(0);
            let row = (place.row + to.row).saturating_sub(from.row).min(last);
            rows::put(kind, note, Place { row, degree: note.degree }, live);
        }
    }
}

impl Page {
    /// The style of the next note that is not dead.
    pub(super) fn live(&self, ctx: &Ctx) -> u8 {
        let chosen = ctx.value(PLAY.at(play::STYLE)) as u8;
        self.last[0].map_or(chosen, |note| note.style)
    }

    /// Remembers a note: the next one is like it.
    pub(super) fn remember(&mut self, kind: Kind, note: &Step) {
        let dead = rows::is_dead(kind, note.style);
        if !dead {
            self.home = rows::place_of(kind, note);
        }
        self.last[usize::from(dead)] = Some(Step { on: true, ..*note });
    }

    /// The note a click would put at `place` of step `i`: as hard and long as the last one, or the one that
    /// is there, which moves over.
    pub(super) fn next_note(&self, groove: &Groove, i: usize, place: Place, ctx: &Ctx) -> Step {
        let kind = ctx.kind;
        let there = groove.steps[i];
        let style = match self.brush {
            Some(Brush::Style(style)) => Some(style),
            _ => None,
        };
        let place = style.map_or(place, |style| rows::fitting(kind, style, place, self.home));
        let dead = rows::rows(kind)[place.row] == rows::Row::Dead;
        let mut note = if there.on {
            there
        } else {
            let plain = if dead { Step { velocity: 0.5, ..Step::OFF } } else { Step { style: self.live(ctx), ..Step::OFF } };
            // Direction, semitones and all that belong to one note, not to the next.
            let last = self.last[usize::from(dead)].unwrap_or(plain);
            Step { style: last.style, velocity: last.velocity, length: last.length, ..Step::OFF }
        };
        note.on = true;
        if let Some(style) = style {
            note.style = style;
        }
        rows::put(kind, &mut note, place, self.live(ctx));
        note
    }

    /// Changes the pattern to `to`, as part of what is being done.
    fn becomes(&mut self, ctx: &mut Ctx, to: Groove) {
        if ctx.doc.grooves[self.slot] != to {
            self.change(ctx, |g| *g = to);
        }
    }

    /// One frame of the pointer among the notes. What it is on, if that matters now.
    pub(super) fn hand(&mut self, ui: &mut Ui, cells: &Cells, it: Interaction, ctx: &mut Ctx) -> Option<Aim> {
        let doc = ctx.doc.clone();
        let groove = &doc.grooves[self.slot];
        let mouse = ui.input.mouse;
        let line = self.foot_shows(ctx) && self.brush.is_none();
        let mut aim = aim(cells, ctx.kind, groove, mouse, line);
        if let (Aim::Note(i, _), i2) = (aim, cells.step_at(mouse.x)) {
            // Where a long note goes on ringing, a brush puts one of its own, and Ctrl another one like it.
            let another = matches!(self.brush, Some(Brush::Style(_))) || ui.input.ctrl;
            if another && i2 != i && !groove.steps[i2].on && self.drag.is_none() {
                aim = Aim::Cell(i2, cells.place_at(mouse.y));
            }
        }
        if it.pressed {
            self.press(ui, cells, groove, aim, it, ctx);
        }
        if let Some(drag) = self.drag {
            if it.held && !it.pressed {
                self.pull(ui, cells, drag, it, ctx);
            }
            if it.released {
                self.let_go(ui, drag, it, ctx);
            }
        } else if it.hovered && !it.held {
            if it.right_pressed {
                self.open_note_menu(cells, aim, ctx);
            }
            if let (Aim::Note(i, _), true) = (aim, ui.input.wheel.y != 0.0) {
                let which = if self.chosen.has(i) { self.chosen } else { Chosen::one(i) };
                let by = ui.input.wheel.y * NOTCH * if ui.input.shift { 0.25 } else { 1.0 };
                self.nudge(ctx, Nudge::Step { slot: self.slot, step: i }, |g| edit::force(g, which, by));
                self.remember(ctx.kind, &ctx.doc.grooves[self.slot].steps[i]);
            }
        }
        if it.hovered || it.held {
            ui.set_cursor(match (self.drag, aim) {
                (Some(Drag::Length(_)), _) => MouseCursor::EwResize,
                (Some(Drag::Force(_)), _) => MouseCursor::NsResize,
                (Some(Drag::Move { moves: true, .. }), _) => MouseCursor::HandGrabbing,
                (Some(_), _) => MouseCursor::Hand,
                _ if self.erases(ui) => MouseCursor::Crosshair,
                (None, Aim::Note(_, Grip::End)) => MouseCursor::EwResize,
                (None, Aim::Note(_, Grip::Force)) => MouseCursor::NsResize,
                (None, Aim::Note(_, Grip::Middle)) => MouseCursor::Hand,
                (None, Aim::Line(..)) => MouseCursor::NsResize,
                (None, Aim::Cell(..)) => if ui.input.shift { MouseCursor::Crosshair } else { MouseCursor::Cell },
            });
        }
        it.hovered.then_some(aim)
    }

    /// Whether a click takes a note out.
    pub(super) fn erases(&self, ui: &Ui) -> bool {
        self.brush == Some(Brush::Eraser) || ui.input.alt
    }

    fn press(&mut self, ui: &Ui, cells: &Cells, groove: &Groove, aim: Aim, it: Interaction, ctx: &mut Ctx) {
        let (kind, mouse) = (ctx.kind, ui.input.mouse);
        let fresh = self.fresh.take();
        ctx.begin_gesture();
        self.before = Some(Box::new(*groove));
        if self.erases(ui) {
            self.erase(cells, mouse, mouse, ctx);
            self.drag = Some(Drag::Erase { last: mouse });
            return;
        }
        match aim {
            // The second click of a double one, where the first had put the note, is just a click.
            Aim::Note(i, _) if it.double && fresh != Some(i) => {
                self.change(ctx, |g| g.steps[i].on = false);
                self.chosen = Chosen::default();
            }
            Aim::Note(i, _) if ui.input.shift => self.chosen.turn(i),
            Aim::Note(i, Grip::Middle) if self.brush.is_some() => self.paint(cells, i, i, mouse.y, ctx),
            Aim::Note(i, grip) => {
                if !self.chosen.has(i) {
                    self.chosen = Chosen::one(i);
                }
                self.remember(kind, &groove.steps[i]);
                self.began_with = self.chosen;
                self.drag = Some(match grip {
                    Grip::Middle => Drag::Move { step: i, from: mouse, moves: false },
                    Grip::Force => Drag::Force(i),
                    Grip::End => Drag::Length(i),
                });
            }
            Aim::Cell(..) if ui.input.shift => self.drag = Some(Drag::Band { from: mouse, old: self.chosen }),
            Aim::Line(i, place) => self.drag = Some(Drag::Line { step: i, place }),
            Aim::Cell(i, _) if self.brush.is_some() => self.paint(cells, i, i, mouse.y, ctx),
            Aim::Cell(i, place) => self.place(groove, i, place, ctx),
        }
    }

    /// Puts a note where the pointer is.
    fn place(&mut self, groove: &Groove, i: usize, place: Place, ctx: &mut Ctx) {
        let note = self.next_note(groove, i, place, ctx);
        self.change(ctx, |g| edit::put(g, i, note));
        self.remember(ctx.kind, &note);
        self.chosen = Chosen::one(i);
        self.began = note;
        self.fresh = Some(i);
        self.drag = Some(Drag::New { step: i, moves: false });
    }

    pub(super) fn pull(&mut self, ui: &Ui, cells: &Cells, drag: Drag, it: Interaction, ctx: &mut Ctx) {
        let Some(before) = self.before.as_deref().copied() else { return };
        let (kind, mouse, far) = (ctx.kind, ui.input.mouse, it.from_press);
        let still = far.x.hypot(far.y) < STILL;
        let steps = |x: f32| ((x - cells.area.x) / cells.width()).max(0.0);
        // The most a note can ring from where it is.
        let most = |i: usize| edit::until_next(&before, i) as f32;
        match drag {
            Drag::New { step, moves } => {
                let mut to = ctx.doc.grooves[self.slot];
                let note = to.steps[step];
                if still && !moves {
                    return;
                }
                let end = steps(mouse.x) - step as f32;
                let longer = if end > 1.0 { snapped(end).clamp(Step::SHORTEST, most(step)) } else { self.began.length };
                let up = if far.y.abs() > 8.0 { -(far.y - 8.0 * far.y.signum()) / PULL } else { 0.0 };
                to.steps[step] = Step { length: longer, velocity: (self.began.velocity + up).clamp(edit::SOFTEST, 1.0), ..note };
                self.becomes(ctx, to);
                self.drag = Some(Drag::New { step, moves: true });
                self.remember(kind, &to.steps[step]);
            }
            Drag::Move { step, from, moves } => {
                if still && !moves {
                    return;
                }
                let by = (far.x / cells.width()).round() as isize;
                let live = self.live(ctx);
                let grip = cells.note(&before, step).center().y - from.y;
                let (was, to) = (cells.place_at(from.y + grip), cells.place_at(mouse.y + grip));
                let over = cells.place_at(mouse.y);
                let alone = self.began_with.len() == 1;
                let (there, chosen) = edit::moved(&before, self.began_with, by, ui.input.ctrl, |note| {
                    if !alone {
                        shifted(kind, note, was, to, live);
                    } else if rows::rows(kind)[over.row] == rows::Row::One {
                        rows::put(kind, note, Place { degree: to.degree, ..over }, live);
                    } else if over.row != rows::place_of(kind, note).row {
                        rows::put(kind, note, over, live);
                    }
                });
                self.chosen = chosen;
                self.becomes(ctx, there);
                self.drag = Some(Drag::Move { step, from, moves: true });
            }
            Drag::Force(i) => {
                let fine = if ui.input.shift { 0.2 } else { 1.0 };
                let by = -far.y * fine / cells.pull(&before.steps[i]);
                let mut to = before;
                edit::force(&mut to, self.chosen, by);
                self.becomes(ctx, to);
                self.remember(kind, &to.steps[i]);
            }
            Drag::Length(i) => {
                let old = edit::sounds_for(&before, i);
                let to = snapped(old + far.x / cells.width()).clamp(Step::SHORTEST, most(i));
                let mut there = before;
                for k in self.chosen.with(Chosen::one(i)).each() {
                    let length = if k == i { to } else { edit::sounds_for(&before, k) + to - old };
                    there.steps[k].length = length.clamp(Step::SHORTEST, most(k));
                }
                if !still || to != old {
                    self.becomes(ctx, there);
                }
                self.remember(kind, &there.steps[i]);
            }
            Drag::Paint { last } => self.paint(cells, last, cells.step_at(mouse.x), mouse.y, ctx),
            Drag::Erase { last } => {
                self.erase(cells, last, mouse, ctx);
                self.drag = Some(Drag::Erase { last: mouse });
            }
            Drag::Band { from, old } => self.chosen = old.with(within(cells, &before, between(from, mouse))),
            Drag::Beats { from } => {
                let to = cells.step_at(mouse.x);
                self.chosen = Chosen::of(from.min(to)..=from.max(to)).there(&before);
            }
            Drag::Line { step, .. } => {
                if !still {
                    self.draw_foot(cells, step, mouse, ctx);
                }
            }
            Drag::Foot { last } => self.draw_foot(cells, last, mouse, ctx),
            Drag::Level { last } => self.draw_level(cells, last, mouse, ctx),
        }
    }

    pub(super) fn let_go(&mut self, ui: &Ui, drag: Drag, it: Interaction, ctx: &mut Ctx) {
        match drag {
            // Just a click on the line: that was for the cell under it.
            Drag::Line { step, place } if it.clicked => {
                let groove = ctx.doc.grooves[self.slot];
                self.place(&groove, step, place, ctx);
            }
            // A click on one of several is for that one.
            Drag::Move { step, moves: false, .. } => self.chosen = Chosen::one(step),
            Drag::Band { from, .. } if from.distance(ui.input.mouse) < STILL => self.chosen = Chosen::default(),
            Drag::Beats { from } if it.from_press.x.abs() < STILL => {
                let beat = edit::beat(ctx.doc.grooves[self.slot].grid);
                let first = from / beat * beat;
                self.chosen = Chosen::of(first..first + beat).there(&ctx.doc.grooves[self.slot]);
            }
            _ => {}
        }
        if let Drag::Move { moves: true, .. } = drag {
            if let Some(i) = self.chosen.each().next() {
                self.remember(ctx.kind, &ctx.doc.grooves[self.slot].steps[i]);
            }
        }
        self.drag = None;
        self.before = None;
        ctx.end_gesture();
    }

    /// Puts notes of the brush's style on the steps passed. Those that are there and not in the way stay.
    fn paint(&mut self, cells: &Cells, from: usize, to: usize, y: f32, ctx: &mut Ctx) {
        let kind = ctx.kind;
        let under = cells.place_at(y);
        let mut there = ctx.doc.grooves[self.slot];
        let first = self.drag.is_none();
        let range = if first { from..=to } else if to >= from { from + 1..=to } else { to..=from.saturating_sub(1) };
        if first || from != to {
            for i in range {
                let old = there.steps[i];
                let mine = old.on && rows::place_of(kind, &old).row == under.row;
                if first || !old.on || mine {
                    let place = if mine { rows::place_of(kind, &old) } else { under };
                    let note = self.next_note(&there, i, place, ctx);
                    edit::put(&mut there, i, note);
                    self.remember(kind, &note);
                }
            }
            self.becomes(ctx, there);
        }
        self.chosen = Chosen::default();
        self.drag = Some(Drag::Paint { last: to });
    }

    /// Takes out what the pointer went over.
    fn erase(&mut self, cells: &Cells, from: Pos, to: Pos, ctx: &mut Ctx) {
        let mut there = ctx.doc.grooves[self.slot];
        let n = (from.distance(to) / 4.0).ceil().clamp(1.0, 400.0) as usize;
        for k in 0..=n {
            let u = k as f32 / n as f32;
            let at = Pos::new(from.x + (to.x - from.x) * u, from.y + (to.y - from.y) * u);
            if let Aim::Note(i, _) = aim(cells, ctx.kind, &there, at, false) {
                there.steps[i].on = false;
            }
        }
        self.chosen = self.chosen.there(&there);
        self.becomes(ctx, there);
    }

    /// The ruler over the stage: a drag along it chooses all notes of a stretch, a click those of a beat.
    pub(super) fn ruler_hand(&mut self, ui: &mut Ui, cells: &Cells, rect: Rect, ctx: &mut Ctx) {
        let it = ui.interact(Ui::id("groove-ruler"), rect);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.pressed {
            self.tool = Tool::Notes;
            self.before = Some(Box::new(ctx.doc.grooves[self.slot]));
            self.drag = Some(Drag::Beats { from: cells.step_at(ui.input.mouse.x) });
        }
        if let Some(drag @ Drag::Beats { .. }) = self.drag {
            if it.held {
                self.pull(ui, cells, drag, it, ctx);
            }
            if it.released {
                self.let_go(ui, drag, it, ctx);
            }
        }
        ctx.hover(ui, rect, "Drag along the beats to choose the notes there, or click a beat  \u{b7}  Then Ctrl+C, Ctrl+D, arrows, Delete");
    }

    /// What the pointer would do, in the line at the bottom.
    pub(super) fn say_aim(&self, ui: &Ui, cells: &Cells, groove: &Groove, aim: Aim, ctx: &mut Ctx) {
        let kind = ctx.kind;
        let several = self.chosen.len();
        let text = match (self.drag, aim) {
            (Some(Drag::Foot { .. } | Drag::Level { .. } | Drag::Line { .. }), _) => return,
            (Some(Drag::Band { .. } | Drag::Beats { .. }), _) => format!("{several} notes"),
            (Some(Drag::New { step, .. } | Drag::Move { step, .. } | Drag::Force(step) | Drag::Length(step)), _) => {
                let i = if matches!(self.drag, Some(Drag::Move { .. })) { self.chosen.each().next().unwrap_or(step) } else { step };
                let note = &groove.steps[i.min(groove.steps.len() - 1)];
                format!(
                    "Step {}  \u{b7}  {}  \u{b7}  force {:.0} %  \u{b7}  {:.2} steps{}", i + 1, stage::said(kind, note), note.velocity * 100.0,
                    note.length, if matches!(self.drag, Some(Drag::Move { .. })) { "  \u{b7}  Ctrl: a copy" } else { "" },
                )
            }
            _ if self.erases(ui) => "Click or drag over notes to take them out".to_owned(),
            (_, Aim::Note(i, grip)) => {
                let note = &groove.steps[i];
                let does = match (grip, self.brush) {
                    (Grip::Middle, Some(Brush::Style(style))) => format!("Click: {}", kind.styles()[usize::from(style).min(11)].name),
                    (Grip::Middle, _) if several > 1 && self.chosen.has(i) => {
                        format!("Drag: move all {several}  \u{b7}  Ctrl+D: again behind them  \u{b7}  Delete")
                    }
                    (Grip::Middle, _) if cells.step_at(ui.input.mouse.x) != i => "Drag: move  \u{b7}  Ctrl+click: another note here  \u{b7}  Double click: take out  \u{b7}  Right click: how it is played".to_owned(),
                    (Grip::Middle, _) => "Drag: move  \u{b7}  Wheel: force  \u{b7}  Double click: take out  \u{b7}  Right click: how it is played".to_owned(),
                    (Grip::Force, _) => "Drag up and down: harder or softer  \u{b7}  Shift: fine".to_owned(),
                    (Grip::End, _) => "Drag sideways: longer or shorter".to_owned(),
                };
                format!("Step {}  \u{b7}  {}, {:.0} %  \u{b7}  {does}", i + 1, stage::said(kind, note), note.velocity * 100.0)
            }
            (_, Aim::Line(..)) => "Drag: draw where the foot goes  \u{b7}  Click: a note".to_owned(),
            (_, Aim::Cell(i, place)) => {
                let note = self.next_note(groove, i, place, ctx);
                let drag = if self.brush.is_some() { "drag along for more, Escape puts the brush down" } else { "drag right for a longer one, up for a harder one, Shift+drag to choose several" };
                format!("Step {}  \u{b7}  Click: {}, {:.0} %  \u{b7}  {drag}", i + 1, stage::said(kind, &note), note.velocity * 100.0)
            }
        };
        ctx.say(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::rows::Shares;
    use string_engine::patch::Degree;

    fn line() -> (Cells, Groove) {
        let mut g = Groove::empty();
        g.steps[0] = Step { on: true, length: 3.0, velocity: 0.6, ..Step::OFF };
        g.steps[4] = Step { on: true, length: 1.0, degree: Degree::Fifth, ..Step::OFF };
        g.steps[5] = Step { on: true, length: 0.3, degree: Degree::Fifth, ..Step::OFF };
        (Cells::new(Rect::new(80.0, 140.0, 1120.0, 288.0), Kind::Roots, 16, Shares::of(Kind::Roots, &g, None)), g)
    }

    #[test]
    fn every_part_of_a_note_can_be_taken_hold_of() {
        let (cells, g) = line();
        let at = |x: f32, y: f32| aim(&cells, Kind::Roots, &g, Pos::new(x, y), false);
        let long = cells.note(&g, 0);
        assert_eq!(at(long.center().x, long.center().y), Aim::Note(0, Grip::Middle));
        assert_eq!(at(long.center().x, long.y - 1.0), Aim::Note(0, Grip::Force));
        assert_eq!(at(long.right() - 2.0, long.center().y), Aim::Note(0, Grip::End));
        assert_eq!(at(long.right() + 3.0, long.center().y), Aim::Note(0, Grip::End));
        // The end of one that touches the next belongs to it, the start of the next to that.
        let (tied, next) = (cells.note(&g, 4), cells.note(&g, 5));
        assert_eq!(at(tied.right() - 1.0, tied.center().y), Aim::Note(4, Grip::End));
        assert_eq!(at(next.x + 2.0, next.center().y), Aim::Note(5, Grip::Middle));
        assert!(matches!(at(long.center().x, tied.center().y), Aim::Cell(1, Place { degree: Degree::Fifth, .. })));
    }

    #[test]
    fn several_notes_go_up_and_down_together_and_the_dead_stay() {
        let kind = Kind::Upright;
        let place = |degree| rows::place_of(kind, &Step { degree, ..Step::OFF });
        let mut notes = [Degree::Octave, Degree::Fifth, Degree::Walk].map(|degree| Step { on: true, degree, ..Step::OFF });
        notes.iter_mut().for_each(|n| shifted(kind, n, place(Degree::Third), place(Degree::Fourth), 0));
        assert_eq!(notes.map(|n| n.degree), [Degree::Tenth, Degree::Sixth, Degree::Walk]);
        notes.iter_mut().for_each(|n| shifted(kind, n, place(Degree::Tenth), place(Degree::LowFifth), 0));
        assert_eq!(notes.map(|n| n.degree), [Degree::LowFifth, Degree::LowFifth, Degree::Walk]);
    }

    #[test]
    fn whole_steps_hold_the_end_of_a_note() {
        assert_eq!([0.2, 0.95, 1.1, 2.5].map(snapped), [0.2, 1.0, 1.0, 2.5]);
    }
}
