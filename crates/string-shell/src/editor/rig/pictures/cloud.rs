//! Rooms and the steel plate: the walls, and what comes back from them.

use super::*;
use std::f32::consts::TAU;

fn is_plate(s: &Scene) -> bool {
    s.model.key == "plate"
}

/// Numbers 0..=1 without any order, always the same ones.
fn chance(i: usize, salt: u32) -> f32 {
    let x = (i as u32).wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    let x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    ((x ^ (x >> 12)) >> 8) as f32 / (1 << 24) as f32
}

/// How dark the walls are, 0..=1.
fn soft(s: &Scene) -> f32 {
    if is_plate(s) { s.get("damper") } else { 1.0 - s.get("tone") }
}

/// The room from where one stands: the near wall is `rect`, the far one is smaller the larger the room.
fn draw_room(p: &mut Painter, rect: Rect, s: &Scene) {
    let wall = s.ink(s.t.text_dim);
    let deep = 0.72 - 0.5 * s.get("size");
    let far = Rect::new(rect.center().x - 0.5 * deep * rect.w, rect.y + (0.46 - 0.4 * deep) * rect.h, deep * rect.w, 0.8 * deep * rect.h);
    let light = s.light();
    let glow = s.second().mix(s.t.accent, 0.4 * light);
    p.rrect(far, 1.0, glow.alpha(0.10 + 0.10 * (1.0 - soft(s)) + 0.35 * light * s.get("mix").sqrt()));
    let corners = [
        (rect.x, rect.y, far.x, far.y), (rect.right(), rect.y, far.right(), far.y),
        (rect.x, rect.bottom(), far.x, far.bottom()), (rect.right(), rect.bottom(), far.right(), far.bottom()),
    ];
    let width = if rect.h > 60.0 { 1.6 } else { 1.1 };
    for (x0, y0, x1, y1) in corners {
        p.line(Pos::new(x0, y0), Pos::new(x1, y1), width, wall.alpha(0.6));
    }
    p.rrect_stroke(far, 1.0, width, wall);
    // Sound that runs from wall to wall: a ring for each time it comes back.
    let rings = 2 + (3.0 * s.share("decay")) as usize;
    let from = Pos::new(rect.center().x, rect.bottom() - (0.12 + 0.6 * s.get("distance") * (1.0 - deep) * 0.7) * rect.h);
    let run = if s.m.sounds { (s.m.reel * (1.6 - s.get("size"))).fract() } else { 0.5 };
    let most = 0.5 * rect.w;
    p.clipped(rect, |p| {
        for i in 0..rings {
            let t = (i as f32 + run) / rings as f32;
            let r = (0.12 + 0.88 * t) * most;
            let bright = (1.0 - t).powf(0.8) * (0.25 + 0.75 * light);
            p.arc(from, r, 1.08 * TAU / 2.0, 0.96 * TAU, width + 0.4, glow.alpha(0.75 * bright));
        }
    });
    p.circle(from, if rect.h > 60.0 { 4.5 } else { 2.4 }, s.accent());
}

/// A sheet of steel in its frame, and the waves on it.
fn draw_plate(p: &mut Painter, rect: Rect, s: &Scene) {
    let lean = 0.09 * rect.h;
    let (left, right) = (rect.x + 4.0, rect.right() - 4.0);
    let sheet = [(left, rect.y + lean), (right, rect.y), (right, rect.bottom() - lean), (left, rect.bottom())].map(|(x, y)| Pos::new(x, y));
    let steel = s.ink(s.t.text_dim);
    let light = s.light();
    p.polygon_shaded(&sheet, ui_kit::Shade::Along(sheet[0], sheet[2], steel.alpha(0.42), steel.alpha(0.12 + 0.2 * (1.0 - soft(s)))));
    let mut frame = sheet.to_vec();
    frame.push(sheet[0]);
    p.polyline(&frame, if rect.h > 60.0 { 1.8 } else { 1.2 }, steel);
    let centre = Pos::new(rect.x + 0.38 * rect.w, rect.center().y);
    let rings = 3 + (3.0 * s.share("decay")) as usize;
    let run = if s.m.sounds { (s.m.reel * 1.7).fract() } else { 0.5 };
    let inner = Rect::new(rect.x + 5.0, rect.y + lean, rect.w - 10.0, rect.h - 2.0 * lean);
    p.clipped(inner, |p| {
        for i in 0..rings {
            let t = (i as f32 + run) / rings as f32;
            let bright = (1.0 - t * (0.6 + 0.4 * soft(s))) * (0.22 + 0.78 * light);
            p.circle_stroke(centre, 3.0 + 0.62 * t * rect.w, 1.3, s.second().alpha(0.8 * bright.max(0.0)));
        }
    });
    p.circle(centre, if rect.h > 60.0 { 4.0 } else { 2.2 }, s.accent());
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    let rect = rect.centered(rect.w.min(2.1 * rect.h), rect.h);
    if is_plate(s) { draw_plate(p, rect, s) } else { draw_room(p, rect, s) }
}

fn time_room(rect: Rect) -> Rect {
    let (_, right) = halves(rect, 0.40);
    Rect::new(right.x + 14.0, right.y + 14.0, right.w - 28.0, right.h - 32.0)
}

/// Seconds across the picture.
const LONG: f32 = 4.4;

fn x_of(room: Rect, seconds: f32) -> f32 {
    room.x + room.w * (seconds / LONG).clamp(0.0, 1.0).sqrt()
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    let (left, right) = halves(rect, 0.40);
    well(p, left, s, "");
    well(p, right, s, "");
    let view = left.inset_xy(12.0, 10.0);
    let view = view.centered(view.w.min(2.2 * view.h), view.h);
    if is_plate(s) { draw_plate(p, view, s) } else { draw_room(p, view, s) }

    // What comes back, over time: the direct sound, single walls, then a cloud.
    let room = time_room(rect);
    let floor = room.bottom();
    for (seconds, word) in [(0.1, "0.1"), (0.5, "0.5"), (1.0, "1"), (2.0, "2"), (4.0, "4 s")] {
        let x = x_of(room, seconds);
        p.vline(x, room.y - 6.0, floor, s.t.border.alpha(0.5));
        caption(p, Pos::new(x, floor + 9.0), word, Align::Center, s.t.text_faint);
    }
    let (decay, wait) = (s.get("decay").max(0.05), wait(s));
    let wet = height(s);
    let light = 0.55 + 0.45 * s.light();
    let color = s.second();
    p.rrect(Rect::new(room.x - 2.0, room.y, 4.0, room.h), 2.0, s.ink(s.t.text));
    for i in 0..150 {
        // Sparse at first and dense later, as in a room.
        let t = ((i as f32 + chance(i, 1)) / 150.0).powf(0.75) * 1.25 * decay;
        let x = x_of(room, wait + t);
        if x >= room.right() {
            continue;
        }
        let fall = (-6.9 * 0.55 * t / decay).exp();
        let y = floor - wet * room.h * fall * chance(i, 2).powf(0.7);
        let size = 1.0 + 2.6 * chance(i, 3) * fall;
        let color = color.mix(s.ink(s.t.text), 0.35 * chance(i, 4) * (1.0 - soft(s)));
        p.circle(Pos::new(x, y.clamp(room.y, floor)), size, color.alpha(light * (0.35 + 0.6 * fall)));
    }
    let line: Vec<Pos> = (0..=50)
        .map(|i| {
            let t = 1.25 * decay * i as f32 / 50.0;
            Pos::new(x_of(room, wait + t), floor - wet * room.h * (-6.9 * 0.55 * t / decay).exp())
        })
        .collect();
    p.polyline(&line, 1.6, color.alpha(0.8));
}

/// Seconds until the first of it comes back.
fn wait(s: &Scene) -> f32 {
    if is_plate(s) { 1e-3 * s.get("predelay") } else { 0.004 + 0.03 * s.get("size") }
}

/// How high the cloud stands for its loudness.
fn height(s: &Scene) -> f32 {
    0.15 + 0.8 * s.get("mix").sqrt()
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = time_room(rect);
    let decay = s.get("decay");
    let at = Pos::new(x_of(room, wait(s) + decay).min(room.right()), room.bottom() - 0.06 * room.h);
    let mut dots = vec![Dot { at, hint: "drag sideways: how long it rings" }];
    if is_plate(s) {
        dots.push(Dot { at: Pos::new(x_of(room, wait(s)), room.bottom() - height(s) * room.h), hint: "sideways: how late  \u{b7}  up: louder" });
    } else {
        let at = Pos::new(room.x + 0.4 * s.get("size") * room.w, room.bottom() - height(s) * room.h);
        dots.push(Dot { at, hint: "sideways: size of the room  \u{b7}  up: louder" });
    }
    dots
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    let room = time_room(rect);
    let share = ((to.x - room.x) / room.w).clamp(0.0, 1.0);
    let seconds = LONG * share * share;
    let held = |key: &str, v: f32| s.model.knob(key).map(|k| (k, v.clamp(s.model.knobs[k].min, s.model.knobs[k].max)));
    if which == 0 {
        return held("decay", seconds - wait(s)).into_iter().collect();
    }
    let mix = ((((room.bottom() - to.y) / room.h - 0.15) / 0.8).max(0.0).powi(2)).min(1.0);
    let other = if is_plate(s) { held("predelay", 1e3 * seconds) } else { held("size", share / 0.4) };
    other.into_iter().chain(s.turned("mix", mix)).collect()
}
