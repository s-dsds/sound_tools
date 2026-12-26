//! Four pads, each as wide as a hand: Throw, Drop, Hold and Kick. Pressed, they are on for as long as they
//! are held; a right click or the lock in the corner keeps them on. Each glows with what it does.

use super::cast::{sort, Cast, Sort};
use super::{Desk, DROP, HOLD, KICK, THROW};
use crate::editor::control::param_id;
use crate::editor::rig::alive::lit;
use crate::editor::{widgets, Ctx};
use std::f32::consts::{PI, TAU};
use string_engine::params::box_at;
use string_engine::rig::Gesture;
use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Ui};

pub const PADS: [usize; 4] = [THROW, DROP, HOLD, KICK];
const NAMES: [&str; 4] = ["Throw", "Drop", "Hold", "Kick"];
const DOES: [&str; 4] = ["all of it into the echo", "only what echoes is left", "round and round", "a boot on the springs"];
const HINTS: [&str; 4] = [
    "Throw: while it is held, everything goes into the echoes. Flick it on the last hit of a bar.",
    "Drop: while it is held, nothing new gets in and the dry sound is gone. Echoes ring on.",
    "Hold: while it is held, the echoes go round without fading and take in nothing new.",
    "Kick: a boot against every spring in the rig. A press on the springs themselves is softer further up.",
];

/// The lock in the corner of a pad.
pub fn lock(pad: Rect) -> Rect {
    Rect::new(pad.right() - 38.0, pad.y + 4.0, 34.0, 34.0)
}

/// Whether a boot does anything to a box.
pub fn has_springs(ctx: &Ctx, place: usize) -> bool {
    ctx.doc.rig.device(place).is_some_and(|m| m.wants(Gesture::Kick))
}

/// Why a pad has nothing to do here.
fn idle(ctx: &Ctx, cast: &Cast, throws: bool, pad: usize) -> Option<&'static str> {
    let rig = &ctx.doc.rig;
    let any = |is: &dyn Fn(usize) -> bool| cast.order.iter().any(|place| ctx.is_on(box_at(*place, 0)) && is(*place));
    match pad {
        0 if !throws => Some("no echo in this rig"),
        1 if !rig.cables.iter().flatten().any(|c| matches!(c.from, string_engine::rig::End::Input(0))) => Some("nothing comes in"),
        2 if !any(&|place| rig.device(place).is_some_and(|m| sort(&m) == Sort::Echo)) => Some("no echo in this rig"),
        3 if !any(&|place| has_springs(ctx, place)) => Some("no springs in this rig"),
        _ => None,
    }
}

impl Desk {
    /// How bright a pad glows with what it does, 0..=1.
    fn glows(&self, ctx: &Ctx, pad: usize) -> f32 {
        let most = |all: &mut dyn Iterator<Item = f32>| all.fold(0.0f32, f32::max);
        if !ctx.playing && pad != 3 {
            return 0.0;
        }
        match pad {
            0 => lit(most(&mut (0..self.thrown.len()).filter(|i| self.thrown[*i]).map(|i| ctx.tel.rig.cables[i]))),
            1 => lit(most(&mut ctx.tel.input.into_iter())) * (1.0 - self.mood.drop),
            2 => lit(most(&mut (0..self.rounds.len()).filter(|i| self.is_echo(ctx, *i)).map(|i| ctx.tel.rig.boxes[i].output))),
            _ => most(&mut (0..self.rounds.len()).filter(|i| has_springs(ctx, *i)).map(|i| self.alive.boxes[i].shake)),
        }
    }

    /// Whether a box of a kind is there, and on.
    fn is_on(&self, ctx: &Ctx, is: &dyn Fn(Sort) -> bool) -> bool {
        (0..self.rounds.len()).any(|i| ctx.is_on(box_at(i, 0)) && ctx.doc.rig.device(i).is_some_and(|m| is(sort(&m))))
    }

    /// What is left when the dry sound goes: that depends on what is in the rig.
    fn drops(&self, ctx: &Ctx) -> (&'static str, &'static str) {
        if self.is_on(ctx, &|sort| sort == Sort::Echo) {
            (DOES[1], HINTS[1])
        } else if self.is_on(ctx, &Sort::is_sent) {
            ("only what rings is left", "Drop: while it is held, nothing new gets in and the dry sound is gone. What rings rings out.")
        } else {
            // Without an echo or a room there is nothing to hear any more.
            ("silence", "Drop: while it is held, nothing gets through. There is no echo and no room in this rig that would ring on.")
        }
    }

    fn is_echo(&self, ctx: &Ctx, place: usize) -> bool {
        ctx.doc.rig.device(place).is_some_and(|m| sort(&m) == Sort::Echo)
    }

    pub(super) fn pads(&mut self, ui: &mut Ui, ctx: &mut Ctx, pads: &[Rect; 4], cast: &Cast) {
        for (pad, rect) in pads.iter().copied().enumerate() {
            let index = PADS[pad];
            let idle = idle(ctx, cast, self.throws(), pad);
            let locks = index != KICK;
            let (does, hint) = if index == DROP { self.drops(ctx) } else { (DOES[pad], HINTS[pad]) };
            // The lock lies on the pad: it is asked first.
            let small = lock(rect);
            let latch = if locks { ui.interact(Ui::id_n(Ui::id("desk-lock"), pad), small) } else { Default::default() };
            let it = ui.interact(param_id(index), rect);
            if latch.clicked || (locks && it.right_pressed) {
                let on = ctx.is_on(index) && ctx.momentary != Some(index);
                ctx.set(index, if on { 0.0 } else { 1.0 });
            } else if it.pressed && ctx.is_on(index) {
                // It was kept on: a press lets go of it.
                ctx.set(index, 0.0);
            } else if it.pressed {
                ctx.grab(index);
                ctx.drag(index, 1.0);
                ctx.momentary = Some(index);
            }
            if it.released && ctx.momentary == Some(index) {
                ctx.release_momentary();
            }
            if it.hovered || latch.hovered {
                ui.set_cursor(MouseCursor::Hand);
                let keep = if locks { "  \u{b7}  Right click, or the lock: stays on" } else { "" };
                match idle {
                    Some(why) => ctx.say(format!("{}: {why}", NAMES[pad])),
                    None => ctx.say(format!("{hint}{keep}")),
                }
            }
            let on = ctx.is_on(index);
            let kept = on && ctx.momentary != Some(index);
            let look = Look { on, kept, idle, does, light: self.glows(ctx, pad), hot: it.hovered, turn: self.turn(ctx) };
            face(ui, rect, pad, &look);
            if locks && (kept || idle.is_none()) {
                lock_sign(ui, small, kept, on && index != DROP, latch.hovered);
            }
        }
    }

    /// How far the tape of the first echo is on its round.
    fn turn(&self, ctx: &Ctx) -> f32 {
        let first = (0..self.rounds.len()).find(|i| self.is_echo(ctx, *i));
        first.map_or(0.0, |i| self.alive.boxes[i].turn)
    }
}

struct Look {
    on: bool,
    kept: bool,
    idle: Option<&'static str>,
    does: &'static str,
    light: f32,
    hot: bool,
    turn: f32,
}

fn face(ui: &mut Ui, rect: Rect, pad: usize, look: &Look) {
    let t = ui.theme;
    let live = look.idle.is_none();
    let light = if live { look.light.clamp(0.0, 1.0) } else { 0.0 };
    // Drop is dark while it is on, the others are lit.
    let dark = pad == 1 && look.on;
    let ground = if look.on && !dark {
        t.accent
    } else if dark {
        t.bg.mix(Color::BLACK, 0.4)
    } else if look.hot && live {
        t.control_hover
    } else {
        t.panel
    };
    if look.on && live && !dark {
        ui.p.rrect(rect.inset(-3.0), 17.0, t.accent.alpha(0.18 + 0.25 * light));
    }
    ui.p.rrect(rect, 14.0, ground);
    if !look.on && live {
        // What there is to throw, to drop, to hold, shines up from below.
        ui.p.rrect_gradient(rect, 14.0, t.accent.alpha(0.0), t.accent.alpha(0.05 + 0.32 * light));
    }
    let edge = if look.on { t.accent } else if live { t.accent.alpha(0.22 + 0.5 * light) } else { t.border };
    ui.p.rrect_stroke(rect.inset(0.75), 13.5, if look.on { 2.0 } else { 1.4 }, edge);
    let (ink, soft) = if look.on && !dark {
        (t.bg, t.bg.alpha(0.75))
    } else if live {
        (t.text, t.text_dim)
    } else {
        (t.text_faint, t.text_faint)
    };
    let c = Pos::new(rect.center().x, rect.y + 0.40 * rect.h);
    let sign = if look.on && !dark { t.bg } else if live { t.accent } else { t.text_faint.alpha(0.6) };
    [throw_sign, drop_sign, hold_sign, kick_sign][pad](&mut ui.p, c, sign, look);
    let mut words = Rect::new(rect.x + 10.0, rect.bottom() - 50.0, rect.w - 20.0, 40.0);
    ui.p.text_in(words.take_top(22.0), NAMES[pad], Text::new(18.0, ink).bold().align(Align::Center));
    let small = look.idle.unwrap_or(if look.kept { "stays on: press to let go" } else { look.does });
    widgets::text_in(&mut ui.p, words, small, Text::new(11.0, soft).align(Align::Center));
}

/// Bars that fall as repeats do.
fn throw_sign(p: &mut Painter, c: Pos, ink: Color, look: &Look) {
    for i in 0..6 {
        let h = 50.0 * 0.70f32.powi(i) * (0.86 + 0.14 * look.light);
        p.rrect(Rect::new(c.x - 45.0 + 16.0 * i as f32, c.y + 25.0 - h, 9.0, h), 3.0, ink.alpha(1.0 - 0.13 * i as f32));
    }
}

/// A light with rings around it: dropped, only the rings are left.
fn drop_sign(p: &mut Painter, c: Pos, ink: Color, look: &Look) {
    if look.on {
        p.circle_stroke(c, 10.0, 1.6, ink.alpha(0.45));
    } else {
        p.circle(c, 10.0 + 2.0 * look.light, ink);
    }
    for (i, r) in [19.0, 27.0].into_iter().enumerate() {
        p.circle_stroke(c, r, 2.4, ink.alpha([0.6, 0.3][i] + if look.on { 0.25 } else { 0.0 }));
    }
}

/// A circle that something goes round on.
fn hold_sign(p: &mut Painter, c: Pos, ink: Color, look: &Look) {
    p.circle_stroke(c, 24.0, 3.0, ink.alpha(if look.on { 1.0 } else { 0.75 }));
    let angle = TAU * look.turn - 0.5 * PI;
    let at = Pos::new(c.x + 24.0 * angle.cos(), c.y + 24.0 * angle.sin());
    p.circle(at, 6.5, ink);
    p.circle(c, 3.0, ink.alpha(0.6));
}

/// A spring with a dent in it.
fn kick_sign(p: &mut Painter, c: Pos, ink: Color, look: &Look) {
    let shake = if look.idle.is_some() { 0.0 } else { look.light };
    let count = 9 * 12;
    let points: Vec<Pos> = (0..=count)
        .map(|i| {
            let along = i as f32 / count as f32;
            let (sin, cos) = (TAU * i as f32 / 12.0).sin_cos();
            let dent = 15.0 * shake * (PI * along).sin() * (TAU * 1.5 * along + 9.0 * shake).sin();
            Pos::new(c.x - 48.0 + 96.0 * along - 5.0 * cos, c.y + dent - 13.0 * sin)
        })
        .collect();
    p.polyline(&points, 2.4, ink);
}

/// A small lock: closed while the pad stays on. `bright`: it lies on a pad that is lit.
fn lock_sign(ui: &mut Ui, rect: Rect, kept: bool, bright: bool, hot: bool) {
    let t = ui.theme;
    let c = rect.center();
    let ink = match (bright, kept) {
        (true, _) => t.bg.alpha(if kept || hot { 1.0 } else { 0.5 }),
        (false, true) => t.accent,
        (false, false) if hot => t.text,
        _ => t.text_faint,
    };
    ui.p.rrect(Rect::new(c.x - 6.0, c.y - 1.0, 12.0, 9.0), 2.0, ink);
    let up = if kept { 0.0 } else { 3.0 };
    ui.p.arc(Pos::new(c.x, c.y - 2.0 - up), 4.0, PI, TAU, 1.8, ink);
    ui.p.vline(c.x - 4.0, c.y - 2.0 - up, c.y - 1.0, ink);
    if kept {
        ui.p.vline(c.x + 4.0, c.y - 2.0, c.y - 1.0, ink);
    }
}
