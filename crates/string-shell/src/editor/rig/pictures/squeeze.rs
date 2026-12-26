//! The compressor: a needle that says how much it holds back, and the line it holds the loud to.

use super::*;
use crate::editor::widgets;
use std::f32::consts::PI;

/// Decibels at the far end of the needle.
const MOST: f32 = 18.0;

fn meter(p: &mut Painter, c: Pos, r: f32, s: &Scene) {
    let angle = |db: f32| 1.18 * PI + 0.64 * PI * (1.0 - (-db / MOST).clamp(0.0, 1.0));
    let big = r > 40.0;
    let wide = if big { 3.0 } else { 2.0 };
    p.arc(c, r, angle(-MOST), angle(-8.0), wide, s.ink(s.t.danger).alpha(0.75));
    p.arc(c, r, angle(-7.6), angle(0.0), wide, s.t.control_hover);
    for db in [0.0, -3.0, -6.0, -9.0, -12.0, -15.0, -18.0] {
        let (sin, cos) = angle(db).sin_cos();
        let (a, b) = if big { (0.86, 0.95) } else { (0.82, 0.92) };
        p.line(Pos::new(c.x + a * r * cos, c.y + a * r * sin), Pos::new(c.x + b * r * cos, c.y + b * r * sin), 1.2, s.t.text_dim);
        if big && db as i32 % 6 == 0 {
            caption(p, Pos::new(c.x + 0.72 * r * cos, c.y + 0.72 * r * sin), &format!("{:.0}", -db), Align::Center, s.t.text_dim);
        }
    }
    let held = if s.on { s.m.held } else { 0.0 };
    let (sin, cos) = angle(held).sin_cos();
    p.line(c, Pos::new(c.x + 0.97 * r * cos, c.y + 0.97 * r * sin), if big { 2.4 } else { 1.7 }, s.accent());
    p.circle(c, if big { 5.0 } else { 3.0 }, s.ink(s.t.text));
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    let r = (0.98 * rect.h).min(0.52 * rect.w);
    meter(p, Pos::new(rect.center().x, rect.bottom() - 1.0), r, s);
}

/// Where the loud begins, as a share of the way up, and how flat the line is from there.
fn knee(s: &Scene) -> f32 {
    0.92 - 0.72 * s.get("amount")
}

/// What comes out for what goes in, 0..=1 each.
fn held(s: &Scene, x: f32) -> f32 {
    let (knee, flat) = (knee(s), 0.12 + 0.35 * (1.0 - s.get("amount")));
    // Bends softly around the knee.
    let soft = 0.12;
    let over = x - knee;
    let past = if over <= -soft { 0.0 } else if over >= soft { over } else { (over + soft).powi(2) / (4.0 * soft) };
    x - (1.0 - flat) * past
}

fn rooms(rect: Rect) -> [Rect; 3] {
    let (left, rest) = halves(rect, 0.34);
    let (middle, right) = halves(rest, 0.52);
    [left, middle, right]
}

fn room(rect: Rect) -> Rect {
    let [left, ..] = rooms(rect);
    Rect::new(left.x + 14.0, left.y + 14.0, left.w - 28.0, left.h - 28.0)
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    let [left, middle, right] = rooms(rect);
    [left, middle, right].into_iter().for_each(|r| well(p, r, s, ""));
    let room = room(rect);
    widgets::grid(p, room, 4, 4, s.t.border.alpha(0.45));
    p.line(Pos::new(room.x, room.bottom()), Pos::new(room.right(), room.y), 1.0, s.t.text_faint.alpha(0.5));
    let at = |x: f32| Pos::new(room.x + x * room.w, room.bottom() - held(s, x) * room.h);
    let points: Vec<Pos> = (0..=50).map(|i| at(i as f32 / 50.0)).collect();
    widgets::curve(p, &points, room.bottom(), s.accent());
    if s.on && s.m.input > 0.0 {
        let here = at(crate::editor::rig::alive::lit(s.m.input));
        widgets::glow(p, here, 13.0, s.accent());
        p.circle(here, 4.5, s.t.text);
    }
    let r = (0.78 * middle.h).min(0.46 * middle.w);
    meter(p, Pos::new(middle.center().x, middle.bottom() - 16.0), r, s);
    caption(p, Pos::new(middle.center().x + 12.0, middle.bottom() - 9.0), "dB held back", Align::Left, s.t.text_dim);
    // How it went: what was taken away hangs from the top.
    let hang = right.inset_xy(10.0, 12.0);
    let mut area = vec![Pos::new(hang.x, hang.y)];
    let trace = s.m.trace.iter().enumerate().map(|(i, db)| {
        let x = hang.x + hang.w * i as f32 / (s.m.trace.len() - 1) as f32;
        Pos::new(x, hang.y + hang.h * (-db / MOST).clamp(0.0, 1.0))
    });
    let line: Vec<Pos> = trace.collect();
    area.extend_from_slice(&line);
    area.push(Pos::new(hang.right(), hang.y));
    p.polygon(&area, s.accent().alpha(0.28));
    p.polyline(&line, 1.8, s.accent());
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = room(rect);
    let knee = knee(s);
    vec![Dot { at: Pos::new(room.x + knee * room.w, room.bottom() - held(s, knee) * room.h), hint: "drag down: evens out more" }]
}

pub fn pull(rect: Rect, s: &Scene, _: usize, to: Pos) -> Turned {
    let room = room(rect);
    let wanted = (room.bottom() - to.y) / room.h;
    let Some(k) = s.model.knob("amount") else { return Vec::new() };
    let mut trial = Scene { ..*s };
    // The knee sinks as the amount rises.
    let v = found(-wanted, |v| {
        trial.knobs[k] = v;
        -held(&trial, knee(&trial))
    });
    vec![(k, v)]
}
