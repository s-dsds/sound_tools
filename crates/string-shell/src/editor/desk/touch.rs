//! What the hand does to the pictures: their dots are pulled, their bands killed, their springs kicked, and
//! each is switched by the lamp beside its name.

use super::cast::sort;
use super::pictures::{self, Dot};
use super::Desk;
use crate::editor::rig::large::{turn, turned_back};
use crate::editor::{widgets, Ctx};
use string_engine::params::box_at;
use string_engine::rig::{names, Model};
use ui_kit::{Align, Color, Interaction, MouseCursor, Pos, Rect, Text, Ui};

/// Height of the name over a picture.
const HEAD: f32 = 26.0;
/// Width of the line at the right on which the dry sound in a box is mixed with what it makes.
const MIX: f32 = 20.0;

/// The dot in the hand: which one, and the place it is pulled to, which goes slower with Shift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulled {
    place: usize,
    which: usize,
    at: Pos,
}

pub struct Parts {
    pub lamp: Rect,
    pub name: Rect,
    /// The picture itself.
    pub view: Rect,
    /// Where it has a dry sound in it: how much of each.
    pub mix: Option<Rect>,
}

pub fn parts(rect: Rect, model: &Model, mixes: bool) -> Parts {
    let mut view = rect;
    let mut name = view.take_top(HEAD.min(0.3 * rect.h));
    // A picture that does not fill its place has its name over itself.
    let used = pictures::room(view, model);
    name.y += used.y - view.y;
    view = used;
    let lamp = name.take_left(18.0);
    // Between the pictures there is room for the rest of a long name.
    name.w += 30.0;
    let mix = mixes.then(|| {
        let mut line = view.take_right(MIX);
        line.take_bottom(24.0);
        view.take_right(8.0);
        line
    });
    Parts { lamp, name, view, mix }
}

/// The knob that mixes, if the dry sound goes through this box and nowhere past it.
pub fn mix_of(ctx: &Ctx, place: usize, model: &Model) -> Option<usize> {
    let k = model.knob("mix").filter(|_| sort(model).is_sent())?;
    let index = box_at(place, k + 1);
    if ctx.value(index) < 0.995 {
        return Some(index);
    }
    // All of it is wet. As if every cable were open: some wait to be thrown at.
    let mut rig = ctx.doc.rig;
    rig.cables.iter_mut().flatten().filter(|c| c.gain <= 0.0).for_each(|c| c.gain = 1.0);
    (!rig.around(place)).then_some(index)
}

impl Desk {
    pub(super) fn picture(&mut self, ui: &mut Ui, ctx: &mut Ctx, rect: Rect, place: usize, model: &Model) {
        let mix = mix_of(ctx, place, model);
        let at = parts(rect, model, mix.is_some());
        if let (Some(index), Some(line)) = (mix, at.mix) {
            mix_line(ui, ctx, index, line, if self.alone[place] { self.mood.drop } else { 0.0 });
        }
        let bare = pictures::bare(ui.theme);
        let mouse = ui.input.mouse;
        let it = ui.interact(Ui::id_n(Ui::id("desk-picture"), place), at.view);
        let (dots, tap, kicked) = {
            let act = self.act(ctx, &bare, place, model);
            (pictures::dots(at.view, &act), pictures::tap(at.view, &act, mouse), pictures::is_kicked(&act))
        };
        let far = |i: &usize| dots[*i].at.distance(mouse);
        let nearest = (0..dots.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        let near = nearest.filter(|i| far(i) < widgets::GRIP + 2.0);
        // Without a dot of its own the whole picture is one knob.
        let whole = pictures::first(model).filter(|_| dots.is_empty() && self.mood.hold < 0.5).map(|k| box_at(place, k + 1));
        if it.pressed {
            if let Some(knob) = tap {
                let index = box_at(place, knob + 1);
                ctx.set(index, if ctx.is_on(index) { 0.0 } else { 1.0 });
            } else if kicked && near.is_none() {
                let down = ((mouse.y - at.view.y) / at.view.h.max(1.0)).clamp(0.0, 1.0);
                self.kick(ctx, place, 0.35 + 0.65 * down);
            } else if let Some(which) = nearest {
                self.dot = Some(Pulled { place, which, at: dots[which].at });
                if it.double {
                    let back = {
                        let act = self.act(ctx, &bare, place, model);
                        turned_back(model, at.view, |to| pictures::pull(at.view, &act, which, to))
                    };
                    turn(ctx, place as u8, model, &back);
                }
            }
        }
        self.drag_dot(ui, ctx, it, at.view, place, model, dots.len());
        if let Some(index) = whole {
            ctx.pull(ui, index, it, Pos::new(0.0, -180.0));
        }
        if it.released {
            ctx.let_go();
        }

        // The picture as it is after that.
        let act = self.act(ctx, &bare, place, model);
        pictures::draw(&mut ui.p, at.view, &act);
        let dots = pictures::dots(at.view, &act);
        let words = pictures::words(&act, |k| ctx.value_text(box_at(place, k + 1)));
        let held = self.dot.filter(|dot| dot.place == place).map(|dot| dot.which);
        for (i, Dot { at, .. }) in dots.iter().enumerate() {
            widgets::handle(ui, *at, widgets::HANDLE, held == Some(i) || (held.is_none() && near == Some(i) && it.hovered));
        }
        self.head(ui, ctx, &at, place, model, &words);
        if !it.hovered && !it.held {
            return;
        }
        ui.set_cursor(if whole.is_some() { MouseCursor::NsResize } else { MouseCursor::Hand });
        match held.or(near).and_then(|i| dots.get(i)) {
            Some(dot) => {
                let name = names::box_name(&ctx.doc.rig, place).unwrap_or_default();
                ctx.say(format!("{name}  {words}  \u{b7}  {}  \u{b7}  Shift: fine  \u{b7}  Double click: as it came", dot.hint));
            }
            None if tap.is_some() => ctx.say("Click: takes this band away, or brings it back"),
            None if kicked => ctx.say("Press: kicks the springs, harder further down  \u{b7}  Pull the dot: how long they ring, and how much"),
            None if whole.is_some() => {
                if let Some(index) = whole.filter(|_| !it.held) {
                    ctx.hint_param(ui, at.view, index);
                }
            }
            None if dots.is_empty() => ctx.say("What is on the tape goes round until Hold is let go of"),
            None => ctx.say(format!("Pull anywhere here: {}", dots[0].hint)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn drag_dot(&mut self, ui: &Ui, ctx: &mut Ctx, it: Interaction, view: Rect, place: usize, model: &Model, count: usize) {
        let Some(mut dot) = self.dot.filter(|dot| dot.place == place) else { return };
        if !it.held || dot.which >= count {
            self.dot = None;
        } else if it.delta != Pos::default() {
            let fine = if ui.input.shift { 0.1 } else { 1.0 };
            dot.at = Pos::new(dot.at.x + fine * it.delta.x, dot.at.y + fine * it.delta.y);
            self.dot = Some(dot);
            let turned = pictures::pull(view, &self.act(ctx, ui.theme, place, model), dot.which, dot.at);
            turn(ctx, place as u8, model, &turned);
        }
    }

    /// A boot against the springs at a place, from the window: seen at once, whatever the engine says to it.
    pub(super) fn kick(&mut self, ctx: &Ctx, place: usize, strength: f32) {
        ctx.core.kick(place, strength);
        self.alive.kick(place);
        self.alive.boxes[place].shake = strength.clamp(0.0, 1.0);
        self.kicked = true;
    }

    /// The lamp, the name and what it is set to.
    fn head(&self, ui: &mut Ui, ctx: &mut Ctx, at: &Parts, place: usize, model: &Model, words: &str) {
        let t = ui.theme;
        let index = box_at(place, 0);
        let on = ctx.is_on(index);
        let it = ui.interact(Ui::id_n(Ui::id("desk-lamp"), place), at.lamp.inset(-3.0));
        let c = Pos::new(at.lamp.x + 6.0, at.lamp.y + 9.0);
        if on {
            widgets::glow(&mut ui.p, c, 12.0, t.accent.alpha(0.7));
        }
        ui.p.circle(c, 4.0, if on { t.accent.mix(Color::WHITE, 0.25) } else { t.control });
        ui.p.circle_stroke(c, 4.8, 1.2, if on { t.accent } else if it.hovered { t.text_dim } else { t.text_faint });
        if it.clicked {
            ctx.set(index, if on { 0.0 } else { 1.0 });
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let name = names::box_name(&ctx.doc.rig, place).unwrap_or_default();
        let style = Text::new(13.0, if on { t.text } else { t.text_faint }).bold();
        let mut row = Rect::new(at.name.x, at.name.y, at.name.w, 18.0);
        let wide = ui.p.text_width(&name, style);
        widgets::text_in(&mut ui.p, row, &name, style);
        row.take_left(wide + 10.0);
        let small = Text::new(11.0, if on { t.text_dim } else { t.text_faint });
        let words = if on { words } else { "off" };
        // All of it or nothing: half a number says something else.
        if ui.p.text_width(words, small) <= row.w {
            ui.p.text_in(row, words, small);
        }
        ctx.hover(ui, at.name, model.hint);
        ctx.hover(ui, at.lamp, if on { "Turns the box off: the sound goes past it, an echo rings out." } else { "Turns the box on." });
    }
}

/// How much of a box is what it makes, where the dry sound goes through it too: that is the rest of the line,
/// in the colour of the dry way, and dark as far as it is dropped.
fn mix_line(ui: &mut Ui, ctx: &mut Ctx, index: usize, line: Rect, dropped: f32) {
    let t = ui.theme;
    if ctx.typed_over(ui, index, line) {
        return;
    }
    let it = ui.interact(crate::editor::control::param_id(index), line.inset(-4.0));
    ctx.pull(ui, index, it, Pos::new(0.0, -line.h));
    let hot = it.hovered || it.held;
    let (x, y) = (line.center().x, line.bottom() - ctx.position(index) as f32 * line.h);
    ui.p.rrect(Rect::new(x - 1.5, line.y, 3.0, line.h), 1.5, t.control.mix(t.text, 0.40 * (1.0 - dropped)));
    ui.p.rrect(Rect::new(x - 1.5, y, 3.0, line.bottom() - y), 1.5, t.accent.alpha(0.8));
    widgets::handle(ui, Pos::new(x, y), 6.0, hot);
    ui.p.text(Pos::new(x, line.bottom() + 13.0), "Mix", Text::new(10.0, if hot { t.text } else { t.text_dim }).align(Align::Center));
    ctx.hint_param(ui, line.inset(-4.0), index);
}
