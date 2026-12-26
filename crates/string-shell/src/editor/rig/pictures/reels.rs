//! The tape machine: two reels, the tape between them, and what the tape leaves of the sound.

use super::*;
use crate::editor::widgets;
use std::f32::consts::TAU;

/// Turns in a second: fast tape turns fast.
fn speed(s: &Scene) -> f32 {
    [0.16, 0.28, 0.5][(s.get("speed") as usize).min(2)]
}

fn reel(p: &mut Painter, c: Pos, r: f32, full: f32, s: &Scene) {
    let uneven = 0.12 * s.get("wow") * (s.m.reel * 5.3).sin();
    let turn = TAU * speed(s) * s.m.reel + uneven;
    let metal = s.ink(s.t.text);
    p.circle(c, r, s.t.control.mix(s.t.well, 0.3));
    // The tape on it.
    p.circle(c, r * full, s.ink(s.t.danger).mix(s.t.well, 0.62));
    p.circle_stroke(c, r, if r > 20.0 { 2.0 } else { 1.4 }, metal);
    let hub = 0.3 * r;
    for i in 0..3 {
        let a = turn + TAU * i as f32 / 3.0;
        let (sin, cos) = a.sin_cos();
        let at = |r: f32| Pos::new(c.x + r * cos, c.y + r * sin);
        p.line(at(hub), at(0.92 * r), if r > 20.0 { 3.0 } else { 1.5 }, metal.alpha(0.75));
    }
    p.circle(c, hub, metal);
    p.circle(c, 0.4 * hub, s.t.well);
}

fn machine(p: &mut Painter, rect: Rect, s: &Scene) {
    let r = (0.40 * rect.h).min(0.235 * rect.w);
    let left = Pos::new(rect.center().x - 1.22 * r, rect.y + r + 1.0);
    let right = Pos::new(rect.center().x + 1.22 * r, left.y);
    let tape = s.ink(s.t.danger).mix(s.ink(s.t.text), 0.4 * s.light());
    // Down to the heads and up again; worn tape hangs loose.
    let low = rect.bottom() - 1.5 - 0.06 * rect.h * (1.0 - s.get("age")) + s.get("wow") * 0.03 * rect.h * (s.m.reel * 4.1).sin();
    let head = Pos::new(rect.center().x, low);
    let width = if r > 20.0 { 2.2 } else { 1.3 };
    let way = [(left.x - 0.8 * r, left.y + 0.6 * r), (head.x - 0.45 * r, head.y), (head.x + 0.45 * r, head.y), (right.x + 0.8 * r, right.y + 0.6 * r)];
    p.polyline(&way.map(|(x, y)| Pos::new(x, y)), width, tape);
    reel(p, left, r, 0.82, s);
    reel(p, right, r, 0.62, s);
    let block = Rect::new(head.x - 0.3 * r, head.y - 0.24 * r, 0.6 * r, 0.26 * r);
    p.rrect(block, 1.5, s.accent().mix(s.t.well, 0.55 - 0.55 * s.light()));
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    machine(p, rect, s);
}

fn tone_room(rect: Rect) -> Rect {
    let (_, right) = halves(rect, 0.46);
    Rect::new(right.x + 14.0, right.y + 18.0, right.w - 28.0, right.h - 32.0)
}

/// Where the playing head has its hump.
fn hump_at(s: &Scene) -> f32 {
    [50.0, 70.0, 90.0][(s.get("speed") as usize).min(2)]
}

/// Where the highs end.
fn top(s: &Scene, age: f32) -> f32 {
    [8_000.0, 13_000.0, 18_000.0][(s.get("speed") as usize).min(2)] * (1.0 - 0.62 * age) * (1.0 - 0.3 * s.get("drive"))
}

fn tone(s: &Scene, age: f32, f: f32) -> f32 {
    hump(f, hump_at(s), 1.0 + 9.0 * s.get("bump"), 0.7) + low_pass(f, top(s, age)) + high_pass(f, 24.0)
}

const PER_DB: f32 = 0.042;

fn zero(room: Rect) -> f32 {
    room.y + 0.5 * room.h
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    let (left, right) = halves(rect, 0.46);
    well(p, left, s, "");
    well(p, right, s, "");
    machine(p, left.inset_xy(12.0, 10.0), s);
    let room = tone_room(rect);
    let scale = Scale::new(room);
    let points = scale.curve(room, zero(room), PER_DB * room.h, 70, |f| tone(s, s.get("age"), f));
    scale.lines(p, Rect::new(room.x, right.y + 4.0, room.w, right.h - 8.0), s.t, &points);
    widgets::curve(p, &points, right.bottom() - 2.0, s.second());
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = tone_room(rect);
    let scale = Scale::new(room);
    let y = zero(room) - PER_DB * room.h * (1.0 + 9.0 * s.get("bump"));
    let age = Pos::new(scale.x(end_of(|f| tone(s, s.get("age"), f))), zero(room) + PER_DB * DOWN * room.h);
    vec![
        Dot { at: Pos::new(scale.x(hump_at(s)), y), hint: "drag up: more of the hump in the lows" },
        Dot { at: age, hint: "drag left: older heads and tape" },
    ]
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    let room = tone_room(rect);
    let turned = if which == 0 {
        s.turned("bump", (((zero(room) - to.y) / (PER_DB * room.h) - 1.0) / 9.0).clamp(0.0, 1.0))
    } else {
        let scale = Scale::new(room);
        s.turned("age", age_for(|age| scale.x(end_of(|f| tone(s, age, f))), to.x))
    };
    turned.into_iter().collect()
}
