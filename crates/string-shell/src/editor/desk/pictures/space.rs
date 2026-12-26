//! Rooms and the steel plate, as the light that runs through them: how far it gets is how long they ring, and
//! how large the room is, one sees.

use super::*;
use std::f32::consts::TAU;

fn is_plate(s: &Scene) -> bool {
    s.model.key == "plate"
}

fn floor(rect: Rect) -> f32 {
    rect.bottom() - 8.0
}

/// 0..=1 for seconds of ringing, and where the dot of it is.
fn along(rect: Rect, s: &Scene) -> f32 {
    rect.x + (0.22 + 0.72 * s.share("decay")) * rect.w
}

pub fn draw(p: &mut Painter, rect: Rect, act: &Act) {
    if is_plate(&act.s) { plate(p, rect, act) } else { hall(p, rect, act) }
    // How long it rings, on the floor.
    let (s, t) = (&act.s, act.s.t);
    let (x, y) = (along(rect, s), floor(rect));
    p.hline(rect.x, rect.right(), y, t.border);
    p.rrect_gradient(Rect::new(rect.x, y - 1.5, x - rect.x, 3.0), 1.5, s.accent().alpha(0.9), s.accent().alpha(0.5));
}

/// The far wall: the smaller, the further away it is.
fn far_wall(room: Rect, s: &Scene) -> Rect {
    let deep = 0.70 - 0.56 * s.get("size").clamp(0.0, 1.0);
    let (w, h) = (deep * room.w, deep * room.h);
    Rect::new(room.center().x - 0.5 * w, room.y + 0.40 * (room.h - h), w, h)
}

fn between(a: Rect, b: Rect, t: f32) -> Rect {
    let m = |a: f32, b: f32| a + (b - a) * t;
    Rect::new(m(a.x, b.x), m(a.y, b.y), m(a.w, b.w), m(a.h, b.h))
}

/// A room from where one stands. The sound runs to the far wall and back again.
fn hall(p: &mut Painter, rect: Rect, act: &Act) {
    let (s, t) = (&act.s, act.s.t);
    let room = Rect::new(rect.x, rect.y, rect.w, rect.h - 22.0);
    let far = far_wall(room, s);
    let wall = s.ink(t.text_dim);
    let hard = s.get("tone");
    let light = if s.on { lit(s.m.output) } else { 0.0 };
    for (a, b) in [
        (Pos::new(room.x, room.y), Pos::new(far.x, far.y)),
        (Pos::new(room.right(), room.y), Pos::new(far.right(), far.y)),
        (Pos::new(room.x, room.bottom()), Pos::new(far.x, far.bottom())),
        (Pos::new(room.right(), room.bottom()), Pos::new(far.right(), far.bottom())),
    ] {
        p.line(a, b, 1.2, wall.alpha(0.35));
    }
    let color = s.accent();
    p.rrect_gradient(far, 2.0, color.alpha(0.08 + 0.42 * light), color.alpha(0.03 + 0.2 * light));
    // Every wall the sound has met since: later is further away and fainter.
    let decay = s.get("decay").max(0.05);
    let count = 9;
    for i in 0..=count {
        let way = i as f32 / count as f32;
        // As far apart in depth as they look.
        let place = 1.0 - (1.0 - way).powf(1.6);
        let ago = 0.9 * decay * way;
        let left = (-3.0 * way).exp();
        let bright = act.heard(ago, left);
        let rect = between(room, far, place);
        p.rrect_stroke(rect, 2.0, 1.2 + 1.8 * bright, wall.mix(color, 0.4 + 0.6 * bright).alpha(0.16 + 0.12 * hard + 0.7 * bright));
        if bright > 0.15 {
            p.rrect_stroke(rect, 2.0, 9.0, color.alpha(0.13 * bright));
        }
    }
}

/// Where a place on the plate is, 0..=1 across and down: it hangs at an angle.
fn on_plate(room: Rect, x: f32, y: f32) -> Pos {
    let lean = 0.10 * room.h;
    Pos::new(room.x + x * room.w, room.y + lean * (1.0 - x) + y * (room.h - lean * (1.0 + 0.6 * x)) + 0.6 * lean * x)
}

/// A sheet of steel, and the waves that run over it from where it is driven.
fn plate(p: &mut Painter, rect: Rect, act: &Act) {
    let (s, t) = (&act.s, act.s.t);
    let room = Rect::new(rect.x + 2.0, rect.y, rect.w - 4.0, rect.h - 24.0);
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| on_plate(room, x, y));
    let steel = s.ink(t.text_dim);
    let light = if s.on { lit(s.m.output) } else { 0.0 };
    p.polygon_shaded(&corners, ui_kit::Shade::Along(corners[0], corners[2], steel.alpha(0.26), steel.alpha(0.07)));
    p.polygon_shaded(&corners, ui_kit::Shade::Along(corners[3], corners[1], s.accent().alpha(0.03), s.accent().alpha(0.05 + 0.32 * light)));
    let decay = s.get("decay").max(0.1);
    let soft = s.get("damper");
    let color = s.accent();
    let count = 11;
    let (cx, cy) = (0.36, 0.52);
    p.clipped(room, |p| {
        for i in 1..=count {
            let way = i as f32 / count as f32;
            let bright = act.heard(0.55 * decay * way, (-(2.2 + 2.0 * soft) * way).exp());
            // A ring round where it is driven, as far as there is steel.
            let r = 0.05 + 0.72 * way;
            let ring: Vec<Pos> = (0..=60)
                .map(|k| {
                    let (sin, cos) = (TAU * k as f32 / 60.0).sin_cos();
                    on_plate(room, (cx + r * cos).clamp(0.0, 1.0), (cy + 1.25 * r * sin).clamp(0.0, 1.0))
                })
                .collect();
            if bright > 0.12 {
                p.polyline(&ring, 9.0, color.alpha(0.12 * bright));
            }
            p.polyline(&ring, 1.1 + 1.7 * bright, steel.mix(color, 0.3 + 0.7 * bright).alpha((0.22 - 0.10 * soft * way) + 0.75 * bright));
        }
    });
    let mut frame = corners.to_vec();
    frame.push(corners[0]);
    p.polyline(&frame, 1.6, steel.alpha(0.7));
    let driven = on_plate(room, cx, cy);
    p.circle(driven, 4.0 + 2.0 * light, shining(color, 0.4 + 0.6 * light));
}

/// What is pulled up: the size of a room, and how bright a plate is left.
fn height(s: &Scene) -> f32 {
    if is_plate(s) { 1.0 - s.get("damper") } else { s.get("size") }
}

pub fn dots(rect: Rect, act: &Act) -> Vec<Dot> {
    let s = act.at_rest();
    let y = floor(rect) - (0.10 + 0.78 * height(&s)) * (floor(rect) - rect.y);
    let hint = if is_plate(&s) { "sideways: how long it rings  \u{b7}  up: brighter" } else { "sideways: how long it rings  \u{b7}  up: larger" };
    vec![Dot { at: Pos::new(along(rect, &s), y), hint }]
}

pub fn pull(rect: Rect, act: &Act, _: usize, to: Pos) -> Turned {
    let s = act.at_rest();
    let decay = s.turned_to("decay", ((to.x - rect.x) / rect.w.max(1.0) - 0.22) / 0.72);
    let up = (((floor(rect) - to.y) / (floor(rect) - rect.y).max(1.0) - 0.10) / 0.78).clamp(0.0, 1.0);
    let other = if is_plate(&s) { s.turned("damper", 1.0 - up) } else { s.turned("size", up) };
    decay.into_iter().chain(other).collect()
}
