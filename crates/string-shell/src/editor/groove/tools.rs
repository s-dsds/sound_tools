//! What the pointer draws: notes, their force, or the foot's line; and the brushes, one for each way of
//! playing a note.

use super::{has_wah, lines, signs, stage, Brush, Page, Tool};
use crate::editor::{widgets, Ctx};
use string_engine::kind::STYLES;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const MODES: [&str; 3] = ["Notes", "Force", "Foot"];
/// Width of one mode, and what is free after them.
const MODE: f32 = 50.0;
const APART: f32 = 14.0;
/// Between two brushes.
const NEAR: f32 = 4.0;

/// The switch between the modes.
pub fn modes(bar: Rect, foot: bool) -> Rect {
    Rect { w: MODE * if foot { 3.0 } else { 2.0 }, ..bar }
}

/// A brush; the last one, after the styles, is the eraser.
pub fn brush(bar: Rect, foot: bool, i: usize) -> Rect {
    let mut rest = bar;
    rest.take_left(modes(bar, foot).w + APART);
    rest.column(i, STYLES + 1, NEAR)
}

impl Page {
    pub(super) fn tool_bar(&mut self, ui: &mut Ui, bar: Rect, ctx: &mut Ctx) {
        let foot = has_wah(ctx);
        let switch = modes(bar, foot);
        let labels = &MODES[..if foot { 3 } else { 2 }];
        if let Some(i) = widgets::segments(ui, Ui::id("groove-mode"), switch, labels, Some(self.tool as usize), true) {
            self.tool = [Tool::Notes, Tool::Force, Tool::Foot][i];
            self.menu = None;
        }
        let hints = [
            "Notes: put them, move them, make them longer.",
            "Force: draw along the pattern how hard the notes are.",
            if ctx.value(lines::MOTION) == lines::BY_GROOVE { "Foot: draw where the foot goes on the wah." } else {
                "Foot: draw where the foot goes on the wah. The first stroke makes the foot follow the line."
            },
        ];
        for (i, hint) in hints.iter().enumerate().take(labels.len()) {
            ctx.hover(ui, switch.column(i, labels.len(), 0.0), hint);
        }
        let doc = ctx.doc.clone();
        let mut there = [false; STYLES];
        for step in doc.grooves[self.slot].active().iter().filter(|s| s.on) {
            there[usize::from(step.style).min(STYLES - 1)] = true;
        }
        for (i, there) in there.into_iter().chain([true]).enumerate() {
            self.brush_button(ui, brush(bar, foot, i), i, there, ctx);
        }
    }

    fn brush_button(&mut self, ui: &mut Ui, rect: Rect, i: usize, there: bool, ctx: &mut Ctx) {
        let t = ui.theme;
        let style = ctx.kind.styles().get(i);
        let this = if style.is_some() { Brush::Style(i as u8) } else { Brush::Eraser };
        let on = self.brush == Some(this) && self.tool == Tool::Notes;
        let it = ui.interact(Ui::id_n(Ui::id("groove-brush"), i), rect);
        if it.clicked {
            self.brush = (!on).then_some(this);
            self.tool = Tool::Notes;
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let ground = if on { t.accent } else if it.hovered { t.control } else { t.panel };
        ui.p.rrect(rect, t.radius - 2.0, ground);
        let color = match style {
            _ if on => ctx.look.ink,
            Some(_) => stage::tone(ctx.look, i as u8),
            None => t.text_dim,
        };
        let color = if there || on || it.hovered { color } else { color.mix(t.panel, 0.35) };
        let ink = if on { ctx.look.ink } else if there || it.hovered { t.text } else { t.text_dim };
        let word = style.map_or("Erase", |s| s.name);
        let text = Text { bold: on, ..Text::new(11.0, ink) }.align(Align::Left);
        // The sign and the word in the middle, together.
        let w = ui.p.text_width(word, text).min(rect.w - 25.0);
        let x = rect.center().x - 0.5 * (w + 17.0);
        let c = Pos::new(x + 6.0, rect.center().y);
        match style {
            Some(_) => signs::style(&mut ui.p, ctx.kind, i as u8, c, 5.5, color),
            None => signs::eraser(&mut ui.p, c, 5.5, color),
        }
        widgets::text_in(&mut ui.p, Rect::new(x + 17.0, rect.y, rect.right() - x - 19.0, rect.h), word, text);
        let hint = match style {
            Some(s) if on => format!("{}: click or drag to draw with it. Escape, or a click here, puts it down.", s.name),
            Some(s) => format!("{}  \u{b7}  {}  Click to draw with it.", s.name, s.hint),
            None => "Takes notes out: click them, or drag over them. Alt does the same for a moment.".to_owned(),
        };
        ctx.hover(ui, rect, &hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_brushes_fill_the_bar_side_by_side() {
        let bar = Rect::new(20.0, 96.0, 1200.0, 24.0);
        for foot in [false, true] {
            let mut right = modes(bar, foot).right();
            for i in 0..=STYLES {
                let b = brush(bar, foot, i);
                assert!(b.x > right && b.w > 70.0, "{foot} {i}");
                right = b.right();
            }
            assert!((right - bar.right()).abs() < 0.01);
        }
    }
}
