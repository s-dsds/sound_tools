//! The spring tank: three springs between their hooks, that shake with what goes through them. A press is a
//! boot against them, harder further down; the dot is how long they ring.

use super::*;
use std::f32::consts::{PI, TAU};

/// Points of one turn of a spring.
const FINE: usize = 16;

struct Spring {
    /// Its two hooks are at one height.
    x0: f32,
    x1: f32,
    y: f32,
    r: f32,
    turns: usize,
}

/// The room for the springs, and the floor on which the ringing is drawn.
fn parts(rect: Rect) -> (Rect, Rect) {
    let mut springs = rect;
    let floor = springs.take_bottom((0.24 * rect.h).clamp(10.0, 74.0));
    (springs, floor)
}

fn springs(rect: Rect) -> [Spring; 3] {
    let (room, _) = parts(rect);
    let r = (0.115 * room.h).min(0.11 * room.w).max(1.0);
    std::array::from_fn(|i| {
        // As close as in a tank.
        let turns = [1.0, 1.2, 0.88][i] * (room.w / (0.72 * r)).clamp(9.0, 40.0);
        Spring { x0: room.x + 6.0, x1: room.right() - 6.0, y: room.y + room.h * [0.2, 0.5, 0.8][i], r: r * [1.0, 0.82, 1.12][i], turns: turns as usize }
    })
}

/// How far it is off its place at 0..=1 of its length: waves that run along it and come back.
fn off(act: &Act, spring: &Spring, nth: usize, along: f32) -> f32 {
    let shake = if act.s.on { act.s.m.shake } else { 0.0 };
    let clock = act.s.m.reel * [9.0, 11.5, 7.4][nth] + act.s.m.shake * 21.0;
    let wave = (TAU * (1.5 * along - 0.31 * clock)).sin() + 0.6 * (TAU * (2.6 * along + 0.43 * clock) + nth as f32).sin();
    0.62 * spring.r * shake * (PI * along).sin() * wave
}

fn draw_spring(p: &mut Painter, act: &Act, spring: &Spring, nth: usize) {
    let (s, t) = (&act.s, act.s.t);
    let light = if s.on { lit(s.m.output).max(0.8 * s.m.shake) } else { 0.0 };
    let steps = spring.turns * FINE;
    let w = spring.x1 - spring.x0;
    let lean = 0.55 * spring.r;
    let point = |i: usize| {
        let along = i as f32 / steps as f32;
        let (sin, cos) = (TAU * i as f32 / FINE as f32).sin_cos();
        let pitch = lean + along * (w - 2.0 * lean);
        Pos::new(spring.x0 + pitch - lean * cos, spring.y + off(act, spring, nth, along) - spring.r * sin)
    };
    let steel = s.ink(t.text_dim).mix(s.accent(), 0.25 + 0.75 * light);
    // The far side of each turn first, then the near one over it.
    for near in [false, true] {
        for turn in 0..=spring.turns {
            // Up on this side of the coil, down again behind it.
            let from = (turn * FINE + if near { FINE / 2 } else { 0 }).saturating_sub(FINE / 4);
            let half: Vec<Pos> = (from..=(from + FINE / 2).min(steps)).map(point).collect();
            if near {
                if light > 0.1 {
                    p.polyline(&half, 7.0, s.accent().alpha(0.12 * light));
                }
                p.polyline(&half, 2.2, shining(steel, light));
            } else {
                p.polyline(&half, 1.5, steel.mix(t.bg, 0.45).alpha(0.5 + 0.4 * light));
            }
        }
    }
    for x in [spring.x0, spring.x1] {
        p.circle(Pos::new(x, spring.y), 3.0, s.ink(t.text_dim));
    }
}

/// How far along the floor the ringing goes.
fn tail(s: &Scene) -> f32 {
    0.12 + 0.82 * s.share("decay")
}

/// What is pulled up: how much of it there is where the dry sound goes through the box too, else how wet it is.
fn upward(s: &Scene) -> &'static str {
    if s.get("mix") < 0.995 { "mix" } else { "drip" }
}

pub fn draw(p: &mut Painter, rect: Rect, act: &Act) {
    let (s, t) = (&act.s, act.s.t);
    let (_, floor) = parts(rect);
    // One splash: there at once, and gone when they have rung out.
    let (end, up) = (floor.x + tail(s) * floor.w, (0.18 + 0.72 * s.get(upward(s))) * floor.h);
    let points: Vec<Pos> = (0..=36)
        .map(|i| {
            let x = i as f32 / 36.0;
            Pos::new(floor.x + x * (end - floor.x), floor.bottom() - up * (1.0 - x.powi(3)).max(0.0).sqrt() * (1.0 - 0.45 * x))
        })
        .collect();
    let light = if s.on { lit(s.m.output) } else { 0.0 };
    let mut area = points.clone();
    area.push(Pos::new(floor.x, floor.bottom()));
    p.polygon_gradient(&area, (floor.y, floor.bottom()), s.accent().alpha(0.22 + 0.45 * light), s.accent().alpha(0.03));
    p.polyline(&points, 1.6, s.accent().alpha(0.55 + 0.45 * light));
    p.hline(floor.x, floor.right(), floor.bottom(), t.border);
    for (nth, spring) in springs(rect).iter().enumerate() {
        draw_spring(p, act, spring, nth);
    }
}

pub fn dots(rect: Rect, act: &Act) -> Vec<Dot> {
    let s = act.at_rest();
    let (_, floor) = parts(rect);
    let at = Pos::new(floor.x + tail(&s) * floor.w, floor.bottom() - (0.18 + 0.72 * s.get(upward(&s))) * floor.h);
    let hint = if upward(&s) == "mix" { "sideways: how long they ring  \u{b7}  up: how much of them" } else { "sideways: how long they ring  \u{b7}  up: wetter" };
    vec![Dot { at, hint }]
}

pub fn pull(rect: Rect, act: &Act, _: usize, to: Pos) -> Turned {
    let s = act.at_rest();
    let (_, floor) = parts(rect);
    let decay = s.turned_to("decay", ((to.x - floor.x) / floor.w.max(1.0) - 0.12) / 0.82);
    let up = (((floor.bottom() - to.y) / floor.h.max(1.0) - 0.18) / 0.72).clamp(0.0, 1.0);
    // Not all the way: past that it would be another knob in the middle of a pull.
    let up = if upward(&s) == "mix" { up.min(0.99) } else { up };
    decay.into_iter().chain(s.turned(upward(&s), up)).collect()
}
