//! What a player moves of the rig besides the strings: the wheel and the pressure on the keys, whose
//! handles are dragged onto what they are to move, and the button that throws everything into the echoes.

use super::canvas;
use super::hand::Hand;
use super::Page;
use crate::core::Nudge;
use crate::editor::{widgets, Ctx};
use string_engine::params::{box_at, play, rig, PLAY, RIG};
use string_engine::rig::graph::LOUDEST;
use string_engine::rig::{names, Grip, Handle, HANDS};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

pub const THROW: usize = RIG.at(rig::THROW);
const TARGETS: [usize; 2] = [PLAY.at(play::WHEEL), PLAY.at(play::PRESS)];
/// What the wheel and the pressure move when they move the rig.
const ON_RIG: f64 = (play::TARGETS.len() - 1) as f64;
/// Name, what it does with the rig, and its sign. An effect has no wheels but two hands on its desk.
const WHEELS: [[&str; 3]; 2] = [["Wheel", "Wheel moves", "W"], ["Pressure", "Pressure moves", "P"]];
const ON_DESK: [[&str; 3]; 2] = [["Hand 1", "Hand 1 moves", "1"], ["Hand 2", "Hand 2 moves", "2"]];

fn words(ctx: &Ctx, hand: usize) -> [&'static str; 3] {
    (if ctx.kind.is_effect() { ON_DESK } else { WHEELS })[hand.min(1)]
}

pub fn name(ctx: &Ctx, hand: usize) -> &'static str {
    words(ctx, hand)[0]
}

fn label(ctx: &Ctx, hand: usize) -> &'static str {
    words(ctx, hand)[1]
}

/// A letter on a small disc.
pub fn sign(ctx: &Ctx, hand: usize) -> &'static str {
    words(ctx, hand)[2]
}

/// Whether this hand moves the rig, and not the vibrato or something else.
pub fn moves_rig(ctx: &Ctx, hand: usize) -> bool {
    ctx.kind.is_effect() || ctx.value(TARGETS[hand.min(1)]) == ON_RIG
}

/// What it moves, in words.
pub fn moved(ctx: &Ctx, hand: usize) -> Option<String> {
    let rig = &ctx.doc.rig;
    Some(match rig.hands[hand]?.on {
        Handle::Knob { place, knob } => {
            let model = rig.device(place.into())?;
            format!("{}: {}", names::box_name(rig, place.into())?, model.knobs.get(usize::from(knob))?.name)
        }
        Handle::Cable(i) => {
            let c = rig.cables.get(usize::from(i)).copied().flatten()?;
            format!("{} \u{2192} {}", ctx.end_name(c.from), ctx.end_name(c.to))
        }
    })
}

/// How far up it is all the way, in words.
pub fn far(ctx: &Ctx, grip: Grip) -> String {
    match grip.on {
        Handle::Cable(_) => canvas::percent(grip.to),
        Handle::Knob { place, knob } => {
            let index = box_at(place.into(), usize::from(knob) + 1);
            names::text(&ctx.doc.rig, ctx.kind, index, grip.to)
        }
    }
}

/// 0..=1 of the way for a grip, and back.
fn share(grip: Grip) -> f32 {
    if matches!(grip.on, Handle::Cable(_)) { grip.to / LOUDEST } else { grip.to }
}

pub fn set_far(ctx: &mut Ctx, hand: usize, share: f32) {
    ctx.nudge_rig(Nudge::Hand(hand), label(ctx, hand), |b| {
        if let Some(grip) = &mut b.rig.hands[hand] {
            let most = if matches!(grip.on, Handle::Cable(_)) { LOUDEST } else { 1.0 };
            grip.to = share.clamp(0.0, 1.0) * most;
        }
    });
}

/// The hand takes hold of something, and moves the rig from now on: one step to undo.
fn take(ctx: &mut Ctx, hand: usize, on: Handle) {
    // To the far end of what it holds, so that one hears at once that it does something.
    let to = match on {
        Handle::Cable(i) => if ctx.doc.rig.cables[usize::from(i)].is_some_and(|c| c.gain > 0.9) { 0.0 } else { 1.0 },
        Handle::Knob { place, knob } => if ctx.value(box_at(place.into(), usize::from(knob) + 1)) > 0.85 { 0.0 } else { 1.0 },
    };
    ctx.begin_gesture();
    ctx.edit_rig(label(ctx, hand), |b| b.rig.hands[hand] = Some(Grip { on, to }));
    if !moves_rig(ctx, hand) {
        ctx.set(TARGETS[hand], ON_RIG);
    }
    ctx.end_gesture();
    if let Some(what) = moved(ctx, hand) {
        ctx.notify(format!("{} {what}", label(ctx, hand)), false);
    }
}

pub fn let_go(ctx: &mut Ctx, hand: usize) {
    ctx.edit_rig(label(ctx, hand), |b| b.rig.hands[hand] = None);
}

pub struct Parts {
    /// Only where there is an echo to throw something into.
    pub throw: Option<Rect>,
    pub chips: [Rect; 2],
}

pub fn parts(column: Rect, throws: bool) -> Parts {
    if !throws {
        return Parts { throw: None, chips: [0, 1].map(|i| column.row(i, 2, 8.0)) };
    }
    let mut room = column;
    let mut low = room.take_bottom(2.0 * 30.0 + 6.0);
    room.take_bottom(8.0);
    let first = low.take_top(30.0);
    low.take_top(6.0);
    Parts { throw: Some(room), chips: [first, low] }
}

/// Whether something can be thrown into an echo here.
fn throws(ctx: &Ctx) -> bool {
    ctx.doc.rig.thrown().contains(&true)
}

/// A chip as high as this has its name under its sign.
const HIGH: f32 = 50.0;

/// The sign on a chip, by which it is taken.
fn tag_at(chip: Rect) -> Pos {
    let c = chip.center();
    if chip.h > HIGH { Pos::new(c.x, c.y - 9.0) } else { Pos::new(chip.x + 16.0, c.y) }
}

/// Falling bars, as the echoes have them.
fn throw_pad(ui: &mut Ui, ctx: &mut Ctx, rect: Rect) {
    ctx.momentary(ui, THROW, rect, "");
    let (t, on) = (ui.theme, ctx.is_on(THROW));
    let c = rect.center();
    for i in 0..5 {
        let h = 0.38 * rect.h * 0.66f32.powi(i);
        let bar = Rect::new(c.x - 29.0 + 13.0 * i as f32, c.y + 8.0 - h, 6.0, h);
        ui.p.rrect(bar, 2.0, if on { t.bg } else { t.accent }.alpha(1.0 - 0.12 * i as f32));
    }
    let style = Text::new(13.0, if on { t.bg } else { t.text }).bold().align(Align::Center);
    ui.p.text(Pos::new(c.x, c.y + 26.0), "Throw", style);
}

impl Page {
    /// The column at the right of the large picture: always there.
    pub(super) fn side(&mut self, ui: &mut Ui, column: Rect, ctx: &mut Ctx) {
        let at = parts(column, throws(ctx));
        let t = ui.theme;
        if let Some(rect) = at.throw {
            throw_pad(ui, ctx, rect);
        }
        for (hand, chip) in at.chips.into_iter().enumerate() {
            let it = ui.interact(Ui::id_n(Ui::id("rig-grip"), hand), chip);
            if it.held && it.from_press.x.hypot(it.from_press.y) > 4.0 && self.hand == Hand::Empty {
                self.hand = Hand::Grip { hand };
            }
            let held = self.hand == (Hand::Grip { hand });
            ui.p.rrect(chip, 7.0, if it.hovered || held { t.control_hover } else { t.control });
            canvas::tag(&mut ui.p, t, tag_at(chip), sign(ctx, hand), moves_rig(ctx, hand) && ctx.doc.rig.hands[hand].is_some());
            let style = Text::new(11.5, t.text);
            if chip.h > HIGH {
                ui.p.text_in(Rect::new(chip.x, chip.center().y + 6.0, chip.w, 16.0), name(ctx, hand), style.align(Align::Center));
            } else {
                ui.p.text_in(Rect::new(chip.x + 30.0, chip.y, chip.w - 34.0, chip.h), name(ctx, hand), style);
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
                let now = moved(ctx, hand).filter(|_| moves_rig(ctx, hand));
                let now = now.map_or("moves nothing in the rig".to_owned(), |what| format!("moves {what}"));
                ctx.hover(ui, chip, &format!("{}: {now}  \u{b7}  Drag it onto a slider or onto a cable to have it move that", name(ctx, hand)));
            }
        }
    }

    /// Lets the wheel's or the pressure's handle go where it is.
    pub(super) fn drop_grip(&mut self, ui: &Ui, ctx: &mut Ctx) {
        let Hand::Grip { hand } = self.hand else { return };
        match self.grip_on {
            Some(on) => ctx.say(format!("Let go here: {} moves {}", name(ctx, hand).to_lowercase(), self.words_for(ctx, on))),
            None => {
                let name = name(ctx, hand).to_lowercase();
                ctx.say(format!("Drop it on a slider or on a cable, and the {name} moves that; over a box its sliders come up"));
            }
        }
        if ui.input.released || !ui.input.down {
            self.hand = Hand::Empty;
            if let Some(on) = self.grip_on.filter(|_| ui.input.released && !ui.input.let_go) {
                take(ctx, hand, on);
            }
        }
    }

    fn words_for(&self, ctx: &Ctx, on: Handle) -> String {
        match on {
            Handle::Knob { place, knob } => ctx.name(box_at(place.into(), usize::from(knob) + 1)),
            Handle::Cable(i) => match ctx.doc.rig.cables[usize::from(i)] {
                Some(c) => format!("{} \u{2192} {}", ctx.end_name(c.from), ctx.end_name(c.to)),
                None => String::new(),
            },
        }
    }

    /// The thread from a handle in the hand to the pointer.
    pub(super) fn grip_line(&self, ui: &mut Ui, column: Rect, ctx: &Ctx) {
        let Hand::Grip { hand } = self.hand else { return };
        let (t, chip) = (ui.theme, parts(column, throws(ctx)).chips[hand]);
        let (from, to) = (tag_at(chip), ui.input.mouse);
        let bow = Pos::new(0.5 * (from.x + to.x), 0.5 * (from.y + to.y) + 0.12 * from.distance(to));
        let points: Vec<Pos> = (0..=24)
            .map(|i| {
                let (v, u) = (i as f32 / 24.0, 1.0 - i as f32 / 24.0);
                let weigh = |a: f32, b: f32, c: f32| u * u * a + 2.0 * u * v * b + v * v * c;
                Pos::new(weigh(from.x, bow.x, to.x), weigh(from.y, bow.y, to.y))
            })
            .collect();
        ui.p.polyline(&points, 5.0, t.accent2.alpha(0.2));
        ui.p.polyline(&points, 1.8, t.accent2);
        if self.grip_on.is_some() {
            widgets::glow(&mut ui.p, to, 26.0, t.accent2);
        }
        canvas::tag(&mut ui.p, t, to, sign(ctx, hand), true);
    }

    /// Where the hands take a slider: a sign on its bar, which can be moved. To be called before the
    /// slider itself.
    pub(super) fn marks(&mut self, ui: &mut Ui, ctx: &mut Ctx, index: usize, on: Handle, bar: Rect) -> Vec<(Pos, usize)> {
        let mut marks = Vec::new();
        for hand in 0..HANDS {
            let Some(grip) = ctx.doc.rig.hands[hand].filter(|grip| grip.on == on) else { continue };
            let at = |to: f32| Pos::new(bar.x + to.clamp(0.0, 1.0) * bar.w, bar.center().y);
            let place = at(share(grip));
            let it = ui.interact(Ui::id_n(Ui::id("rig-mark"), hand), Rect::new(place.x - 9.0, place.y - 9.0, 18.0, 18.0));
            if it.pressed {
                ctx.begin_gesture();
            }
            if it.pressed && it.double {
                let_go(ctx, hand);
            } else if it.held && it.delta.x != 0.0 {
                set_far(ctx, hand, share(grip) + it.delta.x / bar.w.max(1.0));
            }
            if it.hovered || it.held {
                ui.set_cursor(MouseCursor::EwResize);
                let to = ctx.doc.rig.hands[hand].map_or(String::new(), |grip| far(ctx, grip));
                ctx.say(format!("{}: takes {} to {to} when it is all the way up  \u{b7}  Double click: lets go of it", name(ctx, hand), ctx.name(index)));
            }
            if let Some(grip) = ctx.doc.rig.hands[hand] {
                marks.push((at(share(grip)), hand));
            }
        }
        marks
    }

    /// What a hand moves and how far, in a row of the page without a chosen box.
    pub(super) fn grip_row(&mut self, ui: &mut Ui, ctx: &mut Ctx, hand: usize, rect: Rect) {
        let t = ui.theme;
        ui.p.rrect(rect, 8.0, t.well);
        let mut room = rect.inset_xy(12.0, 8.0);
        let mut head = room.take_top(18.0);
        let (does, style) = (label(ctx, hand), Text::new(11.5, t.text_dim));
        let does_w = ui.p.text_width(does, style) + 8.0;
        let Some((grip, what)) = ctx.doc.rig.hands[hand].zip(moved(ctx, hand)) else {
            // It may well move the wah or the vibrato: only of this rig it holds nothing.
            let now = if moves_rig(ctx, hand) { "nothing yet".to_owned() } else { ctx.value_text(TARGETS[hand]) };
            ui.p.text_in(head.take_left(does_w), does, style);
            widgets::text_in(&mut ui.p, head, &now, Text::new(11.5, t.text).bold());
            room.take_top(4.0);
            let words = format!("For something in this rig: drag the handle \u{201c}{}\u{201d} onto a slider or a cable.", name(ctx, hand));
            widgets::text_in(&mut ui.p, room.take_top(16.0), &words, Text::new(11.0, t.text_dim));
            return;
        };
        let live = moves_rig(ctx, hand);
        let cross = head.take_right(20.0);
        if widgets::sign_button(ui, Ui::id_n(Ui::id("rig-grip-off"), hand), cross, true, |p, c, color| widgets::cross(p, c, 3.5, color)) {
            let_go(ctx, hand);
        }
        ctx.hover(ui, cross, "Lets go of it.");
        if !live {
            let button = head.take_right(92.0);
            if widgets::small_button(ui, Ui::id_n(Ui::id("rig-grip-on"), hand), button, "Switch on", false) {
                ctx.set(TARGETS[hand], ON_RIG);
            }
            let (name, now) = (name(ctx, hand).to_lowercase(), ctx.value_text(TARGETS[hand]));
            ctx.hover(ui, button, &format!("The {name} moves something else now: {now}. This makes it move the rig."));
            head.take_right(8.0);
        }
        ui.p.text_in(head.take_left(does_w), does, style);
        widgets::text_in(&mut ui.p, head, &what, Text::new(11.5, if live { t.text } else { t.text_dim }).bold());
        room.take_top(5.0);
        let at = Rect::new(room.x, room.y, room.w, widgets::SLIDER);
        let slide = widgets::slider(ui, Ui::id_n(Ui::id("rig-grip-far"), hand), at, "All the way up", &far(ctx, grip), f64::from(share(grip)), 1.0);
        if slide.began {
            ctx.begin_gesture();
        }
        if let Some(to) = slide.value {
            set_far(ctx, hand, to as f32);
        }
        let down = if ctx.kind.is_effect() { "With the hand down" } else { "With the wheel down" };
        ctx.hover(ui, at, &format!("Where it takes it when it is all the way up. {down} it stands where its slider or its arrow is."));
    }
}
