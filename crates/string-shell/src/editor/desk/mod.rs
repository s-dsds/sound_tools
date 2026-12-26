//! The Desk page of the effect: an instrument to play a mix on.
//!
//! The sound goes from left to right over a dark stage, and is light. [`cast`] says who stands there, [`ways`]
//! draws the beams between them and lets one pull their ends, [`pictures`] are the boxes themselves: what they
//! do is seen, and taken hold of where it is seen ([`touch`]). [`ends`] is what comes in and what goes out,
//! [`pads`] and [`hands`] are under the stage, to play on. [`past`] remembers the last seconds, so that light
//! can be as late as the sound.
//!
//! Nothing here is only here: the rig is the one of the Rig page, and everything but the cables is a parameter.

mod cast;
mod ends;
mod hands;
mod laid;
mod pads;
mod past;
mod pictures;
mod touch;
mod ways;

use super::rig::alive::Alive;
use super::rig::pictures::Scene;
use super::{widgets, Ctx, Tab};
use cast::{Cast, Seat};
use past::{Past, Round};
use pictures::Act;
use string_engine::params::{box_at, desk, rig as throw, DESK, RIG};
use string_engine::rig::graph::LOUDEST;
use string_engine::rig::{names, Dropped, Handle, Model, BOXES, CABLES, HANDS};
use ui_kit::{Align, MouseCursor, Pos, Rect, Shade, Text, Theme, Ui};

pub use laid::Laid;

pub const THROW: usize = RIG.at(throw::THROW);
pub const INPUT: usize = DESK.at(desk::INPUT);
pub const DROP: usize = DESK.at(desk::DROP);
pub const HOLD: usize = DESK.at(desk::HOLD);
pub const KICK: usize = DESK.at(desk::KICK);
pub const HAND: [usize; HANDS] = [DESK.at(desk::HAND1), DESK.at(desk::HAND2)];

/// Height of what is under the stage.
const LOW_H: f32 = 208.0;
/// Seconds in which light goes over to what a pad says, and in which a cable opens.
const EASE: f32 = 0.07;

/// How far each pad has changed the light, 0..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mood {
    pub drop: f32,
    pub hold: f32,
    pub throw: f32,
}

#[derive(Default)]
pub struct Desk {
    alive: Alive,
    past: Past,
    mood: Mood,
    /// How open each cable is, on its way to where it is to be.
    open: [f32; CABLES],
    /// What Drop closes, whose dry part it takes, and what Throw opens.
    dry: [bool; CABLES],
    alone: [bool; BOXES],
    thrown: [bool; CABLES],
    /// The tapes of the echoes while they go round.
    rounds: [Option<Round>; BOXES],
    /// The end of a beam in the hand, and how open it is there without its steps.
    pulled: Option<(usize, f32)>,
    /// A dot of a picture in the hand.
    dot: Option<touch::Pulled>,
    /// Kicked from here, and not yet at rest: seen even if nobody else hears of it.
    kicked: bool,
    /// Whether Kick was on at the last look: a boot is when it goes on.
    boot: bool,
    /// Something still goes over to where it is to be.
    eases: bool,
    /// The first frame: nothing has to go anywhere.
    begun: bool,
}

pub struct Parts {
    pub stage: Rect,
    pub pads: [Rect; 4],
    pub hands: [Rect; HANDS],
}

pub fn parts(area: Rect) -> Parts {
    let mut stage = area;
    let mut low = stage.take_bottom(LOW_H).inset_xy(20.0, 0.0);
    low.take_top(14.0);
    low.take_bottom(6.0);
    let hands = low.take_right(204.0);
    low.take_right(28.0);
    Parts { stage, pads: std::array::from_fn(|i| low.column(i, 4, 12.0)), hands: std::array::from_fn(|i| hands.column(i, HANDS, 12.0)) }
}

/// Where a hand has taken a number that stands at `at`, as the engine does it.
fn taken(ctx: &Ctx, at: f32, on: Handle) -> f32 {
    let grips = ctx.doc.rig.hands.iter().enumerate().filter_map(|(hand, grip)| grip.filter(|g| g.on == on).map(|g| (hand, g)));
    at + grips.map(|(hand, grip)| (grip.to - at) * (ctx.value(HAND[hand]) as f32).clamp(0.0, 1.0)).sum::<f32>()
}

/// Goes from `now` towards `to`. The bool: it is not there yet.
fn ease(now: f32, to: f32, dt: f32) -> (f32, bool) {
    let next = now + (to - now) * (1.0 - (-dt / EASE).exp());
    if (next - to).abs() < 0.004 { (to, false) } else { (next, true) }
}

impl super::Page for Desk {
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let at = parts(area);
        ui.p.still("desk", area, 0, |p| ground(p, at.stage, area, &ctx.look.theme));
        let cast = Cast::of(&ctx.doc.rig, at.stage);
        self.look_up(ctx);
        self.settle(ctx);
        let ways = ways::ways(&ctx.doc.rig, &cast, &self.open, &self.dry);
        let hot = self.pull_ways(ui, ctx, &ways);
        // What is pulled is drawn where it has been pulled to.
        let ways = if hot.is_some() && self.pulled.is_some() {
            self.settle(ctx);
            ways::ways(&ctx.doc.rig, &cast, &self.open, &self.dry)
        } else {
            ways
        };
        self.shine(ui, &cast);
        ways::draw_all(&mut ui.p, ui.theme, &ways, &self.past, (&self.mood, self.throws()), hot);
        for place in cast.order.iter().copied() {
            let Some(model) = ctx.doc.rig.device(place) else { continue };
            match cast.seats[place] {
                Some(Seat::Picture(rect)) => self.picture(ui, ctx, rect, place, &model),
                Some(Seat::Disc(c)) => {
                    let all: Vec<usize> = cast.sharers(c).collect();
                    if all.len() == 1 {
                        self.disc(ui, ctx, c, place, &model);
                    } else if all[0] == place {
                        self.discs(ui, ctx, c, &all);
                    }
                }
                None => {}
            }
        }
        ways::draw_ends(ui, &ways, &self.past, hot);
        self.ends(ui, ctx, &cast, &ways);
        if cast.order.is_empty() {
            self.empty(ui, ctx, at.stage, &ways);
        }
        self.pads(ui, ctx, &at.pads, &cast);
        self.hands(ui, ctx, &at.hands);
    }

    fn follow(&mut self, ctx: &Ctx) {
        self.alive.follow(ctx);
        self.past.follow(ctx);
        self.look_up(ctx);
        if ctx.is_on(KICK) && !std::mem::replace(&mut self.boot, ctx.is_on(KICK)) {
            (0..BOXES).filter(|place| pads::has_springs(ctx, *place)).for_each(|place| self.alive.kick(place));
            self.kicked = true;
        }
        self.boot = ctx.is_on(KICK);
        self.kicked &= self.alive.boxes.iter().any(|m| m.shake > 0.0);
        if ctx.tel.pads.hold && ctx.playing {
            for (place, round) in self.rounds.iter_mut().enumerate() {
                let told = &ctx.tel.rig.boxes[place];
                match round {
                    _ if told.seconds <= 0.0 => *round = None,
                    Some(round) => round.read(told.turn, told.output),
                    None => {
                        let repeats = ctx.doc.rig.device(place).and_then(|m| m.knob("feedback"));
                        let again = repeats.map_or(0.0, |k| ctx.value(box_at(place, k + 1)) as f32);
                        *round = Some(Round::close(&self.past, place, told.turn, told.seconds, |n| again.powi(n as i32 - 1)));
                    }
                }
            }
        } else if !ctx.is_on(HOLD) {
            self.rounds = [None; BOXES];
        }
        if ctx.dt > 0.0 {
            let goal = |index: usize| f32::from(u8::from(ctx.is_on(index)));
            let mut eases = false;
            for (now, index) in [(&mut self.mood.drop, DROP), (&mut self.mood.hold, HOLD), (&mut self.mood.throw, THROW)] {
                let (next, moves) = ease(*now, goal(index), ctx.dt);
                *now = next;
                eases |= moves;
            }
            for (cable, open) in self.open.iter_mut().enumerate() {
                let (next, moves) = ease(*open, wanted(ctx, &self.thrown, cable), ctx.dt);
                *open = next;
                eases |= moves;
            }
            self.eases = eases;
        }
    }

    fn drop_all(&mut self) {
        (self.pulled, self.dot) = (None, None);
        // Another sound: its light does not come from where the last one's was.
        self.begun = false;
    }

    fn is_moving(&self) -> bool {
        self.alive.is_moving() || self.eases || self.kicked
    }
}

/// How open a cable is to be, with the hands and Throw.
fn wanted(ctx: &Ctx, thrown: &[bool; CABLES], cable: usize) -> f32 {
    let Some(c) = ctx.doc.rig.cables[cable] else { return 0.0 };
    let gain = taken(ctx, c.gain, Handle::Cable(cable as u8)).clamp(0.0, LOUDEST);
    if ctx.is_on(THROW) && thrown[cable] { gain.max(1.0) } else { gain }
}

impl Desk {
    /// What the pads do to this rig as it is set, by the engine's own account.
    fn look_up(&mut self, ctx: &Ctx) {
        Dropped { cables: self.dry, boxes: self.alone } = ctx.doc.rig.dropped(&ctx.board().knobs);
        self.thrown = ctx.doc.rig.thrown();
    }

    /// Whether there is an echo to throw something into.
    fn throws(&self) -> bool {
        self.thrown.contains(&true)
    }

    /// Without a frame before this one, and in the hand, everything is where it is to be.
    fn settle(&mut self, ctx: &Ctx) {
        if let Some((cable, _)) = self.pulled {
            self.open[cable] = wanted(ctx, &self.thrown, cable);
        }
        if std::mem::replace(&mut self.begun, true) {
            return;
        }
        self.open = std::array::from_fn(|cable| wanted(ctx, &self.thrown, cable));
        let now = |index: usize| f32::from(u8::from(ctx.is_on(index)));
        self.mood = Mood { drop: now(DROP), hold: now(HOLD), throw: now(THROW) };
    }

    /// What a box does now, for its picture: with the hands on its knobs.
    pub(super) fn act<'a>(&'a self, ctx: &Ctx, t: &'a Theme, place: usize, model: &'a Model) -> Act<'a> {
        let mut s: Scene = super::rig::scene(ctx, t, &self.alive, place, model);
        let set = s.knobs;
        for (k, (v, spec)) in s.knobs.iter_mut().zip(model.knobs).enumerate() {
            let on = Handle::Knob { place: place as u8, knob: k as u8 };
            if ctx.doc.rig.hands.iter().flatten().any(|g| g.on == on) {
                *v = spec.from_normalized(taken(ctx, ctx.value(box_at(place, k + 1)) as f32, on).clamp(0.0, 1.0));
            }
        }
        Act { s, set, past: &self.past, place, hold: self.mood.hold, round: self.rounds[place].as_ref() }
    }

    /// Light on the floor under what sounds.
    fn shine(&self, ui: &mut Ui, cast: &Cast) {
        let t = ui.theme;
        for place in cast.order.iter().copied() {
            let Some(rect) = cast.picture(place) else { continue };
            let light = super::rig::alive::glow(self.alive.boxes[place].output);
            if light > 0.0 {
                let (c, reach) = (rect.center(), 0.62 * rect.w.max(rect.h));
                let shade = Shade::Around(c, (0.0, reach), t.accent.alpha(0.11 * light), t.accent.alpha(0.0));
                ui.p.clipped(cast.stage, |p| p.circle_shaded(c, reach, shade));
            }
        }
    }

    /// A box there is no room for as a picture: that it is there, and that something goes through it.
    fn disc(&mut self, ui: &mut Ui, ctx: &mut Ctx, c: Pos, place: usize, model: &Model) {
        let t = ui.theme;
        let on = ctx.is_on(box_at(place, 0));
        let light = if on { super::rig::alive::glow(self.alive.boxes[place].output) } else { 0.0 };
        let r = cast::DISC;
        let it = ui.interact(Ui::id_n(Ui::id("desk-disc"), place), Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r));
        ui.p.circle(c, r, if it.hovered { t.control_hover } else { t.panel });
        ui.p.circle_stroke(c, r, 1.6, if on { t.accent.mix(t.text, 0.4 * light).alpha(0.35 + 0.65 * light) } else { t.text_faint });
        ui.p.circle(c, 3.0, if on { t.accent.alpha(0.4 + 0.6 * light) } else { t.text_faint });
        let name = names::box_name(&ctx.doc.rig, place).unwrap_or_else(|| model.name.to_owned());
        label(ui, Pos::new(c.x, c.y + r + 12.0), &name, on);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
            ctx.say(format!("{name}: {}  \u{b7}  Click: turn it {}  \u{b7}  All its knobs are on the Rig page", model.hint, if on { "off" } else { "on" }));
        }
        if it.clicked {
            ctx.set(box_at(place, 0), if on { 0.0 } else { 1.0 });
        }
    }

    /// Several of them, one behind the other or side by side: how, the Rig page shows.
    fn discs(&mut self, ui: &mut Ui, ctx: &mut Ctx, c: Pos, all: &[usize]) {
        let t = ui.theme;
        let r = cast::DISC;
        let loud = all.iter().map(|place| self.alive.boxes[*place].output).fold(0.0, f32::max);
        let light = super::rig::alive::glow(loud);
        let it = ui.interact(Ui::id_n(Ui::id("desk-disc"), all[0]), Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r));
        ui.p.circle_stroke(c, r + 4.0, 1.4, t.accent.alpha(0.20 + 0.35 * light));
        ui.p.circle(c, r, if it.hovered { t.control_hover } else { t.panel });
        ui.p.circle_stroke(c, r, 1.6, t.accent.mix(t.text, 0.4 * light).alpha(0.35 + 0.65 * light));
        ui.p.text(c, &all.len().to_string(), Text::new(12.0, t.text).bold().align(Align::Center));
        label(ui, Pos::new(c.x, c.y + r + 14.0), "boxes", true);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
            let names: Vec<_> = all.iter().filter_map(|place| names::box_name(&ctx.doc.rig, *place)).collect();
            ctx.say(format!("{}  \u{b7}  Click: to the Rig page, where each of them is", names.join(", ")));
        }
        if it.clicked {
            ctx.wish = Some(super::Wish::Page(Tab::Rig));
        }
    }

    /// A stage with nobody on it.
    fn empty(&mut self, ui: &mut Ui, ctx: &mut Ctx, stage: Rect, ways: &[ways::Way]) {
        let t = ui.theme;
        let c = Pos::new(stage.center().x, stage.center().y - 52.0);
        let (head, more) = if ways.is_empty() {
            ("Nothing gets through", "Way in and way out are not connected")
        } else {
            ("What goes in comes out", "There is nothing between the two yet")
        };
        ui.p.text(c, head, Text::new(20.0, t.text).bold().align(Align::Center));
        ui.p.text(Pos::new(c.x, c.y + 24.0), more, Text::new(12.0, t.text_dim).align(Align::Center));
        let [sounds, rig] = offers(stage);
        if widgets::small_button(ui, Ui::id("desk-sounds"), sounds, "Take a whole desk", true) {
            ctx.wish = Some(super::Wish::Presets);
        }
        if widgets::small_button(ui, Ui::id("desk-rig"), rig, "Build one", false) {
            ctx.wish = Some(super::Wish::Page(Tab::Rig));
        }
        ctx.hover(ui, sounds, "Opens the presets: echoes, springs, rooms, whole desks.");
        ctx.hover(ui, rig, "Opens the Rig page, where boxes and cables are.");
    }
}

/// The two buttons on a stage with nobody on it: to the presets, and to the Rig page.
fn offers(stage: Rect) -> [Rect; 2] {
    let c = stage.center();
    [-1.0, 1.0].map(|side| Rect::new(c.x + side * 82.0 - 75.0, c.y + 40.0, 150.0, 30.0))
}

/// What stands under a disc, on dark: beams may pass there.
fn label(ui: &mut Ui, at: Pos, name: &str, on: bool) {
    let t = ui.theme;
    let style = Text::new(10.5, if on { t.text } else { t.text_dim }).align(Align::Center);
    let shown = widgets::fit(&ui.p, name, style, 100.0);
    let w = ui.p.text_width(&shown, style) + 12.0;
    ui.p.rrect(Rect::new(at.x - 0.5 * w, at.y - 8.0, w, 16.0), 5.0, t.bg.alpha(0.90));
    ui.p.text(at, &shown, style);
}

/// The dark behind it all: a little lighter where the sound goes.
fn ground(p: &mut ui_kit::Painter, stage: Rect, area: Rect, t: &Theme) {
    p.rect(area, t.bg);
    let c = stage.center();
    let warm = t.bg.mix(t.accent, 0.035);
    p.rrect_gradient(Rect::new(stage.x, stage.y, stage.w, 0.5 * stage.h), 0.0, t.bg, warm);
    p.rrect_gradient(Rect::new(stage.x, c.y, stage.w, 0.5 * stage.h), 0.0, warm, t.bg);
    p.rect(Rect::new(area.x, stage.bottom(), area.w, area.bottom() - stage.bottom()), t.bg);
    p.hline(area.x, area.right(), stage.bottom(), t.border.alpha(0.6));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pads_are_a_hand_wide_and_nothing_overlaps() {
        let at = parts(Rect::new(0.0, 52.0, 1240.0, 696.0));
        assert!(at.pads.iter().all(|r| r.w > 220.0 && r.h > 170.0 && r.y >= at.stage.bottom()), "{:?}", at.pads);
        let all: Vec<Rect> = at.pads.into_iter().chain(at.hands).collect();
        for pair in all.windows(2) {
            assert!(pair[0].right() + 8.0 <= pair[1].x);
        }
        assert!(all.iter().all(|r| r.bottom() <= 748.0 && r.right() <= 1220.5));
    }

    #[test]
    fn light_gets_where_it_goes_and_rests_there() {
        let (mut now, mut frames) = (0.0, 0);
        loop {
            let (next, moves) = ease(now, 1.0, 1.0 / 30.0);
            assert!(next > now);
            now = next;
            frames += 1;
            if !moves {
                break;
            }
        }
        assert!(now == 1.0 && frames < 20, "{frames}");
    }
}
