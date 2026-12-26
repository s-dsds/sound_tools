//! All there is about one note, beside it: how it is played, on which strings, which note, the stroke, and
//! how long. It stays open, so that several things can be tried while the pattern runs.
//!
//! It is in front of the stage: it takes the pointer before the stage does ([`Page::note_menu`]) and is
//! drawn after it ([`Page::draw_note_menu`]).

use super::edit::{self, Chosen};
use super::hand::Aim;
use super::stage::{self, Cells};
use super::{rows, signs, Page, Parts};
use crate::editor::{widgets, Ctx};
use string_engine::kind::STYLES;
use string_engine::patch::{Degree, Groove, Part, Step, Stroke};
use string_engine::Kind;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// The open menu.
pub struct Open {
    pub step: usize,
    /// The note a click would have put there, if there is none.
    pub note: Step,
    panel: Rect,
}

/// What a click in the menu does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Close,
    /// Takes the note out, or puts one there.
    Switch,
    Style(u8),
    Part(Part),
    Note(Degree),
    Stroke(Stroke),
    Shift(i8),
    Length(f32),
}

const LENGTHS: [(&str, f32); 7] = [
    ("tick", 0.15), ("short", 0.4), ("full", 0.9), ("tied", 1.0), ("2 steps", 2.0), ("4 steps", 4.0), ("ring on", Step::LONGEST),
];
const PARTS: [(Part, &str); 4] = [(Part::High, "high"), (Part::All, "all"), (Part::Low, "low"), (Part::Note, "one note")];
const STROKES: [(Stroke, &str); 3] = [(Stroke::Auto, "as it goes"), (Stroke::Down, "down"), (Stroke::Up, "up")];
/// Semitones a bass or a hand can be moved by at once.
const SHIFT: i8 = 12;

const W: f32 = 424.0;
const EDGE: f32 = 12.0;
const ROW: f32 = 22.0;
const APART: f32 = 7.0;
const TILE: f32 = 36.0;
/// Room for the word at the left of a row.
const WORD: f32 = 58.0;

fn height(kind: Kind) -> f32 {
    2.0 * EDGE + ROW + APART + 2.0 * TILE + 3.0 + if kind.is_guitar() { 5.0 } else { 3.0 } * (ROW + APART)
}

/// The rows under the styles, by their word.
fn lines(kind: Kind) -> &'static [&'static str] {
    if kind.is_guitar() { &["Strings", "Note", "Stroke", "Semitones", "Length"] } else { &["Note", "Semitones", "Length"] }
}

fn line(panel: Rect, i: usize) -> Rect {
    let top = panel.y + EDGE + ROW + APART + 2.0 * TILE + 3.0 + APART;
    Rect::new(panel.x + EDGE, top + i as f32 * (ROW + APART), panel.w - 2.0 * EDGE, ROW)
}

/// Everything that can be clicked, and where.
fn cells(kind: Kind, panel: Rect) -> Vec<(Act, Rect)> {
    let mut head = panel.inset_xy(EDGE, EDGE).take_top(ROW);
    let mut out = vec![(Act::Close, head.take_right(ROW))];
    head.take_right(6.0);
    out.push((Act::Switch, head.take_right(82.0)));
    let mut tiles = panel.inset_xy(EDGE, EDGE);
    tiles.take_top(ROW + APART);
    for i in 0..STYLES {
        let row = Rect { h: TILE, y: tiles.y + (i / 6) as f32 * (TILE + 3.0), ..tiles };
        out.push((Act::Style(i as u8), row.column(i % 6, 6, 3.0)));
    }
    for (n, word) in lines(kind).iter().enumerate() {
        let mut row = line(panel, n);
        row.take_left(WORD);
        let mut few = |acts: &[Act]| {
            // The one with a word among the numbers needs more room.
            let share = |act: &Act| if *act == Act::Note(Degree::Walk) { 1.6 } else { 1.0 };
            let one = (row.w - 3.0 * (acts.len() - 1) as f32) / acts.iter().map(share).sum::<f32>();
            for act in acts {
                out.push((*act, row.take_left(one * share(act))));
                row.take_left(3.0);
            }
        };
        match *word {
            "Strings" => few(&PARTS.map(|(part, _)| Act::Part(part))),
            "Note" => few(&Degree::ALL.map(Act::Note)),
            "Stroke" => few(&STROKES.map(|(stroke, _)| Act::Stroke(stroke))),
            "Length" => few(&LENGTHS.map(|(_, length)| Act::Length(length))),
            _ => few(&[-SHIFT, -2, -1, 0, 1, 2, SHIFT].map(Act::Shift)),
        }
    }
    out
}

/// What a choice does to a note.
fn apply(act: Act, note: &mut Step) {
    match act {
        Act::Style(style) => note.style = style,
        Act::Part(part) => note.part = part,
        Act::Note(degree) => (note.part, note.degree) = (Part::Note, degree),
        Act::Stroke(stroke) => note.stroke = stroke,
        // 0 is where it was; the others add up.
        Act::Shift(0) => note.shift = 0,
        Act::Shift(by) => note.shift = (note.shift + by).clamp(-SHIFT, SHIFT),
        Act::Length(length) => note.length = length,
        Act::Close | Act::Switch => {}
    }
}

/// Whether a choice is how the note is now.
fn holds(act: Act, kind: Kind, note: &Step) -> bool {
    let one = !kind.is_guitar() || note.part == Part::Note || rows::is_line(kind, note.style);
    match act {
        Act::Style(style) => note.style == style,
        Act::Part(part) => if one { part == Part::Note } else { note.part == part },
        Act::Note(degree) => one && note.degree == degree,
        Act::Stroke(stroke) => note.stroke == stroke,
        Act::Shift(0) => note.shift == 0,
        Act::Length(length) => (note.length - length).abs() < 0.01,
        _ => false,
    }
}

/// Whether a choice changes anything one hears: what is dead has no note, and rings no longer.
fn counts(act: Act, kind: Kind, note: &Step) -> bool {
    let dead = rows::is_dead(kind, note.style);
    match act {
        Act::Note(_) | Act::Shift(_) | Act::Length(_) => !dead,
        Act::Part(_) => !rows::is_line(kind, note.style),
        _ => true,
    }
}

/// Beside `block`, where there is room for it on the stage.
fn beside(block: Rect, lane: Rect, h: f32) -> Rect {
    let right = block.right() + 10.0;
    let x = if right + W <= lane.right() { right } else { block.x - 10.0 - W };
    let x = x.clamp(lane.x, (lane.right() - W).max(lane.x));
    let y = (block.center().y - 0.5 * h).clamp(lane.y - 14.0, (lane.bottom() - h).max(lane.y - 14.0));
    Rect::new(x, y, W, h)
}

/// Where the menu opens for a note.
fn panel(lane: &Cells, block: Rect, kind: Kind) -> Rect {
    // Not wider than the first step or two, or the menu ends up far from what it is for.
    beside(Rect { w: block.w.min(2.0 * lane.width()), ..block }, lane.area, height(kind))
}

/// The switch and a style in the menu of the note at step `i`, for tests.
pub fn spots(lane: &Cells, kind: Kind, groove: &Groove, i: usize, style: usize) -> [Rect; 2] {
    let all = cells(kind, panel(lane, lane.note(groove, i), kind));
    [Act::Switch, Act::Style(style as u8)].map(|act| all.iter().find(|c| c.0 == act).map_or(Rect::default(), |c| c.1))
}

impl Page {
    pub(super) fn open_note_menu(&mut self, lane: &Cells, aim: Aim, ctx: &Ctx) {
        let groove = &ctx.doc.grooves[self.slot];
        let (step, note, block) = match aim {
            Aim::Note(i, _) => (i, groove.steps[i], lane.note(groove, i)),
            Aim::Cell(i, place) | Aim::Line(i, place) => {
                let note = self.next_note(groove, i, place, ctx);
                (i, note, lane.block(i, &note, 1.0))
            }
        };
        if matches!(aim, Aim::Note(..)) && !self.chosen.has(step) {
            self.chosen = Chosen::one(step);
        }
        if !groove.steps[step].on {
            self.chosen = Chosen::default();
        }
        self.menu = Some(Open { step, note, panel: panel(lane, block, ctx.kind) });
    }

    /// The menu's turn with the pointer.
    pub(super) fn note_menu(&mut self, ui: &mut Ui, area: Rect, at: &Parts, ctx: &mut Ctx) {
        let Some(open) = &self.menu else { return };
        let (panel, step) = (open.panel, open.step);
        let mut act = None;
        for (i, (this, rect)) in cells(ctx.kind, panel).into_iter().enumerate() {
            let it = ui.interact(Ui::id_n(Ui::id("note-menu"), i), rect);
            if it.clicked {
                act = Some(this);
            }
        }
        let inside = panel.contains(ui.input.mouse);
        ui.interact(Ui::id("note-menu-panel"), panel);
        // A click beside it closes it, and does nothing else on the stage.
        ui.interact(Ui::id("note-menu-veil"), Rect { y: at.ruler.y, h: at.lane.bottom() - at.ruler.y, ..area });
        let gone = !inside && (ui.input.pressed || ui.input.right_pressed) || step >= ctx.doc.grooves[self.slot].active().len();
        if gone || act == Some(Act::Close) {
            self.menu = None;
        } else if let Some(act) = act {
            self.note_act(step, act, ctx);
        }
    }

    fn note_act(&mut self, i: usize, act: Act, ctx: &mut Ctx) {
        let new = self.menu.as_ref().map_or(Step::OFF, |open| open.note);
        let on = ctx.doc.grooves[self.slot].steps[i].on;
        // Several that are chosen are changed together.
        let which = if self.chosen.has(i) { self.chosen } else { Chosen::one(i) };
        self.change(ctx, |g| match act {
            Act::Switch if on => edit::remove(g, which),
            _ => {
                if !on {
                    // Choosing how a note is played there puts one there.
                    edit::put(g, i, new);
                }
                which.each().for_each(|i| apply(act, &mut g.steps[i]));
            }
        });
        let note = ctx.doc.grooves[self.slot].steps[i];
        if note.on {
            self.chosen = which;
            self.remember(ctx.kind, &note);
        } else {
            self.menu = None;
        }
    }

    /// Whether the open menu is under the pointer.
    pub(super) fn menu_covers(&self, at: Pos) -> bool {
        self.menu.as_ref().is_some_and(|open| open.panel.contains(at))
    }

    pub(super) fn draw_note_menu(&self, ui: &mut Ui, ctx: &mut Ctx) {
        let Some(open) = &self.menu else { return };
        let (t, kind, panel) = (ui.theme, ctx.kind, open.panel);
        let there = ctx.doc.grooves[self.slot].steps[open.step];
        let note = if there.on { there } else { open.note };
        ui.p.shadow(panel, 10.0, 18.0, Color::BLACK.alpha(0.6));
        ui.p.rrect(panel, 10.0, t.panel);
        ui.p.rrect_stroke(panel, 10.0, 1.0, t.control_hover);
        let mut head = panel.inset_xy(EDGE, EDGE).take_top(ROW);
        head.take_right(ROW + 6.0 + 82.0 + 8.0);
        let several = self.chosen.len();
        let title = if several > 1 && self.chosen.has(open.step) { format!("{several} notes") } else { format!("Step {}", open.step + 1) };
        let bold = Text::new(13.0, t.text).bold();
        ui.p.text_in(head.take_left(ui.p.text_width(&title, bold) + 10.0), &title, bold);
        widgets::text_in(&mut ui.p, head, &stage::said(kind, &note), Text::new(11.0, t.text_dim));
        for (i, word) in lines(kind).iter().enumerate() {
            ui.p.text_in(line(panel, i), word, Text::new(10.5, t.text_dim));
        }
        for (act, rect) in cells(kind, panel) {
            let hot = ui.hovers(rect);
            let on = there.on && holds(act, kind, &note);
            let live = counts(act, kind, &note);
            if hot {
                ui.set_cursor(MouseCursor::Hand);
            }
            let ground = if on { t.accent } else if hot { t.control_hover } else { t.control };
            let ground = if live { ground } else { ground.mix(t.panel, 0.55) };
            if act != Act::Close || hot {
                ui.p.rrect(rect, 5.0, ground);
            }
            let ink = if on { ctx.look.ink } else if live { t.text } else { t.text_dim };
            let style = Text { bold: on, ..Text::new(10.5, ink) }.align(Align::Center);
            let word = match act {
                Act::Close => {
                    widgets::cross(&mut ui.p, rect.center(), 3.5, if hot { t.text } else { t.text_dim });
                    continue;
                }
                Act::Style(i) => {
                    let color = if on { ctx.look.ink } else { stage::tone(ctx.look, i) };
                    signs::style(&mut ui.p, kind, i, Pos::new(rect.center().x, rect.y + 12.0), 6.0, color);
                    ui.p.text_in(Rect { y: rect.bottom() - 15.0, h: 13.0, ..rect }, kind.styles()[usize::from(i).min(STYLES - 1)].name, style);
                    if hot {
                        ctx.say(kind.styles()[usize::from(i).min(STYLES - 1)].hint);
                    }
                    continue;
                }
                Act::Switch => if there.on { "Take it out" } else { "Put it here" }.to_owned(),
                Act::Part(part) => PARTS.iter().find(|p| p.0 == part).map_or("", |p| p.1).to_owned(),
                Act::Stroke(stroke) => STROKES.iter().find(|s| s.0 == stroke).map_or("", |s| s.1).to_owned(),
                Act::Note(degree) => stage::short(degree).to_owned(),
                Act::Shift(0) => if note.shift == 0 { "none".to_owned() } else { format!("now {:+}", note.shift) },
                Act::Shift(by) => format!("{by:+}"),
                Act::Length(length) => LENGTHS.iter().find(|l| l.1 == length).map_or("", |l| l.0).to_owned(),
            };
            ui.p.text_in(rect, &word, style);
            if hot {
                let hint = match act {
                    Act::Note(degree) => format!("Plays {}.", rows::degree_words(degree)),
                    Act::Shift(0) => "No semitones up or down.".to_owned(),
                    Act::Shift(_) => "Semitones up or down; clicks add up.".to_owned(),
                    Act::Length(_) => format!("It rings for {:.2} steps, or until the next note. Its right end can be pulled too.", note.length),
                    Act::Stroke(Stroke::Auto) => "The hand goes down on the beats and up between them, as hands do.".to_owned(),
                    Act::Switch if there.on => "A double click on a note takes it out too.".to_owned(),
                    _ => continue,
                };
                ctx.say(hint);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_in_the_menu_lies_on_anything_else_and_it_fits_the_stage() {
        let lane = Rect::new(82.0, 142.0, 1138.0, 288.0);
        for kind in Kind::INSTRUMENTS {
            let block = |x: f32, y: f32| Rect::new(x, y, 60.0, 40.0);
            for at in [block(82.0, 142.0), block(700.0, 250.0), block(1160.0, 390.0)] {
                let panel = beside(at, lane, height(kind));
                assert!(panel.x >= lane.x && panel.right() <= lane.right() && panel.bottom() <= lane.bottom() + 0.01 && panel.y > 125.0, "{panel:?}");
                assert!(panel.right() < at.x || panel.x > at.right(), "the note is still to be seen");
                let all = cells(kind, panel);
                for (i, (act, a)) in all.iter().enumerate() {
                    let r = a.intersect(&panel.inset(8.0));
                    assert!((r.w - a.w).abs() < 0.01 && (r.h - a.h).abs() < 0.01 && a.w >= 20.0, "{act:?} {a:?} in {panel:?}");
                    for (_, b) in &all[i + 1..] {
                        let common = a.intersect(b);
                        assert!(common.w <= 0.01 || common.h <= 0.01, "{act:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_choice_makes_the_note_so() {
        for kind in Kind::INSTRUMENTS {
            for (act, _) in cells(kind, Rect::new(0.0, 0.0, W, height(kind))) {
                let mut note = Step { on: true, shift: 5, ..Step::OFF };
                apply(act, &mut note);
                match act {
                    Act::Close | Act::Switch => {}
                    Act::Shift(by) if by != 0 => assert_eq!(note.shift, (5 + by).clamp(-12, 12)),
                    _ => assert!(holds(act, kind, &note), "{kind:?} {act:?}"),
                }
            }
        }
    }
}
