//! The spring tank: springs that shake, and how long they ring.

use super::*;

/// One spring from hook to hook, `coils` turns of it, shaking.
fn spring(p: &mut Painter, a: Pos, w: f32, r: f32, coils: usize, s: &Scene, nth: usize) {
    let shake = s.m.shake * r * 0.9;
    // Every spring at a speed of its own, so that they never move as one.
    let phase = s.m.shake * 31.0 + nth as f32 * 2.1;
    let mut points = vec![a, Pos::new(a.x + 0.03 * w, a.y)];
    for i in 0..=2 * coils {
        let t = i as f32 / (2 * coils) as f32;
        let up = if i % 2 == 0 { -1.0 } else { 1.0 };
        let wave = shake * (phase + t * 9.0).sin() * (std::f32::consts::PI * t).sin();
        points.push(Pos::new(a.x + (0.05 + 0.9 * t) * w, a.y + up * r * (0.85 + 0.15 * (phase + 5.0 * t).sin() * s.m.shake) + wave));
    }
    points.extend([Pos::new(a.x + 0.97 * w, a.y), Pos::new(a.x + w, a.y)]);
    let color = s.second().mix(s.ink(s.t.text), 0.35 * s.get("tone") + 0.35 * s.m.shake);
    let width = if r > 9.0 { 1.9 } else { 1.3 };
    if s.m.shake > 0.05 && r > 9.0 {
        p.polyline(&points, 6.0, color.alpha(0.16 * s.m.shake));
    }
    p.polyline(&points, width, color);
    for x in [a.x, a.x + w] {
        p.circle(Pos::new(x, a.y), width + 0.8, s.ink(s.t.text_dim));
    }
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    let coils = (rect.w / 7.0) as usize;
    let r = (0.15 * rect.h).min(6.0);
    for (i, y) in [0.28, 0.74].into_iter().enumerate() {
        spring(p, Pos::new(rect.x + 1.0, rect.y + y * rect.h), rect.w - 2.0, r, coils.max(3), s, i);
    }
}

fn room(rect: Rect) -> Rect {
    rect.inset_xy(16.0, 12.0)
}

/// How far along the tail ends.
fn tail(s: &Scene) -> f32 {
    0.15 + 0.8 * s.share("decay")
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    well(p, rect, s, "");
    let room = room(rect);
    // The sound of one splash: up at once, and out as long as they ring.
    let floor = room.bottom();
    let end = room.x + tail(s) * room.w;
    let points: Vec<Pos> = (0..=40)
        .map(|i| {
            let t = i as f32 / 40.0;
            Pos::new(room.x + t * (end - room.x), floor - room.h * (-3.2 * t).exp() * (1.0 - t.powi(6)))
        })
        .collect();
    let mut area = points.clone();
    area.push(Pos::new(room.x, floor));
    let glow = 0.10 + 0.25 * s.light();
    p.polygon_gradient(&area, (room.y, floor), s.second().alpha(glow + 0.12), s.second().alpha(0.03));
    let drip = s.get("drip");
    for i in 0..3 {
        // Two that are alike and one that is not.
        let y = room.y + room.h * [0.2, 0.5, 0.8][i];
        spring(p, Pos::new(room.x + 4.0, y), room.w - 8.0, room.h * (0.06 + 0.055 * drip), [38, 44, 31][i] - (12.0 * drip) as usize, s, i);
    }
    caption(p, Pos::new(rect.right() - 12.0, rect.y + 11.0), "click: kick it", Align::Right, s.t.text_dim);
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = room(rect);
    let at = Pos::new(room.x + tail(s) * room.w, room.bottom() - (0.1 + 0.8 * s.get("drip")) * room.h);
    vec![Dot { at, hint: "sideways: how long they ring  \u{b7}  up: wetter splashes" }]
}

pub fn pull(rect: Rect, s: &Scene, _: usize, to: Pos) -> Turned {
    let room = room(rect);
    let decay = s.turned_to("decay", ((to.x - room.x) / room.w - 0.15) / 0.8);
    let drip = s.turned("drip", (((room.bottom() - to.y) / room.h - 0.1) / 0.8).clamp(0.0, 1.0));
    decay.into_iter().chain(drip).collect()
}
