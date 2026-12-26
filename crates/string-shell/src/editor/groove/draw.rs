//! The stage in one frame: what stands still as one picture, and over it what moves or is under the
//! pointer.

use super::hand::{between, Aim, Grip};
use super::rows::{self, Row, Shares};
use super::stage::{self, Cells, Skin};
use super::{edit, lines, Brush, Drag, Page, Parts, Tool};
use crate::editor::Ctx;
use string_engine::patch::{Grid, Groove, Step, STEPS};
use string_engine::player::chords;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// How much of the way the rows go in a second to their new height.
const GLIDE: f32 = 9.0;
/// Around the steps, still part of the picture: the light around a line, what rings over.
const AROUND: f32 = 4.0;

/// Where the pattern is, gliding from step to step between two reports of the engine.
#[derive(Default)]
pub struct Head {
    at: Option<f32>,
}

impl Head {
    pub fn follow(&mut self, slot: usize, ctx: &Ctx) {
        let now = ctx.step_now().filter(|(playing, _)| *playing == slot).map(|(_, step)| step as f32);
        let by = now.map_or(0.0, |_| f64::from(ctx.dt) / super::step_seconds(ctx.doc.grooves[slot].grid, ctx));
        self.at = now.map(|step| glided(self.at, step, by as f32));
    }
}

/// Goes on `by` steps, but never out of the step the engine says it is at.
fn glided(at: Option<f32>, step: f32, by: f32) -> f32 {
    match at {
        Some(at) if at < step + 1.0 => (at + by).clamp(step, step + 0.98),
        _ => step,
    }
}

/// A fingerprint of everything in a picture.
pub fn print(all: impl IntoIterator<Item = u64>) -> u64 {
    all.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, v| (h ^ v).wrapping_mul(0x0100_0000_01b3).rotate_left(23))
}

pub fn print_groove(groove: &Groove) -> u64 {
    let step = |s: &Step| {
        let small = [s.on as u8, s.style, s.degree as u8, s.part as u8, s.stroke as u8, s.shift as u8, 0, 0];
        [u64::from_le_bytes(small), u64::from(s.velocity.to_bits()) << 32 | u64::from(s.length.to_bits()), u64::from(s.wah.to_bits())]
    };
    print(groove.active().iter().flat_map(step).chain([groove.grid as u64, groove.len.into()]))
}

impl Page {
    pub(super) fn stage(&mut self, ui: &mut Ui, at: &Parts, ctx: &mut Ctx) {
        if self.tool == Tool::Foot && !super::has_wah(ctx) {
            self.tool = Tool::Notes;
        }
        let shares = self.shares(ui, at.lane, ctx);
        let cells = |ctx: &Ctx, slot: usize| Cells::new(at.lane, ctx.kind, ctx.doc.grooves[slot].active().len(), shares);
        let before = cells(ctx, self.slot);
        self.ruler_hand(ui, &before, at.ruler, ctx);
        let mut it = ui.interact(Ui::id("lane"), at.lane);
        if self.menu_covers(ui.input.mouse) {
            (it.hovered, it.right_pressed) = (false, false);
        }
        let aim = match self.tool {
            Tool::Notes => self.hand(ui, &before, it, ctx),
            Tool::Force | Tool::Foot => {
                self.line_hand(ui, &before, it, ctx);
                None
            }
        };
        // What was changed is to be seen at once.
        let doc = ctx.doc.clone();
        let groove = &doc.grooves[self.slot];
        self.chosen = self.chosen.there(groove);
        let cells = cells(ctx, self.slot);
        let live = ctx.grooves_on() || groove.is_empty();
        let back = match self.tool {
            Tool::Notes => if live { 0.0 } else { 0.5 },
            Tool::Force => 0.75,
            Tool::Foot => 0.65,
        };
        let skin = Skin { look: ctx.look, back, usual: stage::usual(ctx.kind, groove), lit: 0.0 };
        self.picture(ui, at, &cells, groove, &skin, ctx);
        self.playing(ui, at, &cells, groove, &skin, ctx);
        // The pointer brings a block of its own, and the line at the bottom says the same.
        if groove.is_empty() && self.tool == Tool::Notes && self.drag.is_none() && !at.lane.contains(ui.input.mouse) {
            let text = "Click to put a note. Drag right to make it longer, up to make it harder.";
            let y = at.lane.y + 0.36 * at.lane.h;
            ui.p.text(Pos::new(at.lane.center().x, y), text, Text::new(13.0, ui.theme.text_dim).align(Align::Center));
        }
        match self.tool {
            Tool::Notes => {
                self.marks(ui, &cells, groove, &skin, aim, ctx);
                if let Some(aim) = aim.filter(|_| self.menu.is_none()) {
                    self.say_aim(ui, &cells, groove, aim, ctx);
                }
            }
            Tool::Force | Tool::Foot => self.line_marks(ui, &cells, groove, it, ctx),
        }
    }

    /// The heights of the rows. They change when the pointer is not among them, or for another pattern:
    /// nothing moves away under the hand.
    fn shares(&mut self, ui: &mut Ui, lane: Rect, ctx: &Ctx) -> Shares {
        let groove = &ctx.doc.grooves[self.slot];
        let away = !lane.contains(ui.input.mouse) && self.drag.is_none() && self.menu.is_none();
        let goal = match self.goal {
            Some((slot, goal)) if slot == self.slot && !away => goal,
            _ => Shares::of(ctx.kind, groove, if let Some(Brush::Style(style)) = self.brush { Some(style) } else { None }),
        };
        self.goal = Some((self.slot, goal));
        let mut now = self.shares.unwrap_or(goal);
        if ctx.hold {
            now = goal;
        } else if now.glide(&goal, 1.0 - (-GLIDE * ui.input.dt.clamp(0.0, 0.1)).exp()) {
            ui.request_redraw();
        }
        self.shares = Some(now);
        now
    }

    /// All that stands still, with the names of the rows and the beats.
    fn picture(&self, ui: &mut Ui, at: &Parts, cells: &Cells, groove: &Groove, skin: &Skin, ctx: &Ctx) {
        let whole = Rect::new(at.names.x, at.ruler.y, at.lane.right() + AROUND - at.names.x, at.lane.bottom() + 2.0 - at.ruler.y);
        let kind = ctx.kind;
        let foot = self.foot_shows(ctx) || self.tool == Tool::Foot;
        // The names of the notes, of the chord that is held.
        let chord = if ctx.playing && !kind.is_guitar() { rows::chord(ctx.tel.chord()) } else { None };
        let spelled = chord.map_or(0, |_| print(ctx.tel.chord().bytes().map(u64::from)));
        let row = |i: usize| cells.row(i).y.to_bits();
        let tag = print(
            [print_groove(groove), skin.back.to_bits().into(), self.tool as u64, foot.into(), spelled, skin.usual.into()]
                .into_iter().chain((0..rows::rows(kind).len()).map(|i| u64::from(row(i)))),
        );
        let t = ui.theme;
        ui.p.still("groove-stage", whole, tag, |p| {
            p.rect(whole, t.bg);
            ruler(p, at.ruler, cells, groove.grid, skin);
            if self.tool == Tool::Notes {
                for (i, name) in rows::rows(kind).iter().enumerate() {
                    let row = cells.row(i);
                    let y = row.center().y;
                    let used = groove.active().iter().any(|s| s.on && rows::place_of(kind, s).row == i);
                    let style = Text::new(10.5, if used { t.text } else { t.text_dim }).align(Align::Right);
                    p.text(Pos::new(at.names.right() - 10.0, y), name.name(), style);
                    if let (Row::Of(degree), Some(chord)) = (name, chord) {
                        let note = (i16::from(chord.root) + i16::from(chord.degree(*degree))).rem_euclid(12) as u8;
                        if *degree != string_engine::patch::Degree::Walk {
                            p.text(Pos::new(at.names.x, y), chords::note_name(note), Text::new(10.0, t.accent.alpha(0.85)).bold());
                        }
                    }
                }
            }
            stage::picture(p, cells, groove, skin);
            match self.tool {
                Tool::Notes if foot => lines::foot(p, cells, groove, t.accent2, false),
                Tool::Foot => lines::foot(p, cells, groove, t.accent2, true),
                Tool::Force => lines::force(p, cells, groove, t),
                Tool::Notes => {}
            }
        });
        if self.tool != Tool::Notes {
            let words = if self.tool == Tool::Foot { ["open", "closed"] } else { ["hard", "soft"] };
            for (word, level) in words.into_iter().zip([1.0, 0.0]) {
                let at = Pos::new(at.names.right() - 10.0, cells.level_y(level));
                ui.p.text(at, word, Text::new(10.5, t.text).align(Align::Right));
            }
        }
    }

    /// The note that sounds, and the line that glides over all.
    fn playing(&self, ui: &mut Ui, at: &Parts, cells: &Cells, groove: &Groove, skin: &Skin, ctx: &Ctx) {
        let Some(head) = self.head.at.filter(|_| cells.len <= STEPS) else { return };
        let t = ui.theme;
        let step = (head as usize).min(cells.len - 1);
        let lit = (0..=step).rev().find(|i| groove.steps[*i].on).filter(|i| edit::sounds_for(groove, *i) > (step - i) as f32);
        if let Some(i) = lit.filter(|_| self.tool == Tool::Notes) {
            // Bright when it is struck, then paler, in a few steps: each is drawn once.
            let lit = (0.6 * (-0.7 * (head - i as f32)).exp()).max(0.15);
            let skin = Skin { back: 0.0, lit: (lit * 16.0).round() / 16.0, ..*skin };
            let block = cells.note(groove, i);
            ui.p.rrect(block.inset(-2.5), 6.0, t.accent.alpha(0.3));
            stage::note(&mut ui.p, block, &groove.steps[i], stage::stroke(ctx.kind, groove, i), cells.width(), &skin);
        }
        let x = cells.x(head.min(cells.len as f32)).round();
        let tall = Rect::new(x - 1.0, at.ruler.y + 2.0, 2.0, at.lane.bottom() - at.ruler.y - 2.0);
        ui.p.rect(Rect::new(x - 4.0, tall.y, 8.0, tall.h), t.text.alpha(0.08));
        ui.p.rect(tall, t.text.alpha(0.92));
        if self.tool == Tool::Foot || self.foot_shows(ctx) {
            // Where the foot is, on its way after the line.
            ui.p.circle(Pos::new(x, cells.level_y(ctx.tel.wah)), 4.5, t.accent2);
        }
    }

    /// What is chosen, what is under the pointer, and what it would do there.
    fn marks(&self, ui: &mut Ui, cells: &Cells, groove: &Groove, skin: &Skin, aim: Option<Aim>, ctx: &Ctx) {
        let t = ui.theme;
        for i in self.chosen.each() {
            ui.p.rrect_stroke(cells.note(groove, i).inset(-2.0), 5.0, 1.5, t.text);
        }
        if let Some(Drag::Band { from, .. }) = self.drag {
            let band = between(from, ui.input.mouse).intersect(&cells.area);
            ui.p.rect(band, t.text.alpha(0.07));
            ui.p.rrect_stroke(band, 0.0, 1.0, t.text.alpha(0.6));
        }
        if let Some(open) = &self.menu {
            // The cell or the note the open menu is for.
            let i = open.step.min(cells.len - 1);
            let block = if groove.steps[i].on { cells.note(groove, i) } else { cells.block(i, &open.note, 1.0) };
            ui.p.rrect_stroke(block.inset(-2.0), 5.0, 1.5, t.accent2);
            return;
        }
        let Some(aim) = aim else { return };
        let erases = self.erases(ui);
        match (self.drag, aim) {
            (Some(Drag::Force(i)), _) | (None, Aim::Note(i, Grip::Force)) if !erases => {
                let b = cells.note(groove, i);
                ui.p.rrect(Rect::new(b.x, b.y - 1.5, b.w, 3.5), 1.7, Color::WHITE);
            }
            (Some(Drag::Length(i)), _) | (None, Aim::Note(i, Grip::End)) if !erases => {
                let b = cells.note(groove, i);
                ui.p.rrect(Rect::new(b.right() - 2.5, b.y, 3.5, b.h), 1.7, Color::WHITE);
            }
            (None, Aim::Note(i, _)) => {
                let color = if erases { t.danger } else { t.text.alpha(0.75) };
                ui.p.rrect_stroke(cells.note(groove, i).inset(-1.0), 4.0, 1.5, color);
            }
            (None, Aim::Cell(i, place) | Aim::Line(i, place)) if !erases && !ui.input.shift => {
                // The note a click would put, as it would be.
                let note = self.next_note(groove, i, place, ctx);
                let mut there = *groove;
                edit::put(&mut there, i, note);
                let block = cells.note(&there, i);
                let color = stage::tone(skin.look, note.style);
                ui.p.rrect(block, 4.0, color.alpha(0.28));
                ui.p.rrect_stroke(block, 4.0, 1.2, color.alpha(0.9));
                if groove.steps[i].on {
                    // The one of this step goes there.
                    let from = cells.note(groove, i).center();
                    ui.p.line(from, block.center(), 1.5, color.alpha(0.8));
                }
                let row = cells.row(rows::place_of(ctx.kind, &note).row);
                ui.p.rect(Rect::new(cells.area.x - 6.0, row.y, 2.0, row.h), color);
            }
            _ => {}
        }
        if let (None, Aim::Line(..)) = (self.drag, aim) {
            let x = ui.input.mouse.x.clamp(cells.area.x, cells.area.right());
            ui.p.circle(Pos::new(x, cells.foot_y(groove, x)), 5.0, t.accent2);
        }
    }
}

/// The beats by number, and a sign for what lies between two of them.
fn ruler(p: &mut ui_kit::Painter, rect: Rect, cells: &Cells, grid: Grid, skin: &Skin) {
    let t = &skin.look.theme;
    let beat = edit::beat(grid);
    let bars = cells.len > 4 * beat;
    for i in 0..cells.len {
        let x = cells.x(i as f32);
        let y = rect.center().y;
        if i % beat == 0 {
            let n = i / beat;
            let first = n % 4 == 0;
            let style = Text::new(11.0, if first { t.text } else { t.text_dim });
            p.text(Pos::new(x + 3.0, y), &(n % 4 + 1).to_string(), if first { style.bold() } else { style });
            if first && bars {
                p.text(Pos::new(x + 13.0, y), &format!("bar {}", n / 4 + 1), Text::new(10.0, t.text_dim));
            }
        } else if beat % 2 == 0 && i % beat == beat / 2 {
            p.text(Pos::new(x + 3.0, y), "+", Text::new(11.0, t.text_dim));
        } else {
            p.circle(Pos::new(x + 6.0, y), 1.2, t.text_dim.alpha(0.6));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_glides_but_stays_in_the_step_that_plays() {
        assert_eq!(glided(None, 3.0, 0.5), 3.0);
        assert!((glided(Some(3.0), 3.0, 0.25) - 3.25).abs() < 1e-6);
        assert!((glided(Some(3.9), 3.0, 0.5) - 3.98).abs() < 1e-6, "the engine is late");
        assert_eq!(glided(Some(3.5), 4.0, 0.1), 4.0, "the engine is early");
        assert_eq!(glided(Some(15.9), 0.0, 0.2), 0.0, "round the end");
    }

    #[test]
    fn a_picture_is_drawn_again_when_anything_in_it_changes() {
        let mut g = Groove::empty();
        let mut seen = vec![print_groove(&g)];
        let changes: [fn(&mut Groove); 8] = [
            |g| g.steps[3].on = true, |g| g.steps[3].velocity = 0.3, |g| g.steps[3].length = 2.0, |g| g.steps[3].wah = 0.7,
            |g| g.steps[3].shift = -1, |g| g.steps[3].style = 4, |g| g.len = 17, |g| g.grid = Grid::Eighth,
        ];
        for change in changes {
            change(&mut g);
            seen.push(print_groove(&g));
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 9);
    }
}
