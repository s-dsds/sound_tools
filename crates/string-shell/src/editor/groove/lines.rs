//! What is drawn as one line over all notes: where the foot goes, and how hard the notes are.

use super::stage::Cells;
use super::{edit, has_wah, Drag, Page, Tool};
use crate::editor::{widgets, Ctx};
use string_engine::params::{foot, FOOT};
use string_engine::patch::Groove;
use ui_kit::{Color, Interaction, MouseCursor, Painter, Pos, Theme, Ui};

pub const MOTION: usize = FOOT.at(foot::MOTION);
/// The foot's motion that follows the pattern.
pub const BY_GROOVE: f64 = 4.0;

/// The foot's line; bright, with a point on every step, while it is what one draws.
pub fn foot(p: &mut Painter, cells: &Cells, groove: &Groove, color: Color, drawn: bool) {
    let line = cells.foot(groove);
    if !drawn {
        p.polyline(&line, 4.5, color.alpha(0.07));
        p.polyline(&line, 1.6, color.alpha(0.45));
        return;
    }
    widgets::curve(p, &line, cells.area.bottom(), color);
    for (i, step) in groove.active().iter().enumerate() {
        p.circle(Pos::new(cells.x(i as f32 + 0.5), cells.level_y(step.wah)), 3.2, color);
    }
}

/// How hard the notes are, side by side: a stem on each.
pub fn force(p: &mut Painter, cells: &Cells, groove: &Groove, t: &Theme) {
    let w = (cells.width() - 5.0).clamp(4.0, 26.0);
    for (i, step) in groove.active().iter().enumerate().filter(|(_, s)| s.on) {
        let (x, y) = (cells.x(i as f32) + 2.0, cells.level_y(step.velocity));
        let floor = cells.level_y(0.0);
        p.rrect_gradient(ui_kit::Rect::new(x, y, w, (floor - y).max(2.0)), 3.0, t.accent.alpha(0.8), t.accent.alpha(0.12));
        p.rrect(ui_kit::Rect::new(x, y - 1.5, w, 3.0), 1.5, t.accent.mix(Color::WHITE, 0.35));
    }
}

impl Page {
    /// Whether the foot follows this line now, so that it is to be seen among the notes.
    pub(super) fn foot_shows(&self, ctx: &Ctx) -> bool {
        ctx.value(MOTION) == BY_GROOVE && has_wah(ctx)
    }

    /// One frame of the pointer while a line is drawn.
    pub(super) fn line_hand(&mut self, ui: &mut Ui, cells: &Cells, it: Interaction, ctx: &mut Ctx) {
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Crosshair);
        }
        let mouse = ui.input.mouse;
        if it.pressed {
            ctx.begin_gesture();
            self.before = Some(Box::new(ctx.doc.grooves[self.slot]));
            let i = cells.step_at(mouse.x);
            if self.tool == Tool::Foot {
                self.draw_foot(cells, i, mouse, ctx);
            } else {
                self.draw_level(cells, i, mouse, ctx);
            }
        }
        let Some(drag) = self.drag else { return };
        if it.held && !it.pressed {
            self.pull(ui, cells, drag, it, ctx);
        }
        if it.released {
            self.let_go(ui, drag, it, ctx);
        }
    }

    /// Takes the foot's line to the pointer. It is meant to be heard: the foot follows it from now on.
    pub(super) fn draw_foot(&mut self, cells: &Cells, last: usize, mouse: Pos, ctx: &mut Ctx) {
        if ctx.value(MOTION) != BY_GROOVE {
            ctx.set(MOTION, BY_GROOVE);
            ctx.notify("The foot follows this line now", false);
        }
        let i = cells.step_at(mouse.x);
        let level = cells.level_at(mouse.y);
        self.change(ctx, |g| edit::draw_wah(g, last, i, level));
        self.drag = Some(Drag::Foot { last: i });
    }

    /// Gives the notes passed the force of the height the pointer is at.
    pub(super) fn draw_level(&mut self, cells: &Cells, last: usize, mouse: Pos, ctx: &mut Ctx) {
        let i = cells.step_at(mouse.x);
        let level = cells.level_at(mouse.y);
        // The step it came from has its force already.
        let from = if i > last { last + 1 } else if i < last { last - 1 } else { i };
        self.change(ctx, |g| edit::level(g, from, i, level));
        self.drag = Some(Drag::Level { last: i });
    }

    /// Where the pointer would draw, and that in words.
    pub(super) fn line_marks(&self, ui: &mut Ui, cells: &Cells, groove: &Groove, it: Interaction, ctx: &mut Ctx) {
        if !it.hovered && !it.held {
            return;
        }
        let mouse = ui.input.mouse;
        let i = cells.step_at(mouse.x);
        let (step, t) = (&groove.steps[i], ui.theme);
        let x = cells.x(i as f32 + 0.5);
        if self.tool == Tool::Foot {
            let y = cells.level_y(if it.held { step.wah } else { cells.level_at(mouse.y) });
            ui.p.circle(Pos::new(x, y), 9.0, t.accent2.alpha(0.25));
            ui.p.circle_stroke(Pos::new(x, y), 5.0, 1.8, t.text);
            ctx.say(format!(
                "Step {}  \u{b7}  Pedal {:.0} %  \u{b7}  Drag along to draw where the foot goes, up is open", i + 1, step.wah * 100.0,
            ));
            return;
        }
        let y = cells.level_y(cells.level_at(mouse.y));
        ui.p.hline(cells.x(i as f32), cells.x(i as f32 + 1.0), y, t.text);
        ctx.say(if step.on {
            format!("Step {}  \u{b7}  Force {:.0} %  \u{b7}  Drag along to draw how hard the notes are", i + 1, step.velocity * 100.0)
        } else {
            format!("Step {}  \u{b7}  No note here  \u{b7}  Drag along to draw how hard the notes are", i + 1)
        });
    }
}
