//! How the canvas looks: boxes with live pictures, and cables with light in them.

use super::alive::{Alive, FLOW};
use super::edit::{self, Cord, Places};
use super::hand::Hand;
use super::pictures::{self, Scene};
use super::view::{Under, View};
use super::wires::{direct, wires, Wire, ARROW, PORT};
use crate::editor::{widgets, Ctx};
use string_engine::params::box_at;
use string_engine::rig::{names, End, Handle, Model, BOXES};
use string_engine::Kind;
use ui_kit::{Align, Color, Painter, Pos, Rect, Text, Theme, Ui};

/// Between the dots of the ground.
const DOTS: f32 = 24.0;
/// Light on a cable: so long, and as much between two of them.
const DASH: f32 = 14.0;
const APART: f32 = 34.0;

/// What a box does, for its picture.
pub fn scene<'a>(ctx: &Ctx, t: &'a Theme, alive: &'a Alive, place: usize, model: &'a Model) -> Scene<'a> {
    let mut scene = Scene { m: &alive.boxes[place], on: ctx.is_on(box_at(place, 0)), bpm: ctx.core.transport.bpm() as f32, ..Scene::new(t, model) };
    for (k, (v, spec)) in scene.knobs.iter_mut().zip(model.knobs).enumerate() {
        *v = spec.from_normalized(ctx.value(box_at(place, k + 1)) as f32);
    }
    scene
}

/// What of the canvas is lit because of what is in the hand.
#[derive(Default)]
pub struct Lit {
    /// A cable that takes in what is dropped here.
    pub cable: Option<usize>,
    /// Where the plug in the hand goes in, and whether that closes a loop.
    pub socket: Option<(End, bool)>,
    /// What the wheel's or the pressure's handle is over.
    pub handle: Option<Handle>,
    pub chosen: Places,
    /// What is in the hand is let go of outside: it goes away.
    pub gone: bool,
}

pub fn ground(ui: &mut Ui, canvas: Rect, pan: Pos) {
    let t = ui.theme;
    let shift = Pos::new(pan.x.rem_euclid(DOTS), pan.y.rem_euclid(DOTS));
    let tag = u64::from(shift.x.to_bits()) << 32 | u64::from(shift.y.to_bits());
    ui.p.still("rig-ground", canvas, tag, |p| {
        p.rect(canvas, t.bg);
        let color = t.border.alpha(0.75);
        let (columns, rows) = ((canvas.w / DOTS) as usize + 1, (canvas.h / DOTS) as usize + 1);
        for i in 0..columns * rows {
            let at = Pos::new(canvas.x + shift.x + (i % columns) as f32 * DOTS, canvas.y + shift.y + (i / columns) as f32 * DOTS);
            p.circle(at, 0.9, color);
        }
    });
}

pub fn draw(ui: &mut Ui, view: &View, ctx: &Ctx, alive: &Alive, over: Under, hand: &Hand, lit: &Lit) {
    let t = ui.theme;
    let in_hand = if let Hand::Cord { cord } = hand { cord.old } else { None };
    ui.p.clipped(view.canvas, |p| {
        for (i, wire) in view.wires.iter().enumerate() {
            if let Some((wire, c)) = wire.as_ref().zip(view.rig.cables[i]).filter(|_| in_hand != Some(i)) {
                let pointed = matches!(over, Under::Arrow(j) | Under::Cable(j, _) if j == i);
                let hot = pointed || lit.cable == Some(i) || lit.handle == Some(Handle::Cable(i as u8));
                cable(p, t, wire, c.gain, alive.cables[i], alive.clock, hot);
            }
        }
        ends(p, t, view, ctx, alive);
        // What is in the hand is on top.
        let held = if matches!(hand, Hand::Boxes { .. }) { lit.chosen } else { 0 };
        for i in (0..BOXES).filter(|i| !edit::has(held, *i)).chain(edit::each(held)) {
            if let Some(rect) = view.seats.boxes[i] {
                let chosen = edit::has(lit.chosen, i);
                let hot = matches!(over, Under::Box(j) | Under::Lamp(j) if usize::from(j) == i);
                place(p, t, view, ctx, alive, i, rect, chosen, hot, lit.gone && edit::has(held, i));
            }
        }
        ports(p, t, view, over, hand, lit);
        for (i, wire) in view.wires.iter().enumerate() {
            if let Some((wire, c)) = wire.as_ref().zip(view.rig.cables[i]).filter(|_| in_hand != Some(i)) {
                let pulled = matches!(hand, Hand::Level { cable } if *cable == i);
                let hot = pulled || over == Under::Arrow(i) || lit.handle == Some(Handle::Cable(i as u8));
                arrow(p, t, view, ctx, i, wire, c.gain, hot);
            }
        }
        if view.rig.boxes.iter().all(Option::is_none) {
            let c = view.canvas.center();
            let style = Text::new(12.0, t.text_dim).align(Align::Center);
            p.text(Pos::new(c.x, c.y + 40.0), "Only the strings. Double-click for a device, or try one of the whole rigs at the left.", style);
        }
        if let Hand::Cord { cord } = hand {
            loose(p, t, view, *cord, ui.input.mouse, lit);
        }
        if let Hand::Band { from } = hand {
            let band = between(*from, ui.input.mouse);
            p.rrect(band, 3.0, t.accent.alpha(0.10));
            p.rrect_stroke(band, 3.0, 1.0, t.accent.alpha(0.7));
        }
    });
}

/// The rectangle between two corners.
pub fn between(a: Pos, b: Pos) -> Rect {
    Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
}

fn cable_color(t: &Theme, late: bool) -> Color {
    if late { t.danger } else { t.accent }
}

/// The line, and light that moves along it, brighter with its level.
fn cable(p: &mut Painter, t: &Theme, wire: &Wire, gain: f32, level: f32, clock: f32, hot: bool) {
    let level = (10.0 * level).round() / 10.0;
    let color = if gain > 0.0 { cable_color(t, wire.late) } else { t.text_faint };
    p.polyline(&wire.path, if hot { 7.0 } else { 5.0 }, color.mix(t.bg, if hot { 0.62 } else { 0.76 }));
    p.polyline(&wire.path, 1.5, color.mix(t.bg, 0.42 - 0.2 * level));
    if level <= 0.02 {
        return;
    }
    let light = color.mix(Color::WHITE, 0.35 * level).alpha(0.25 + 0.75 * level);
    let mut at = (clock * FLOW).rem_euclid(DASH + APART) - DASH;
    let mut piece = Vec::with_capacity(8);
    while at < wire.length() {
        wire.piece(at, at + DASH, &mut piece);
        if piece.len() > 1 {
            p.polyline(&piece, 1.4 + 1.5 * level, light);
        }
        at += DASH + APART;
    }
}

/// The cable in the hand, from where it is plugged in to the pointer.
fn loose(p: &mut Painter, t: &Theme, view: &View, cord: Cord, mouse: Pos, lit: &Lit) {
    let Some(fixed) = view.seats.port(cord.fixed, cord.from) else { return };
    let free = lit.socket.and_then(|(end, _)| view.seats.port(end, !cord.from)).unwrap_or(mouse);
    // Over a port it already lies as it would then.
    let there = lit.socket.and_then(|(end, _)| {
        let mut rig = view.rig;
        let cable = edit::plug(&mut rig, cord, end)?;
        wires(&view.seats, &rig, view.canvas)[cable].take().map(|wire| wire.path)
    });
    let path = there.unwrap_or_else(|| if cord.from { direct(fixed, free) } else { direct(free, fixed) });
    let color = cable_color(t, lit.socket.is_some_and(|(_, late)| late));
    p.polyline(&path, 6.0, color.mix(t.bg, 0.6));
    p.polyline(&path, 2.0, color);
    p.circle(free, PORT + 1.0, color);
}

/// The strings at the left, and the way out at the right.
fn ends(p: &mut Painter, t: &Theme, view: &View, ctx: &Ctx, alive: &Alive) {
    let strings = &ctx.tel.strings[..ctx.kind.tuning().len()];
    if let Some(r) = view.seats.inputs[0] {
        title(p, t, r, &ctx.end_name(End::Input(0)));
        if ctx.kind.is_effect() {
            levels(p, t, r, ctx.tel.input, ctx);
        }
        let lines = strings.len().min(6);
        for (i, string) in strings.iter().enumerate().take(lines) {
            let y = r.y + 27.0 + 28.0 * i as f32 / (lines.max(2) - 1) as f32;
            let swing = if ctx.playing { 3.2 * string.level.clamp(0.0, 1.0).sqrt() } else { 0.0 };
            let phase = (alive.clock * (9.0 + i as f32)).sin();
            let points: Vec<Pos> = (0..=8)
                .map(|k| {
                    let along = k as f32 / 8.0;
                    Pos::new(r.x + 8.0 + along * (r.w - 16.0), y + swing * phase * (std::f32::consts::PI * along).sin())
                })
                .collect();
            p.polyline(&points, 1.4, t.text_dim.mix(t.accent, (2.0 * swing / 3.2).min(1.0)));
        }
    }
    if let Some(r) = view.seats.inputs[1] {
        let c = Pos::new(r.center().x, r.y + 36.0);
        title(p, t, r, &ctx.end_name(End::Input(1)));
        if ctx.kind != Kind::Upright {
            // A plug: the strings once more, past everything that is done to the first cable.
            p.rrect(Rect::new(c.x - 12.0, c.y - 5.0, 15.0, 10.0), 3.0, t.text_dim);
            p.rrect(Rect::new(c.x + 3.0, c.y - 2.0, 10.0, 4.0), 1.5, t.text_dim);
            return output(p, t, view, ctx);
        }
        p.rrect(Rect::new(c.x - 5.0, c.y - 10.0, 10.0, 16.0), 5.0, t.text_dim);
        p.arc(Pos::new(c.x, c.y - 1.0), 9.0, 0.1 * std::f32::consts::PI, 0.9 * std::f32::consts::PI, 1.4, t.text_dim);
        p.vline(c.x, c.y + 8.0, c.y + 14.0, t.text_dim);
    }
    output(p, t, view, ctx);
}

fn title(p: &mut Painter, t: &Theme, r: Rect, name: &str) {
    p.rrect(r, 10.0, t.panel);
    p.rrect_stroke(r, 10.0, 1.0, t.border);
    p.text(Pos::new(r.center().x, r.y + 13.0), name, Text::new(10.5, t.text).bold().align(Align::Center));
}

fn output(p: &mut Painter, t: &Theme, view: &View, ctx: &Ctx) {
    let r = view.seats.output;
    title(p, t, r, "Out");
    levels(p, t, r, ctx.tel.peak, ctx);
}

/// How loud it is at an end, left over right.
fn levels(p: &mut Painter, t: &Theme, r: Rect, peaks: [f32; 2], ctx: &Ctx) {
    for (i, peak) in peaks.into_iter().enumerate() {
        let bar = Rect::new(r.x + 8.0, r.y + 30.0 + 12.0 * i as f32, r.w - 16.0, 5.0);
        p.rrect(bar, 2.5, t.control);
        let level = if ctx.playing { super::alive::lit(peak) } else { 0.0 };
        if level * bar.w > 1.0 {
            p.rrect(Rect::new(bar.x, bar.y, level * bar.w, bar.h), 2.5, t.accent);
        }
    }
}

/// The room for the picture in a box.
fn picture_room(r: Rect) -> Rect {
    Rect::new(r.x + 9.0, r.y + 27.0, r.w - 18.0, r.h - 35.0)
}

/// The face of a box, without what the rig has to say about it.
#[allow(clippy::too_many_arguments)]
fn face(p: &mut Painter, t: &Theme, r: Rect, name: &str, scene: &Scene, heard: bool, edge: Option<Color>) {
    p.rrect(r, 10.0, t.panel);
    match edge {
        Some(color) => p.rrect_stroke(r, 10.0, 2.0, color),
        None => p.rrect_stroke(r, 10.0, 1.0, t.border),
    }
    let ink = if scene.on && heard { t.text } else { t.text_dim };
    let room = Rect::new(r.x + 9.0, r.y + 4.0, r.w - 26.0, 18.0);
    let mut style = Text::new(11.5, ink).bold();
    if p.text_width(name, style) > room.w {
        style.size = 10.5;
    }
    widgets::text_in(p, room, name, style);
    pictures::small(p, picture_room(r), scene);
}

#[allow(clippy::too_many_arguments)]
fn place(p: &mut Painter, t: &Theme, view: &View, ctx: &Ctx, alive: &Alive, i: usize, r: Rect, chosen: bool, hot: bool, gone: bool) {
    let Some(model) = view.rig.device(i) else { return };
    let scene = scene(ctx, t, alive, i, &model);
    let name = names::box_name(&view.rig, i).unwrap_or_default();
    let edge = if gone { Some(t.danger) } else if chosen { Some(t.accent) } else if hot { Some(t.control_hover) } else { None };
    if chosen {
        p.shadow(r, 10.0, 10.0, Color::BLACK.alpha(0.45));
    }
    face(p, t, r, &name, &scene, view.plan.heard[i], edge);
    let lamp = Pos::new(r.right() - 11.0, r.y + 13.0);
    if scene.on {
        let light = super::alive::glow(scene.m.output);
        if light > 0.0 {
            widgets::glow(p, lamp, 6.0 + 4.0 * light, t.accent.alpha(light));
        }
        p.circle(lamp, 3.4, t.accent.mix(Color::WHITE, 0.4 * light));
    } else {
        p.circle_stroke(lamp, 3.4, 1.2, t.text_faint);
    }
}

fn ports(p: &mut Painter, t: &Theme, view: &View, over: Under, hand: &Hand, lit: &Lit) {
    for end in view.seats.ends() {
        for out in [true, false] {
            let Some(at) = view.seats.port(end, out) else { continue };
            let mut r = PORT;
            let mut ring = t.accent.mix(t.text, 0.55);
            if let Hand::Cord { cord } = hand {
                // Those that the plug fits into light up.
                let fits = out != cord.from && edit::would_loop(&view.rig, *cord, end).is_some();
                if fits {
                    let late = edit::would_loop(&view.rig, *cord, end) == Some(true);
                    let on = lit.socket.is_some_and(|(socket, _)| socket == end);
                    ring = cable_color(t, late);
                    widgets::glow(p, at, if on { 18.0 } else { 11.0 }, ring);
                    r = if on { PORT + 2.0 } else { PORT + 1.0 };
                } else {
                    ring = t.text_faint;
                }
            } else if over == (Under::Port { end, out }) {
                widgets::glow(p, at, 14.0, t.accent);
                r = PORT + 1.5;
            }
            if out {
                p.circle(at, r, ring);
            } else {
                p.circle(at, r, t.bg);
                p.circle_stroke(at, r, 1.6, ring);
            }
        }
    }
}

/// "45 %".
pub fn percent(gain: f32) -> String {
    format!("{:.0} %", 100.0 * gain)
}

#[allow(clippy::too_many_arguments)]
fn arrow(p: &mut Painter, t: &Theme, view: &View, ctx: &Ctx, i: usize, wire: &Wire, gain: f32, hot: bool) {
    let color = if gain > 0.0 { cable_color(t, wire.late) } else { t.text_faint };
    let (c, way) = (wire.arrow, wire.way);
    if hot {
        p.circle(c, ARROW + 5.0, color.alpha(0.25));
    }
    p.circle(c, ARROW, t.bg);
    p.circle_stroke(c, ARROW, 1.5, color);
    // How much goes through, as an arc around it.
    let full = std::f32::consts::TAU;
    if (gain - 1.0).abs() > 0.004 && gain > 0.0 {
        p.circle_stroke(c, ARROW, 1.5, t.border);
        p.arc(c, ARROW - 0.75, -0.25 * full, (0.5 * gain - 0.25) * full, 2.0, color);
    }
    let tip = |along: f32, off: f32| Pos::new(c.x + along * way.x - off * way.y, c.y + along * way.y + off * way.x);
    p.polygon(&[tip(4.4, 0.0), tip(-2.6, 3.7), tip(-2.6, -3.7)], color);
    if (gain - 1.0).abs() > 0.004 || hot {
        let (word, style) = (percent(gain), Text::new(10.0, if hot { t.text } else { t.text_dim }).align(Align::Center));
        // Between two boxes there may be a cable behind it, whatever its place.
        let w = p.text_width(&word, style) + 2.0;
        p.rrect(Rect::new(wire.word.x - 0.5 * w, wire.word.y - 6.0, w, 12.0), 3.0, t.bg.alpha(0.85));
        p.text(wire.word, &word, style);
    }
    // On the side where nothing is written.
    let side = |v: f32| if v > 1.0 { -9.0 } else { 9.0 };
    let off = Pos::new(side(wire.word.x - c.x), side(wire.word.y - c.y));
    for (nth, hand) in edit::held_by(&view.rig, Handle::Cable(i as u8)).enumerate() {
        tag(p, t, Pos::new(c.x + off.x * (1.0 + 1.5 * nth as f32), c.y + off.y), super::grips::sign(ctx, hand), super::grips::moves_rig(ctx, hand));
    }
}

/// The sign that the wheel or the pressure holds something. Pale if it moves something else just now.
pub fn tag(p: &mut Painter, t: &Theme, at: Pos, sign: &str, live: bool) {
    let color = if live { t.accent2 } else { t.text_faint };
    p.circle(at, 8.5, t.bg);
    p.circle(at, 7.5, color);
    p.text(at, sign, Text::new(10.0, t.bg).bold().align(Align::Center));
}

/// The cable that a box is about to be put into, over everything, and what is at its two ends.
pub fn target(ui: &mut Ui, view: &View, cable: usize) {
    let t = ui.theme;
    let Some((wire, c)) = view.wires[cable].as_ref().zip(view.rig.cables[cable]) else { return };
    ui.p.clipped(view.canvas, |p| {
        for rect in [c.from, c.to].into_iter().filter_map(|end| view.seats.rect(end)) {
            p.rrect_stroke(rect.inset(-2.0), 11.0, 2.0, t.accent2);
        }
        p.polyline(&wire.path, 9.0, t.accent2.alpha(0.3));
        p.polyline(&wire.path, 3.0, t.accent2);
        for at in [wire.path.first(), wire.path.last()].into_iter().flatten() {
            p.circle(*at, PORT + 1.5, t.accent2);
        }
    });
}

/// A device on its way from the shelf, or out of the rig, under the pointer.
pub fn ghost(ui: &mut Ui, model: &Model, size: (f32, f32), gone: bool) {
    let (t, at) = (ui.theme, ui.input.mouse);
    let r = Rect::new(at.x - 0.5 * size.0, at.y - 0.5 * size.1, size.0, size.1);
    ui.p.shadow(r, 10.0, 14.0, Color::BLACK.alpha(0.6));
    face(&mut ui.p, t, r, model.name, &Scene::new(t, model), true, Some(if gone { t.border } else { t.accent }));
}
