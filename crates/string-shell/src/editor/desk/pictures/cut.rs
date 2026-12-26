//! What takes a part of the sound away: the corner of the big knob, dragged along its steps, and the three
//! bands of the isolator, pulled up and down and killed. What is left is light, what is gone is dark.

use super::*;
use crate::editor::rig::pictures::curve::{contact, contacts, nearest};
use crate::editor::rig::pictures::{high_pass, hump, low_pass, Scale};

const KEYS: [&str; 3] = ["low", "mid", "high"];
const KILLS: [&str; 3] = ["kill_low", "kill_mid", "kill_high"];
const NAMES: [&str; 3] = ["Bass", "Middle", "Top"];
/// Pixels of a decibel, as a share of the height.
const DB: f32 = 0.026;

fn has_bands(s: &Scene) -> bool {
    s.model.knob("kill_low").is_some()
}

pub fn draw(p: &mut Painter, rect: Rect, act: &Act) {
    if has_bands(&act.s) { bands(p, rect, act) } else { corner(p, rect, act) }
}

// ---- the big knob --------------------------------------------------------------------------------------

fn room(rect: Rect) -> Rect {
    Rect::new(rect.x, rect.y + 4.0, rect.w, (rect.h - 24.0).max(4.0))
}

fn zero(room: Rect) -> f32 {
    room.y + 0.24 * room.h
}

fn tone(s: &Scene, f: f32) -> f32 {
    let hz = contact(s);
    let cut = if hz > 0.0 { high_pass(f, hz) + hump(f, 1.2 * hz, 2.5, 0.5) } else { 0.0 };
    cut + s.model.knob("lowpass").map_or(0.0, |_| low_pass(f, s.get("lowpass")))
}

fn corner(p: &mut Painter, rect: Rect, act: &Act) {
    let (s, t) = (&act.s, act.s.t);
    let room = room(rect);
    let scale = Scale::new(room);
    let points = scale.curve(room, zero(room), DB * room.h, 90, |f| tone(s, f));
    let (into, out) = if s.on { (lit(s.m.input), lit(s.m.output)) } else { (0.0, 0.0) };
    // What came in, and is gone.
    let mut gone = points.clone();
    gone.extend([Pos::new(room.right(), zero(room)), Pos::new(room.x, zero(room))]);
    p.polygon_gradient(&gone, (zero(room), room.bottom()), t.text_dim.alpha(0.04 + 0.14 * into), t.text_dim.alpha(0.02));
    for hz in [100.0, 1000.0, 10_000.0] {
        p.vline(scale.x(hz), room.y, room.bottom(), t.border.alpha(0.55));
    }
    let mut left = points.clone();
    left.extend([Pos::new(room.right(), room.bottom()), Pos::new(room.x, room.bottom())]);
    let color = s.accent();
    p.polygon_gradient(&left, (room.y, room.bottom()), color.alpha(0.20 + 0.55 * out), color.alpha(0.03 + 0.10 * out));
    p.polyline(&points, 9.0, color.alpha(0.10 + 0.16 * out));
    p.polyline(&points, 2.4, color.mix(Color::WHITE, 0.4 * out));
    // The steps of the knob along the floor.
    let here = contact(s);
    for hz in contacts(s) {
        let on = hz == here;
        let x = scale.x(if hz > 0.0 { hz } else { 32.0 });
        p.circle(Pos::new(x, room.bottom() + 8.0), if on { 3.6 } else { 2.0 }, if on { color } else { t.text_faint });
    }
}

// ---- the isolator --------------------------------------------------------------------------------------

fn columns(rect: Rect) -> [Rect; 3] {
    let mut inner = rect;
    inner.take_bottom(20.0);
    let w = inner.w.min(330.0);
    let inner = inner.centered(w, inner.h);
    std::array::from_fn(|i| inner.column(i, 3, (0.05 * w).clamp(4.0, 14.0)))
}

/// The light of a band, and the word under it that kills it.
fn parts(column: Rect) -> (Rect, Rect) {
    let mut bar = column;
    let word = bar.take_bottom(24.0);
    bar.take_bottom(8.0);
    (bar, word)
}

fn is_killed(s: &Scene, i: usize) -> bool {
    s.get(KILLS[i]) >= 0.5
}

fn bands(p: &mut Painter, rect: Rect, act: &Act) {
    let (s, t) = (&act.s, act.s.t);
    let light = if s.on { lit(s.m.output) } else { 0.0 };
    let color = s.accent();
    for (i, column) in columns(rect).into_iter().enumerate() {
        let (bar, word) = parts(column);
        let dead = is_killed(s, i);
        p.rrect(bar, 6.0, t.panel);
        let h = s.get(KEYS[i]).clamp(0.0, 1.0) * bar.h;
        let full = Rect::new(bar.x, bar.bottom() - h, bar.w, h);
        if h > 1.0 && !dead {
            p.rrect_gradient(full, 6.0f32.min(0.5 * h), color.mix(Color::WHITE, 0.35 * light).alpha(0.45 + 0.55 * light), color.alpha(0.14 + 0.3 * light));
        } else if h > 1.0 {
            p.rrect_stroke(full.inset(0.6), 6.0f32.min(0.5 * h), 1.2, t.text_faint);
        }
        // As loud as it came in.
        p.hline(bar.x, bar.right(), bar.center().y, t.bg);
        p.rrect(word, 6.0, if dead { t.danger } else { t.control });
        let style = Text::new(if word.w > 46.0 { 11.5 } else { 10.0 }, if dead { t.bg } else { t.text }).align(Align::Center);
        p.text_in(word, if dead { "Killed" } else { NAMES[i] }, if dead { style.bold() } else { style });
    }
    // The stepped high-pass in front of it, a dot for each of its steps.
    let here = s.get("highpass");
    for (i, x) in steps(rect, s).into_iter().enumerate() {
        let on = i as f32 == here;
        p.circle(Pos::new(x, rect.bottom() - 8.0), if on { 4.0 } else { 2.2 }, if on { color } else { t.text_faint });
    }
}

/// Where the steps of the knob under the bands are.
fn steps(rect: Rect, s: &Scene) -> Vec<f32> {
    let all = contacts(s).len();
    let rail = rect.centered(rect.w.min(330.0) - 16.0, rect.h);
    (0..all).map(|i| rail.x + rail.w * i as f32 / (all.max(2) - 1) as f32).collect()
}

// ---- what is taken hold of -----------------------------------------------------------------------------

pub fn dots(rect: Rect, act: &Act) -> Vec<Dot> {
    let s = act.at_rest();
    if !has_bands(&s) {
        let room = room(rect);
        let scale = Scale::new(room);
        let mut dots = vec![Dot { at: Pos::new(scale.x(contact(&s).max(32.0)), zero(room)), hint: "sideways: takes away all below" }];
        if s.model.knob("lowpass").is_some() {
            let at = Pos::new(scale.x(s.get("lowpass")).min(room.right() - 2.0), zero(room) + 0.10 * room.h);
            dots.push(Dot { at, hint: "sideways: takes away all above" });
        }
        return dots;
    }
    let mut dots: Vec<Dot> = columns(rect)
        .into_iter()
        .enumerate()
        .map(|(i, column)| {
            let (bar, _) = parts(column);
            let hint = ["up and down: bass", "up and down: middle", "up and down: top"][i];
            Dot { at: Pos::new(bar.center().x, (bar.bottom() - s.get(KEYS[i]).clamp(0.0, 1.0) * bar.h).max(rect.y + 1.0)), hint }
        })
        .collect();
    if let Some(x) = steps(rect, &s).get(s.get("highpass") as usize) {
        dots.push(Dot { at: Pos::new(*x, rect.bottom() - 8.0), hint: "sideways: the big knob, takes away all below" });
    }
    dots
}

pub fn pull(rect: Rect, act: &Act, which: usize, to: Pos) -> Turned {
    let s = act.at_rest();
    if !has_bands(&s) {
        let hz = Scale::new(room(rect)).hz(to.x);
        let one = if which == 0 {
            s.turned("highpass", nearest(&s, hz))
        } else {
            s.model.knob("lowpass").map(|k| (k, hz.clamp(s.model.knobs[k].min, s.model.knobs[k].max)))
        };
        return one.into_iter().collect();
    }
    if which >= 3 {
        let all = steps(rect, &s);
        let off = |i: &usize| (all[*i] - to.x).abs();
        let near = (0..all.len()).min_by(|a, b| off(a).total_cmp(&off(b)));
        return near.and_then(|i| s.turned("highpass", i as f32)).into_iter().collect();
    }
    let (bar, _) = parts(columns(rect)[which]);
    s.turned(KEYS[which], ((bar.bottom() - to.y) / bar.h.max(1.0)).clamp(0.0, 1.0)).into_iter().collect()
}

/// The word under a band kills it, or brings it back.
pub fn tap(rect: Rect, act: &Act, at: Pos) -> Option<usize> {
    if !has_bands(&act.s) {
        return None;
    }
    let i = columns(rect).into_iter().position(|column| parts(column).1.contains(at))?;
    act.s.model.knob(KILLS[i])
}

