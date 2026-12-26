//! Speakers: the cones of the box, how far they swing, and where the microphone stands.

use super::*;
use crate::editor::widgets;

/// Columns and rows of cones, and whether the box is a folded horn.
fn cones(key: &str) -> (usize, usize, bool) {
    match key {
        "cab_open212" | "cab_chime212" => (2, 1, false),
        "cab_open410" | "cab_closed412" | "cab_wall415" => (2, 2, false),
        "cab_bass810" => (4, 2, false),
        "cab_scoop18" => (2, 1, true),
        "cab_folded18" => (1, 1, true),
        _ => (1, 1, false),
    }
}

/// Centre and radius of every cone in a box that fills `rect`.
fn places(rect: Rect, key: &str) -> Vec<(Pos, f32)> {
    let (columns, rows, horn) = cones(key);
    let r = (0.5 * rect.h / rows as f32).min(0.5 * rect.w / columns as f32 / if horn { 1.7 } else { 1.0 });
    let (dx, dy) = (2.0 * r * if horn { 1.6 } else { 1.0 }, 2.0 * r);
    let first = Pos::new(rect.center().x - 0.5 * dx * (columns - 1) as f32, rect.center().y - 0.5 * dy * (rows - 1) as f32);
    (0..columns * rows).map(|i| (Pos::new(first.x + dx * (i % columns) as f32, first.y + dy * (i / columns) as f32), r - 1.5)).collect()
}

fn cone(p: &mut Painter, s: &Scene, c: Pos, r: f32) {
    let light = s.light();
    let metal = s.ink(s.t.text_dim);
    p.circle(c, r, s.t.control.mix(s.t.well, 0.45));
    if light > 0.0 {
        // The air in front of it.
        p.circle_shaded(c, r, ui_kit::Shade::Around(c, (0.2 * r, r), s.t.accent.alpha(0.55 * light), s.t.accent.alpha(0.0)));
    }
    p.circle_stroke(c, r, if r > 20.0 { 2.0 } else { 1.3 }, metal);
    // It swings: the ring in the middle comes forward.
    let swing = 1.0 + 0.16 * light;
    p.circle_stroke(c, 0.68 * r * swing, 1.1, metal.mix(s.t.accent, light));
    if r > 20.0 {
        p.circle_stroke(c, 0.86 * r, 1.0, metal.alpha(0.5));
        p.circle_stroke(c, 0.5 * r * swing, 1.0, metal.alpha(0.5));
    }
    p.circle(c, 0.3 * r * swing, metal.mix(s.t.accent, 0.25 + 0.75 * light));
}

/// The walls that a folded horn leads the sound around.
fn horn(p: &mut Painter, s: &Scene, c: Pos, r: f32) {
    let color = s.ink(s.t.text_faint);
    for side in [-1.0, 1.0] {
        let points: Vec<Pos> = (0..=10)
            .map(|i| {
                let t = i as f32 / 10.0;
                Pos::new(c.x + side * r * (1.08 + 0.5 * t * t), c.y + r * (0.95 - 1.9 * t))
            })
            .collect();
        p.polyline(&points, if r > 20.0 { 2.0 } else { 1.2 }, color);
    }
}

fn draw(p: &mut Painter, rect: Rect, s: &Scene) {
    for (c, r) in places(rect, s.model.key) {
        if cones(s.model.key).2 {
            horn(p, s, c, r);
        }
        cone(p, s, c, r);
    }
}

/// How far from the middle of its cone the microphone stands, for a cone of radius `r`.
fn off(s: &Scene, r: f32) -> f32 {
    s.get("mic") * 0.86 * r
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    draw(p, rect, s);
    if let Some((c, r)) = places(rect, s.model.key).first() {
        let at = Pos::new(c.x + off(s, *r), c.y);
        p.circle(at, 2.6, s.t.panel);
        p.circle(at, 1.8, s.second());
    }
}

fn front(rect: Rect) -> Rect {
    halves(rect, 0.52).0.inset(10.0)
}

fn tone_room(rect: Rect) -> Rect {
    let (_, right) = halves(rect, 0.52);
    Rect::new(right.x + 14.0, right.y + 20.0, right.w - 28.0, right.h - 34.0)
}

/// What the box and the place of the microphone leave of the sound.
fn tone(s: &Scene, age: f32, f: f32) -> f32 {
    let (low, top) = match s.model.key {
        "cab_folded18" => (38.0, 140.0),
        "cab_scoop18" => (40.0, 900.0),
        "cab_wall415" => (38.0, 2600.0),
        "cab_bass15" => (42.0, 2800.0),
        "cab_bass810" => (62.0, 3800.0),
        "cab_jazz12" => (75.0, 3200.0),
        _ => (85.0, 5200.0),
    };
    let edge = s.get("mic");
    high_pass(f, low) + low_pass(f, top * (1.35 - 0.75 * edge) * (1.0 - 0.45 * age)) + hump(f, low * 1.7, 4.0 + 2.0 * age, 0.6)
        + hump(f, 0.55 * top, 5.0 - 6.0 * edge, 0.7)
}

const PER_DB: f32 = 0.028;
const ZERO: f32 = 0.22;

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    let (left, right) = halves(rect, 0.52);
    well(p, left, s, "");
    well(p, right, s, "");
    draw(p, front(rect), s);
    if let Some((c, r)) = places(front(rect), s.model.key).first() {
        // The way the microphone can go.
        p.line(*c, Pos::new(c.x + 0.86 * r, c.y), 1.2, s.t.text.alpha(0.35));
    }
    let room = tone_room(rect);
    let scale = Scale::new(room);
    let points = scale.curve(room, room.y + ZERO * room.h, PER_DB * room.h, 70, |f| tone(s, s.get("age"), f));
    scale.lines(p, Rect::new(room.x, right.y + 4.0, room.w, right.h - 8.0), s.t, &points);
    widgets::curve(p, &points, right.bottom() - 2.0, s.second());
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let Some((c, r)) = places(front(rect), s.model.key).first().copied() else { return Vec::new() };
    let room = tone_room(rect);
    let at = Pos::new(Scale::new(room).x(end_of(|f| tone(s, s.get("age"), f))), room.y + (ZERO + PER_DB * DOWN) * room.h);
    vec![
        Dot { at: Pos::new(c.x + off(s, r), c.y), hint: "drag sideways: the microphone from the middle of the cone to its edge" },
        Dot { at, hint: "drag left: older" },
    ]
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    let turned = if which == 0 {
        places(front(rect), s.model.key).first().and_then(|(c, r)| s.turned("mic", ((to.x - c.x) / (0.86 * r)).clamp(0.0, 1.0)))
    } else {
        let scale = Scale::new(tone_room(rect));
        s.turned("age", age_for(|age| scale.x(end_of(|f| tone(s, age, f))), to.x))
    };
    turned.into_iter().collect()
}
