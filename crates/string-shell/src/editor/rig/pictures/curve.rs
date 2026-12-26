//! The desk: what a channel, the big knob, a direct box and the octave below do to the sound, and the
//! mixer's fader.

use super::*;
use crate::editor::widgets;
use dsp_kit::spec::Shape;
use std::f32::consts::TAU;

/// Where the stepped knob cuts, in Hz; 0 is off. The device has them only as the words on its scale.
pub(super) fn contact(s: &Scene) -> f32 {
    contacts(s).get(s.get("highpass") as usize).copied().unwrap_or(0.0)
}

fn contacts(s: &Scene) -> Vec<f32> {
    let Some(Shape::Choice(labels)) = s.model.knob("highpass").map(|k| s.model.knobs[k].shape) else { return Vec::new() };
    let hz = |label: &str| {
        let (number, unit) = label.split_once(' ')?;
        number.parse::<f32>().ok().map(|v| if unit == "kHz" { 1000.0 * v } else { v })
    };
    labels.iter().map(|label| hz(label).unwrap_or(0.0)).collect()
}

/// The contact next to a frequency; off below all of them.
pub(super) fn nearest(s: &Scene, hz: f32) -> f32 {
    let off = |v: f32| ((if v > 0.0 { v } else { 35.0 }).ln() - hz.max(1.0).ln()).abs();
    let all = contacts(s);
    (0..all.len()).min_by(|a, b| off(all[*a]).total_cmp(&off(all[*b]))).unwrap_or(0) as f32
}

/// How far the line of the direct box is lifted by its level: all of the knob fits into the picture.
fn lift(s: &Scene) -> f32 {
    let most = s.model.knob("level").map_or(1.0, |k| s.model.knobs[k].max.abs().max(s.model.knobs[k].min.abs()));
    (10.0 / most.max(1.0)).min(0.6)
}

fn tone(s: &Scene, f: f32) -> f32 {
    match s.model.key {
        "console" => {
            let band = if s.get("voice") >= 0.5 { hump(f, 180.0, 2.0, 1.4) + low_pass(f, 7500.0) } else { hump(f, 900.0, 1.0, 1.5) };
            band + high_pass(f, s.get("lowcut").max(21.0) * 0.9) + low_shelf(f, 130.0, s.get("low"))
                + hump(f, s.get("mid_hz"), s.get("mid"), 0.9) + high_shelf(f, 4500.0, s.get("high"))
        }
        "big_knob" => {
            let hz = contact(s);
            let cut = if hz > 0.0 { high_pass(f, hz) + hump(f, 1.2 * hz, 2.5, 0.5) } else { 0.0 };
            cut + low_pass(f, s.get("lowpass"))
        }
        // The turn of the lows around the resonance of the speaker beside it.
        _ => s.get("level") * lift(s) + hump(f, s.get("turn"), 5.0, 0.7),
    }
}

/// Pixels of a decibel, as a share of the height.
fn per_db(s: &Scene) -> f32 {
    if s.model.key == "console" { 0.0265 } else { 0.03 }
}

fn zero(s: &Scene, room: Rect) -> f32 {
    room.y + room.h * if s.model.key == "big_knob" { 0.32 } else { 0.5 }
}

/// A note and what is filled in an octave below it.
fn draw_below(p: &mut Painter, rect: Rect, s: &Scene, count: usize) {
    let run = if s.m.sounds { (0.8 * s.m.reel).fract() } else { 0.0 };
    let wave = |rounds: f32, high: f32| -> Vec<Pos> {
        (0..=count)
            .map(|i| {
                let t = i as f32 / count as f32;
                Pos::new(rect.x + t * rect.w, rect.center().y - high * (TAU * (rounds * t + run * rounds / 2.0)).sin())
            })
            .collect()
    };
    let amount = s.get("amount");
    let below = wave(2.0, (0.06 + 0.42 * amount) * rect.h);
    let mut area = below.clone();
    area.extend([Pos::new(rect.right(), rect.center().y), Pos::new(rect.x, rect.center().y)]);
    p.polygon(&area, s.accent().alpha(0.15 + 0.25 * s.light()));
    p.polyline(&wave(4.0, 0.24 * rect.h), 1.6, s.ink(s.t.text_dim));
    p.polyline(&below, if rect.h > 60.0 { 3.0 } else { 2.2 }, s.accent());
}

/// The fader and the way between left and right.
fn draw_mixer(p: &mut Painter, rect: Rect, s: &Scene) {
    let (track, side) = mixer_rails(rect);
    let big = rect.h > 60.0;
    let wide = if big { 5.0 } else { 3.0 };
    for (rail, along) in [(track, s.share("level")), (side, s.share("side"))] {
        p.rrect(Rect::new(rail.x, rail.y - 0.5 * wide, rail.w, wide), 0.5 * wide, s.t.control);
        let from: f32 = if rail == side { 0.5 } else { 0.0 };
        let (a, b) = (rail.x + from.min(along) * rail.w, rail.x + from.max(along) * rail.w);
        p.rrect(Rect::new(a, rail.y - 0.5 * wide, (b - a).max(0.5), wide), 0.5 * wide, if rail == side { s.second() } else { s.accent() });
        let cap = Rect::new(rail.x + along * rail.w - 1.4 * wide, rail.y - 2.0 * wide, 2.8 * wide, 4.0 * wide);
        if !big {
            p.rrect(cap, 1.5, s.ink(s.t.text));
            p.vline(cap.center().x, cap.y + 1.0, cap.bottom() - 1.0, s.t.panel);
        }
    }
    if big {
        let words = [(track, "Level", ""), (side, "Left", "Right")];
        for (rail, a, b) in words {
            caption(p, Pos::new(rail.x, rail.y - 16.0), a, Align::Left, s.t.text_dim);
            caption(p, Pos::new(rail.right(), rail.y - 16.0), b, Align::Right, s.t.text_dim);
        }
    }
    // Two lamps for what comes out.
    let light = s.light();
    let r = if big { 5.0 } else { 2.2 };
    for (i, y) in [0.0, 1.0].into_iter().enumerate() {
        let part = (1.0 - (2.0 * s.share("side") - 1.0) * if i == 0 { 1.0 } else { -1.0 }).clamp(0.0, 1.0);
        let at = Pos::new(rect.right() - r - 1.0, rect.center().y + (y - 0.5) * 4.0 * r);
        p.circle(at, r, s.t.control.mix(s.t.accent2, light * part));
    }
}

fn mixer_rails(rect: Rect) -> (Rect, Rect) {
    let w = rect.w * 0.86;
    (Rect::new(rect.x + 4.0, rect.y + 0.3 * rect.h, w - 6.0, 0.0), Rect::new(rect.x + 4.0, rect.y + 0.78 * rect.h, w - 6.0, 0.0))
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    match s.model.key {
        "weight" => draw_below(p, rect, s, 40),
        "mixer" => draw_mixer(p, rect, s),
        _ => {
            let zero = zero(s, rect);
            if s.model.key != "big_knob" {
                p.hline(rect.x, rect.right(), zero, s.t.control);
            }
            let points = Scale::new(rect).curve(rect, zero, per_db(s) * rect.h, 40, |f| tone(s, f));
            widgets::curve(p, &points, rect.bottom(), s.accent().mix(Color::WHITE, 0.25 * s.light()));
        }
    }
}

fn room(rect: Rect) -> Rect {
    Rect::new(rect.x + 12.0, rect.y + 14.0, rect.w - 24.0, rect.h - 30.0)
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    well(p, rect, s, "");
    let room = room(rect);
    match s.model.key {
        "weight" => return draw_below(p, room, s, 160),
        "mixer" => return draw_mixer(p, room.inset_xy(24.0, 8.0), s),
        _ => {}
    }
    let scale = Scale::new(room);
    let zero = zero(s, room);
    let points = scale.curve(room, zero, per_db(s) * room.h, 120, |f| tone(s, f));
    scale.lines(p, Rect::new(rect.x, rect.y + 4.0, rect.w, rect.h - 8.0), s.t, &points);
    p.hline(room.x, room.right(), zero, s.t.border);
    widgets::curve(p, &points, rect.bottom() - 2.0, s.accent().mix(Color::WHITE, 0.2 * s.light()));
    if s.model.key == "console" {
        // Up to here nothing gets through.
        let cut = scale.x(s.get("lowcut"));
        p.rect(Rect::new(room.x, rect.y + 4.0, cut - room.x, rect.h - 8.0), s.t.well.alpha(0.55));
        p.vline(cut, rect.y + 8.0, room.bottom(), s.t.text_faint);
    }
}

/// Where the shelves of the desk are taken hold of.
const LOW: f32 = 60.0;
const HIGH: f32 = 9000.0;

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = room(rect);
    let scale = Scale::new(room);
    let y = |db: f32| (zero(s, room) - per_db(s) * room.h * db).clamp(room.y, room.bottom());
    match s.model.key {
        "console" => vec![
            Dot { at: Pos::new(scale.x(LOW), y(s.get("low"))), hint: "drag up: more bottom" },
            Dot { at: Pos::new(scale.x(s.get("mid_hz")), y(s.get("mid"))), hint: "up: more of it  \u{b7}  sideways: where" },
            Dot { at: Pos::new(scale.x(HIGH), y(s.get("high"))), hint: "drag up: more top" },
            Dot { at: Pos::new(scale.x(s.get("lowcut")), room.bottom() - 5.0), hint: "drag right: cuts the lows" },
        ],
        "big_knob" => vec![
            Dot { at: Pos::new(scale.x(contact(s).max(35.0)), zero(s, room)), hint: "drag sideways: the stepped high-pass" },
            Dot { at: Pos::new(scale.x(s.get("lowpass")), zero(s, room) + 0.09 * room.h), hint: "drag left: takes the top off" },
        ],
        "weight" => {
            let up = (0.06 + 0.42 * s.get("amount")) * room.h;
            vec![Dot { at: Pos::new(room.x + 0.125 * room.w, room.center().y - up), hint: "drag up: more of the octave below" }]
        }
        "mixer" => {
            let (level, side) = mixer_rails(room.inset_xy(24.0, 8.0));
            let on = |rail: Rect, key: &str| Pos::new(rail.x + s.share(key) * rail.w, rail.y);
            vec![Dot { at: on(level, "level"), hint: "drag sideways: level" }, Dot { at: on(side, "side"), hint: "drag sideways: left or right" }]
        }
        _ => {
            let turn = s.get("turn");
            vec![Dot { at: Pos::new(scale.x(turn), y(tone(s, turn))), hint: "sideways: the speaker beside it  \u{b7}  up: louder" }]
        }
    }
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    let room = room(rect);
    let scale = Scale::new(room);
    let hz = scale.hz(to.x);
    let db = (zero(s, room) - to.y) / (per_db(s) * room.h);
    let held = |key: &str, v: f32| s.model.knob(key).map(|k| (k, v.clamp(s.model.knobs[k].min, s.model.knobs[k].max)));
    let (one, two) = match (s.model.key, which) {
        ("console", 0) => (held("low", db), None),
        ("console", 1) => (held("mid", db), held("mid_hz", hz)),
        ("console", 2) => (held("high", db), None),
        ("console", _) => (held("lowcut", hz), None),
        ("big_knob", 0) => (s.turned("highpass", nearest(s, hz)), None),
        ("big_knob", _) => (held("lowpass", hz), None),
        ("weight", _) => (s.turned("amount", (((room.center().y - to.y) / room.h - 0.06) / 0.42).clamp(0.0, 1.0)), None),
        ("mixer", _) => {
            let (level, side) = mixer_rails(room.inset_xy(24.0, 8.0));
            let (rail, key) = if which == 0 { (level, "level") } else { (side, "side") };
            (s.turned_to(key, (to.x - rail.x) / rail.w), None)
        }
        _ => (held("turn", hz), held("level", s.get("level") + (db - tone(s, s.get("turn"))) / lift(s))),
    };
    one.into_iter().chain(two).collect()
}
