//! The chosen box in large under the canvas: its picture, which is what one drags, and its knobs. Without
//! one, what the rig is, and what the wheel and the pressure move of it.

use super::canvas::scene;
use super::chooser::{Chooser, Purpose};
use super::hand::Hand;
use super::pictures::{self, Dot};
use super::{canvas, grips, shelf, Page};
use crate::editor::{widgets, Ctx};
use string_engine::params::box_at;
use string_engine::rig::{names, Gesture, Handle, Model};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// The dot in the hand: which one, and the place it is pulled to, which goes slower with Shift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulled {
    pub place: u8,
    pub which: usize,
    pub at: Pos,
}

pub struct Parts {
    pub head: Rect,
    pub picture: Rect,
    pub knobs: Rect,
    pub side: Rect,
}

pub fn parts(card: Rect) -> Parts {
    let mut room = card.inset_xy(14.0, 10.0);
    let side = room.take_right(100.0);
    room.take_right(18.0);
    let head = room.take_top(24.0);
    room.take_top(6.0);
    let knobs = room.take_right(344.0);
    room.take_right(18.0);
    Parts { head, picture: room, knobs, side }
}

/// The place of a knob: two columns of four.
pub fn knob_cell(knobs: Rect, i: usize) -> Rect {
    knobs.column(i / 4, 2, 18.0).row(i % 4, 4, 0.0)
}

/// The button that exchanges the box.
pub fn exchange(head: Rect) -> Rect {
    Rect::new(head.right() - 126.0, head.y, 84.0, head.h)
}

impl Page {
    pub(super) fn large(&mut self, ui: &mut Ui, card: Rect, ctx: &mut Ctx) {
        let t = ui.theme;
        ui.p.rrect(card, 10.0, t.panel);
        let at = parts(card);
        self.side(ui, at.side, ctx);
        ui.p.vline(at.side.x - 10.0, card.y + 12.0, card.bottom() - 12.0, t.border.alpha(0.7));
        let main = self.main.and_then(|place| ctx.doc.rig.device(place.into()).map(|model| (place, model)));
        match main {
            Some((place, model)) => {
                self.head(ui, at.head, ctx, place, &model);
                self.picture(ui, at.picture, ctx, place, &model);
                self.knobs(ui, at.knobs, ctx, place, &model);
            }
            None => self.whole(ui, &at, ctx),
        }
    }

    fn head(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx, place: u8, model: &Model) {
        let t = ui.theme;
        let mut head = rect;
        let switch = head.take_right(32.0);
        ctx.switch(ui, box_at(place.into(), 0), Rect::new(switch.x, switch.y - 2.0, switch.w, switch.h), "");
        let other = exchange(rect);
        head = Rect::new(rect.x, rect.y, other.x - rect.x, rect.h);
        if widgets::small_button(ui, Ui::id("rig-exchange"), other, "Exchange", false) {
            self.chooser = Some(Chooser::new(Purpose::Instead { place }, Pos::new(other.x - 220.0, other.y - 200.0)));
        }
        ctx.hover(ui, other, "Puts another device in its place; knobs of the same name stay as they are.");
        head.take_right(12.0);
        let name = names::box_name(&ctx.doc.rig, place.into()).unwrap_or_default();
        let style = Text::new(14.0, t.text).bold();
        let w = (ui.p.text_width(&name, style) + 12.0).min(head.w);
        ui.p.text_in(head.take_left(w), &name, style);
        widgets::text_in(&mut ui.p, head, model.hint, Text::new(11.0, t.text_dim));
    }

    fn picture(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx, place: u8, model: &Model) {
        let t = ui.theme;
        let it = ui.interact(Ui::id("rig-picture"), rect);
        let mouse = ui.input.mouse;
        let (dots, tap) = {
            let scene = scene(ctx, t, &self.alive, place.into(), model);
            (pictures::dots(rect, &scene), pictures::tap(rect, &scene, mouse))
        };
        let nearest = |at: Pos| (0..dots.len()).min_by(|a, b| dots[*a].at.distance(at).total_cmp(&dots[*b].at.distance(at)));
        let near = nearest(mouse).filter(|i| dots[*i].at.distance(mouse) < widgets::GRIP);
        let kicks = model.wants(Gesture::Kick);
        if it.pressed {
            if let Some(knob) = tap {
                let index = box_at(place.into(), knob + 1);
                ctx.set(index, if ctx.is_on(index) { 0.0 } else { 1.0 });
            } else if kicks && near.is_none() {
                // Harder further from the hooks.
                let along = ((mouse.x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
                ctx.core.kick(place.into(), 0.5 + 0.5 * (std::f32::consts::PI * along).sin());
                self.alive.kick(place.into());
            } else if let Some(which) = nearest(mouse) {
                self.pulled = Some(Pulled { place, which, at: dots[which].at });
                if it.double {
                    self.set_back(ctx, rect, place, model, which);
                }
            }
        }
        if let Some(mut pulled) = self.pulled.filter(|p| p.place == place) {
            if !it.held || pulled.which >= dots.len() {
                self.pulled = None;
            } else if it.delta != Pos::default() {
                let fine = if ui.input.shift { 0.1 } else { 1.0 };
                pulled.at = Pos::new(pulled.at.x + fine * it.delta.x, pulled.at.y + fine * it.delta.y);
                self.pulled = Some(pulled);
                let turned = pictures::pull(rect, &scene(ctx, t, &self.alive, place.into(), model), pulled.which, pulled.at);
                self.turn(ctx, place, model, &turned);
            }
        }
        if it.released {
            ctx.let_go();
        }
        // The picture as it is after that.
        let scene = scene(ctx, t, &self.alive, place.into(), model);
        ui.p.clipped(rect, |p| pictures::large(p, rect, &scene));
        let dots = pictures::dots(rect, &scene);
        let held = self.pulled.map(|p| p.which);
        for (i, Dot { at, .. }) in dots.iter().enumerate() {
            widgets::handle(ui, *at, widgets::HANDLE - 1.0, held == Some(i) || (held.is_none() && near == Some(i) && it.hovered));
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Hand);
            let hot = held.or(near).and_then(|i| dots.get(i));
            match hot {
                Some(dot) => {
                    let text = format!("{}  \u{b7}  Shift: fine  \u{b7}  Double click: as it came", first_up(dot.hint));
                    ctx.say(text);
                    self.word_at(ui, rect, dot);
                }
                None if tap.is_some() => ctx.say("Click: takes this band away, or brings it back"),
                None if kicks => ctx.say("Click: kicks the springs  \u{b7}  The dots can be dragged"),
                None => ctx.say("Drag the dots: the picture is what the knobs beside it do"),
            }
        }
    }

    /// What a dot does, beside it.
    fn word_at(&self, ui: &mut Ui, rect: Rect, dot: &Dot) {
        let t = ui.theme;
        let style = Text::new(10.5, t.text);
        let w = ui.p.text_width(dot.hint, style) + 14.0;
        let x = if dot.at.x + 14.0 + w < rect.right() - 4.0 { dot.at.x + 14.0 } else { (dot.at.x - 14.0 - w).max(rect.x + 4.0) };
        let y = (dot.at.y - 24.0).max(rect.y + 4.0);
        let at = Rect::new(x, y, w.min(rect.w - 8.0), 18.0);
        ui.p.rrect(at, 5.0, t.panel.mix(Color::BLACK, 0.2).alpha(0.92));
        ui.p.text_in(at, dot.hint, style.align(Align::Center));
    }

    /// Turns knobs as a picture says.
    fn turn(&self, ctx: &mut Ctx, place: u8, model: &Model, turned: &[(usize, f32)]) {
        for (knob, value) in turned {
            let Some(spec) = model.knobs.get(*knob) else { continue };
            let index = box_at(place.into(), knob + 1);
            let to = f64::from(spec.to_normalized(*value)).clamp(0.0, 1.0);
            if (to - ctx.value(index)).abs() > 1e-6 {
                ctx.grab(index);
                ctx.drag(index, to);
            }
        }
    }

    /// The knobs behind a dot go back to where they were in the carton.
    fn set_back(&self, ctx: &mut Ctx, rect: Rect, place: u8, model: &Model, which: usize) {
        let theme = &ctx.look.theme;
        // Whatever a pull somewhere else would turn is what the dot is for.
        let scene = scene(ctx, theme, &self.alive, place.into(), model);
        let mut knobs: Vec<usize> = Vec::new();
        for to in [Pos::new(rect.x, rect.y), Pos::new(rect.right(), rect.bottom())] {
            knobs.extend(pictures::pull(rect, &scene, which, to).into_iter().map(|(knob, _)| knob));
        }
        knobs.dedup();
        let back: Vec<(usize, f32)> = knobs.into_iter().filter_map(|k| model.knobs.get(k).map(|spec| (k, spec.default))).collect();
        self.turn(ctx, place, model, &back);
    }

    fn knobs(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx, place: u8, model: &Model) {
        let t = ui.theme;
        // "Free" is the last in the lists of times.
        let free = model.knob("time").is_none_or(|k| ctx.value(box_at(place.into(), k + 1)) > 0.999);
        for (k, spec) in model.knobs.iter().enumerate() {
            let cell = knob_cell(rect, k);
            let index = box_at(place.into(), k + 1);
            let on = Handle::Knob { place, knob: k as u8 };
            if matches!(self.hand, Hand::Grip { .. }) && cell.contains(ui.input.mouse) {
                self.grip_on = Some(on);
            }
            if self.grip_on == Some(on) {
                ui.p.rrect(Rect::new(cell.x - 8.0, cell.y - 3.0, cell.w + 16.0, cell.h), 7.0, t.accent2.alpha(0.18));
            }
            let bar = Rect::new(cell.x, cell.y + 20.0, cell.w, 5.0);
            let marks = self.marks(ui, ctx, index, on, bar);
            // A list fills its row: some air to the word of the next.
            ctx.control(ui, index, Rect::new(cell.x, cell.y, cell.w, cell.h - 5.0), spec.name);
            if matches!(spec.key, "free" | "hz") && !free {
                // It waits until the time is not taken from the song.
                ui.p.rect(cell, t.panel.alpha(0.6));
            }
            for (at, hand) in marks {
                canvas::tag(&mut ui.p, t, at, grips::sign(ctx, hand), grips::moves_rig(ctx, hand));
            }
        }
    }

    /// Nothing is chosen: the rig as a whole.
    fn whole(&mut self, ui: &mut Ui, at: &Parts, ctx: &mut Ctx) {
        let t = ui.theme;
        let mut head = at.head;
        let name = ctx.doc.rig.name;
        let name = if name.as_str().is_empty() { "This rig" } else { name.as_str() };
        let style = Text::new(14.0, t.text).bold();
        let w = (ui.p.text_width(name, style) + 12.0).min(head.w);
        ui.p.text_in(head.take_left(w), name, style);
        widgets::text_in(&mut ui.p, head, &shelf::about(ctx), Text::new(11.0, t.text_dim));
        let room = Rect::new(at.picture.x, at.picture.y, at.knobs.right() - at.picture.x, at.picture.h);
        for hand in 0..2 {
            let column = room.column(hand, 2, 14.0);
            self.grip_row(ui, ctx, hand, Rect::new(column.x, column.y, column.w, 74.0));
        }
        let words = Rect::new(room.x, room.y + 86.0, room.w, room.h - 86.0);
        for (i, line) in [
            "Choose a box to see it here in large. Drag a device from the shelf onto a cable, or double-click the canvas for a new one.",
            "Drag from port to port for a new cable, pull its arrow up or down for the level. A cable that leads back makes a loop.",
        ]
        .into_iter()
        .enumerate()
        {
            widgets::text_in(&mut ui.p, Rect::new(words.x, words.y + 19.0 * i as f32, words.w, 16.0), line, Text::new(11.5, t.text_dim));
        }
    }
}

fn first_up(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or(String::new(), |c| c.to_uppercase().chain(all).collect())
}
