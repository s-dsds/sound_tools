//! What sways: the tremolo's lamp, the notches of the phasers, two copies that drift apart.

use super::*;
use crate::editor::widgets;
use dsp_kit::rates::RATE_BEATS;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Pulse,
    Notches,
    Copies,
}

fn way(s: &Scene) -> Way {
    match s.model.key {
        "tremolo" => Way::Pulse,
        "swirl" => Way::Copies,
        _ => Way::Notches,
    }
}

/// Loudness at a moment of the pulse, 0..=1: smooth to chopped.
fn pulse(s: &Scene, t: f32) -> f32 {
    let wave = (TAU * t).cos();
    let hard = 1.0 + 14.0 * s.get("shape").powi(2);
    let shaped = (hard * wave).tanh() / hard.tanh();
    1.0 - s.get("depth") * (0.5 - 0.5 * shaped)
}

/// Pulses to be seen: more if they are quick.
fn pulses(s: &Scene) -> f32 {
    1.3 + 4.2 * quick(s)
}

/// Speed as 0..=1 of what the picture can show.
fn quick(s: &Scene) -> f32 {
    if way(s) != Way::Pulse {
        return s.share("rate");
    }
    let hz = RATE_BEATS.get(s.get("time") as usize).map_or(s.get("hz"), |b| s.bpm.clamp(5.0, 999.0) / 60.0 / *b as f32);
    share_of(hz)
}

const SLOW: f32 = 0.2;
const FAST: f32 = 16.0;

fn share_of(hz: f32) -> f32 {
    ((hz.max(1e-3) / SLOW).ln() / (FAST / SLOW).ln()).clamp(0.0, 1.0)
}

fn hz_of(share: f32) -> f32 {
    SLOW * (FAST / SLOW).powf(share.clamp(0.0, 1.0))
}

fn draw_pulse(p: &mut Painter, rect: Rect, s: &Scene, count: usize) {
    let y = |t: f32| rect.center().y - 0.46 * rect.h * pulse(s, t);
    let rounds = pulses(s);
    // The present moment stands in the middle, and the wave runs through it.
    let now = if s.m.sounds { s.m.turn } else { 0.0 };
    let point = |t: f32| Pos::new(rect.x + t * rect.w, y(now + rounds * (t - 0.5)));
    let points: Vec<Pos> = (0..=count).map(|i| point(i as f32 / count as f32)).collect();
    let mut area = points.clone();
    area.extend(points.iter().rev().map(|at| Pos::new(at.x, 2.0 * rect.center().y - at.y)));
    let color = s.accent();
    p.polygon(&area, color.alpha(0.16 + 0.2 * s.light()));
    p.polyline(&points, 2.0, color);
    let mirrored: Vec<Pos> = points.iter().map(|at| Pos::new(at.x, 2.0 * rect.center().y - at.y)).collect();
    p.polyline(&mirrored, 2.0, color.alpha(0.55));
    let light = pulse(s, now);
    let at = Pos::new(rect.center().x, rect.center().y);
    let r = (0.16 * rect.h).min(9.0);
    if s.m.sounds && s.on {
        widgets::glow(p, at, 2.4 * r, s.second().alpha(light));
    }
    p.circle(at, r, s.second().mix(s.t.well, 1.0 - 0.9 * light));
}

/// Where the sweep is now: -1..=1.
fn swing(s: &Scene) -> f32 {
    if s.m.sounds && s.on { (TAU * s.m.turn).sin() } else { 0.0 }
}

/// The comb of a phaser as heights 0..=1; `notches` of them around the middle, which sweeps.
fn comb(s: &Scene, octave: f32) -> f32 {
    let deep = s.get("mix");
    let depth = 4.0 * deep * (1.0 - deep);
    let notches = if s.model.key == "phaser12" { 6 } else if s.get("voice") >= 0.5 { 4 } else { 2 };
    let sharp = 0.38 - 0.2 * s.get("feedback");
    let first = -0.5 * (notches - 1) as f32;
    let apart = if notches > 4 { 0.95 } else { 1.35 };
    let dip = (0..notches).map(|i| ((octave - apart * (first + i as f32)) / sharp).powi(2)).fold(f32::MAX, f32::min);
    let ridge = 0.12 * s.get("feedback");
    0.82 + ridge * (1.0 - (-0.4 * dip).exp()) - 0.78 * depth * (-dip).exp()
}

/// The middle of the sweep in octaves over 100 Hz, and how far it goes to each side.
fn middle(s: &Scene) -> (f32, f32) {
    let hz = if s.model.knob("center").is_some() { s.get("center") } else { 800.0 };
    ((hz.max(1.0) / 50.0).log2(), 1.5 * s.get("depth"))
}

/// Octaves in the picture, from 50 Hz.
const SPAN: f32 = 8.0;

fn draw_notches(p: &mut Painter, rect: Rect, s: &Scene, count: usize) {
    let (middle, far) = middle(s);
    let now = middle + far * swing(s);
    let points: Vec<Pos> = (0..=count)
        .map(|i| {
            let t = i as f32 / count as f32;
            Pos::new(rect.x + t * rect.w, rect.bottom() - rect.h * comb(s, SPAN * t - now))
        })
        .collect();
    // As far as it sweeps.
    let x = |octave: f32| (rect.x + rect.w * octave / SPAN).clamp(rect.x, rect.right());
    p.rect(Rect::new(x(middle - far), rect.y, x(middle + far) - x(middle - far), rect.h), s.second().alpha(0.08));
    widgets::curve(p, &points, rect.bottom(), s.second().mix(Color::WHITE, 0.2 * s.light()));
}

fn draw_copies(p: &mut Painter, rect: Rect, s: &Scene, count: usize) {
    let apart = 0.5 * s.get("depth") * (0.35 + 0.65 * (0.5 + 0.5 * if s.m.sounds { (TAU * s.m.turn).cos() } else { 1.0 }));
    let rounds = 2.2;
    let both = (s.get("mix") * 2.0).min(1.0);
    for (i, color) in [s.accent(), s.second()].into_iter().enumerate() {
        let shift = if i == 0 { 0.0 } else { apart };
        let points: Vec<Pos> = (0..=count)
            .map(|k| {
                let t = k as f32 / count as f32;
                Pos::new(rect.x + t * rect.w, rect.center().y - 0.42 * rect.h * (TAU * (rounds * t - shift)).sin())
            })
            .collect();
        p.polyline(&points, 5.5, color.alpha(0.12));
        p.polyline(&points, 2.0, if i == 0 { color } else { color.alpha(0.25 + 0.75 * both) });
    }
}

fn draw(p: &mut Painter, rect: Rect, s: &Scene, count: usize) {
    match way(s) {
        Way::Pulse => draw_pulse(p, rect, s, count),
        Way::Notches => draw_notches(p, rect, s, count),
        Way::Copies => draw_copies(p, rect, s, count),
    }
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    draw(p, rect, s, 40);
}

fn room(rect: Rect) -> Rect {
    Rect::new(rect.x + 12.0, rect.y + 14.0, rect.w - 24.0, rect.h - 42.0)
}

/// The line under the picture on which the speed is set.
fn rail(rect: Rect) -> Rect {
    let room = room(rect);
    Rect::new(room.x + 46.0, room.bottom() + 15.0, room.w - 92.0, 0.0)
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    well(p, rect, s, "");
    draw(p, room(rect), s, 130);
    let rail = rail(rect);
    p.line(Pos::new(rail.x, rail.y), Pos::new(rail.right(), rail.y), 2.0, s.t.control_hover);
    caption(p, Pos::new(rail.x - 12.0, rail.y), "slow", Align::Right, s.t.text_dim);
    caption(p, Pos::new(rail.right() + 12.0, rail.y), "fast", Align::Left, s.t.text_dim);
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let (room, rail) = (room(rect), rail(rect));
    let speed = Dot { at: Pos::new(rail.x + quick(s) * rail.w, rail.y), hint: "drag sideways: speed" };
    let depth = s.get("depth");
    let shape = match way(s) {
        Way::Pulse => Dot {
            at: Pos::new(room.x + (0.62 + 0.3 * s.get("shape")) * room.w, room.bottom() - (0.08 + 0.84 * depth) * room.h),
            hint: "up: deeper  \u{b7}  sideways: smooth to chopped",
        },
        Way::Notches => {
            let x = room.x + (middle(s).0 / SPAN).clamp(0.0, 1.0) * room.w;
            let hint = if s.model.knob("center").is_some() { "up: wider sweep  \u{b7}  sideways: where it sweeps" } else { "up: wider sweep" };
            Dot { at: Pos::new(x, room.bottom() - (0.08 + 0.84 * depth) * room.h), hint }
        }
        Way::Copies => Dot {
            at: Pos::new(room.x + (0.1 + 0.8 * s.get("mix")) * room.w, room.bottom() - (0.08 + 0.84 * depth) * room.h),
            hint: "up: further apart  \u{b7}  sideways: how much of the copy",
        },
    };
    vec![shape, speed]
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    let (room, rail) = (room(rect), rail(rect));
    if which == 1 {
        let share = ((to.x - rail.x) / rail.w).clamp(0.0, 1.0);
        if way(s) != Way::Pulse {
            return s.turned_to("rate", share).into_iter().collect();
        }
        let hz = hz_of(share);
        let Some(time) = s.model.knob("time") else { return Vec::new() };
        if s.get("time") as usize >= RATE_BEATS.len() {
            let free = s.model.knob("hz").map(|k| (k, hz.clamp(s.model.knobs[k].min, s.model.knobs[k].max)));
            return free.into_iter().collect();
        }
        let off = |i: &usize| ((s.bpm.clamp(5.0, 999.0) / 60.0 / RATE_BEATS[*i] as f32).ln() - hz.ln()).abs();
        return (0..RATE_BEATS.len()).min_by(|a, b| off(a).total_cmp(&off(b))).map(|i| (time, i as f32)).into_iter().collect();
    }
    let depth = s.turned("depth", (((room.bottom() - to.y) / room.h - 0.08) / 0.84).clamp(0.0, 1.0));
    let along = (to.x - room.x) / room.w;
    let other = match way(s) {
        Way::Pulse => s.turned("shape", ((along - 0.62) / 0.3).clamp(0.0, 1.0)),
        Way::Copies => s.turned("mix", ((along - 0.1) / 0.8).clamp(0.0, 1.0)),
        Way::Notches => s.model.knob("center").map(|k| {
            let hz = 50.0 * (SPAN * along.clamp(0.0, 1.0)).exp2();
            (k, hz.clamp(s.model.knobs[k].min, s.model.knobs[k].max))
        }),
    };
    depth.into_iter().chain(other).collect()
}
