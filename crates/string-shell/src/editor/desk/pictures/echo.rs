//! Echoes: rings that run away in time. The first stands where the sound comes back for the first time, each
//! after it as large as what is left; what went in flies through them, and lights each when it is heard there.
//! Held, the tape is a circle, and what is on it goes round.

use super::super::past::LOOP;
use super::*;
use crate::editor::rig::pictures::repeats::{level, seconds};
use crate::editor::widgets;
use dsp_kit::rates::{RATE_BEATS, RATE_LABELS};
use std::f32::consts::{PI, TAU};

/// Beats that take up half of the way: short echoes stay apart, and none is too far away to be seen.
const HALF: f32 = 1.9;
/// How narrow a ring is that one sees from the side.
const LEAN: f32 = 0.27;
/// From here on repeats feed themselves.
const RUNS: f32 = 0.9;
/// Times that have a mark on the floor.
const MARKS: [(f32, &str); 8] =
    [(0.25, "1/16"), (0.5, "1/8"), (1.0, "1/4"), (2.0, "1/2"), (4.0, "1 bar"), (8.0, "2 bars"), (16.0, "4"), (32.0, "8")];

struct View {
    /// Where sound goes in.
    x0: f32,
    w: f32,
    axis: f32,
    /// Radius of a ring as loud as what went in.
    r: f32,
    floor: f32,
}

impl View {
    fn new(rect: Rect) -> Self {
        let floor = rect.bottom() - 20.0;
        let r = (0.5 * (floor - rect.y) - 8.0).max(4.0).min(0.46 * rect.w.max(10.0));
        // The rings at both ends are to be on the stage as well.
        let (x0, end) = (rect.x + 8.0 + 0.4 * LEAN * r, rect.right() - 0.75 * LEAN * r);
        Self { x0, w: (end - x0).max(10.0), axis: 0.5 * (rect.y + floor), r, floor }
    }

    fn x(&self, beats: f32) -> f32 {
        self.x0 + self.w * beats / (beats + HALF)
    }

    fn beats(&self, x: f32) -> f32 {
        let share = ((x - self.x0) / self.w).clamp(0.01, 0.95);
        HALF * share / (1.0 - share)
    }
}

fn beat(s: &Scene) -> f32 {
    60.0 / s.bpm.clamp(5.0, 999.0)
}

fn ring(p: &mut Painter, c: Pos, r: f32, width: f32, color: Color) {
    let points: Vec<Pos> = (0..=48)
        .map(|i| {
            let (sin, cos) = (TAU * i as f32 / 48.0).sin_cos();
            Pos::new(c.x + LEAN * r * cos, c.y + r * sin)
        })
        .collect();
    p.polyline(&points, width, color);
}

/// How far it is on its way to feeding itself, 0..=1.
fn heat(s: &Scene) -> f32 {
    ((s.get("feedback") - RUNS + 0.06) / 0.08).clamp(0.0, 1.0)
}

/// Rings that are to be seen, far ones first: number, middle, how loud.
fn rings(s: &Scene, v: &View) -> Vec<(usize, f32, f32)> {
    let step = seconds(s) / beat(s);
    let mut all: Vec<(usize, f32, f32)> = Vec::new();
    for n in 1..40 {
        let (x, loud) = (v.x(step * n as f32), level(s, n));
        // Those that stand too close to be told apart are left out, and so is what nobody hears.
        let close = all.last().is_some_and(|(_, last, _)| x - last < 3.0);
        if loud > 0.02 && !close {
            all.push((n, x, loud));
        }
    }
    all.reverse();
    all
}

pub fn draw(p: &mut Painter, rect: Rect, act: &Act) {
    let v = View::new(rect);
    let hold = if act.s.on { act.hold } else { 0.0 };
    if hold < 1.0 {
        tunnel(p, rect, act, &v, 1.0 - hold);
    }
    if hold > 0.0 {
        circle(p, rect, act, hold);
    }
}

/// The floor with the times of the song on it.
fn floor(p: &mut Painter, rect: Rect, act: &Act, v: &View, seen: f32) {
    let (s, t) = (&act.s, act.s.t);
    let set = act.at_rest();
    let here = v.x(seconds(&set) / beat(&set));
    p.hline(v.x0, rect.right(), v.floor, t.border.alpha(seen));
    let time = set.get("time") as usize;
    let name = RATE_LABELS.get(time).map_or_else(|| format!("{:.0} ms", set.get("free")), |l| (*l).to_owned());
    let strong = Text::new(13.0, s.ink(t.text).alpha(seen)).bold().align(Align::Center);
    let half = 0.5 * p.text_width(&name, strong) + 7.0;
    let mut free = v.x0;
    for (beats, word) in MARKS {
        let x = v.x(beats);
        p.vline(x, v.floor, v.floor + 4.0, t.text_faint.alpha(seen));
        let wide = 0.5 * p.text_width(word, Text::new(10.0, t.text_faint));
        if (x - here).abs() > half + wide && x - wide >= free && x + wide < rect.right() {
            free = x + wide + 6.0;
            caption(p, Pos::new(x, v.floor + 12.0), word, Align::Center, t.text_faint.alpha(seen));
        }
    }
    p.line(Pos::new(here, v.axis), Pos::new(here, v.floor), 1.0, s.accent().alpha(0.25 * seen));
    p.polygon(&[Pos::new(here - 4.0, v.floor + 5.0), Pos::new(here, v.floor - 1.0), Pos::new(here + 4.0, v.floor + 5.0)], s.accent().alpha(seen));
    p.text(Pos::new(here.max(rect.x + half - 7.0), v.floor + 13.0), &name, strong);
}

fn tunnel(p: &mut Painter, rect: Rect, act: &Act, v: &View, seen: f32) {
    let (s, t) = (&act.s, act.s.t);
    let (time, beat) = (seconds(s).max(1e-3), beat(s));
    let hot = heat(s);
    let color = |n: usize| if n > 1 { s.accent().mix(s.ink(t.danger), hot) } else { s.accent() };
    floor(p, rect, act, v, seen);
    let rings = rings(s, v);

    // What went in flies away along the axis: at every ring as much smaller as the ring is.
    let count = (0.28 * v.w) as usize;
    let mut upper = Vec::with_capacity(2 * count + 2);
    let mut last = 0.0;
    for i in 0..=count {
        let x = v.x0 + 0.93 * v.w * i as f32 / count as f32;
        let ago = v.beats(x).max(0.0) * beat * if i == 0 { 0.0 } else { 1.0 };
        let n = (ago / time) as usize;
        let left = if n == 0 { 1.0 } else { level(s, n).max(level(s, n + 1)) };
        let loud = lit(act.past.most(Of::Into(act.place), last, ago) * left) * f32::from(u8::from(s.on));
        last = ago;
        upper.push(Pos::new(x, v.axis - (0.72 * v.r * left.min(1.1) * loud * loud).max(0.6)));
    }
    let mut body = upper.clone();
    body.extend(upper.iter().rev().map(|at| Pos::new(at.x, 2.0 * v.axis - at.y)));
    p.polygon(&body, s.accent().alpha(0.22 * seen));
    // Brighter in the middle.
    let core = |at: &Pos, side: f32| Pos::new(at.x, v.axis + 0.42 * side * (v.axis - at.y));
    let body: Vec<Pos> = upper.iter().map(|at| core(at, -1.0)).chain(upper.iter().rev().map(|at| core(at, 1.0))).collect();
    p.polygon(&body, s.accent().alpha(0.34 * seen));
    p.line(Pos::new(v.x0, v.axis), Pos::new(v.x0 + 0.93 * v.w, v.axis), 1.0, s.accent().alpha(0.5 * seen));

    for (n, x, loud) in &rings {
        let light = act.heard(*n as f32 * time, *loud);
        let far = ((x - v.x0) / v.w).clamp(0.0, 1.0);
        let (c, r) = (Pos::new(*x, v.axis), v.r * loud.min(1.06));
        let ink = color(*n);
        if light > 0.05 {
            ring(p, c, r, 15.0, ink.alpha(0.10 * light * seen));
            ring(p, c, r, 7.0, ink.alpha(0.22 * light * seen));
        }
        let shown = shining(ink, light);
        ring(p, c, r, 1.5 + 2.2 * light, shown.alpha((0.55 + 0.45 * light) * (1.0 - 0.45 * far * (1.0 - light)) * seen));
    }
    // How often it comes back is how high the second ring is; the first is the scale for it.
    if let Some(x) = rings.last().map(|ring| ring.1) {
        let top = |v: &View, fb: f32| v.axis - v.r * fb;
        p.line(Pos::new(x, v.axis), Pos::new(x, top(v, RUNS)), 1.0, s.ink(t.text_faint).alpha(0.7 * seen));
        p.line(Pos::new(x, top(v, RUNS)), Pos::new(x, top(v, 1.0)), 3.0, s.ink(t.danger).alpha((0.55 + 0.45 * hot) * seen));
        if hot > 0.0 {
            let (at, align) = if x + 90.0 < rect.right() { (x + 15.0, Align::Left) } else { (x - 15.0, Align::Right) };
            caption(p, Pos::new(at, top(v, 0.97)), "feeds itself", align, t.danger.mix(Color::WHITE, 0.3).alpha(hot * seen));
        }
    }
}

/// The tape as a circle: it goes round, and is heard at the top.
fn circle(p: &mut Painter, rect: Rect, act: &Act, seen: f32) {
    let (s, t) = (&act.s, act.s.t);
    let c = Pos::new(rect.center().x, 0.5 * (rect.y + rect.bottom()));
    let r = (0.40 * rect.h.min(rect.w)) * (0.86 + 0.14 * seen);
    let turn = s.m.turn;
    let at = |i: f32, r: f32| {
        let angle = TAU * (i / LOOP as f32 - turn) - 0.5 * PI;
        Pos::new(c.x + r * angle.cos(), c.y + r * angle.sin())
    };
    let blank = [0.0; LOOP];
    let levels = act.round.map_or(&blank, |round| &round.levels);
    p.circle_stroke(c, r, 30.0, s.accent().alpha(0.05 * seen));
    let wide = |i: usize| 1.0 + 0.17 * r * lit(levels[i % LOOP]).powi(2);
    let mut band: Vec<Pos> = (0..=LOOP).map(|i| at(i as f32, r + wide(i))).collect();
    band.extend((0..=LOOP).rev().map(|i| at(i as f32, r - wide(i))));
    p.polygon(&band, s.accent().alpha(0.42 * seen));
    let line: Vec<Pos> = (0..=LOOP).map(|i| at(i as f32, r)).collect();
    p.polyline(&line, 1.6, s.accent().alpha(0.9 * seen));
    // Where the tape was closed, and the beats on it.
    for i in 0..4 {
        let i = LOOP as f32 * i as f32 / 4.0;
        p.line(at(i, 0.90 * r), at(i, 0.95 * r), 1.4, t.text_faint.alpha(seen));
    }
    let head = Pos::new(c.x, c.y - r);
    let light = if s.m.sounds { lit(s.m.output) } else { 0.0 };
    widgets::glow(p, head, 18.0 + 26.0 * light, s.accent().alpha((0.3 + 0.7 * light) * seen));
    p.circle_stroke(head, 9.0 + 5.0 * light, 2.4, shining(s.accent(), light).alpha(seen));
    p.text(Pos::new(c.x, c.y - 8.0), "Held", Text::new(15.0, t.text.alpha(seen)).bold().align(Align::Center));
    let words = if levels.iter().any(|v| *v > 1e-3) { "going round" } else { "nothing on the tape" };
    p.text(Pos::new(c.x, c.y + 11.0), words, Text::new(11.0, t.text_dim.alpha(seen)).align(Align::Center));
}

pub fn dots(rect: Rect, act: &Act) -> Vec<Dot> {
    if act.hold > 0.5 && act.s.on {
        return Vec::new();
    }
    let (v, s) = (View::new(rect), act.at_rest());
    let x = v.x(seconds(&s) / beat(&s)).min(rect.right() - 1.0).max(rect.x);
    let y = v.axis - v.r * s.get("feedback").clamp(0.0, 1.0);
    vec![Dot { at: Pos::new(x, y), hint: "sideways: time  \u{b7}  up: how often it comes back" }]
}

pub fn pull(rect: Rect, act: &Act, _: usize, to: Pos) -> Turned {
    let (v, s) = (View::new(rect), act.at_rest());
    let again = s.turned("feedback", ((v.axis - to.y) / v.r).clamp(0.0, 1.0));
    let beats = v.beats(to.x);
    let time = if s.get("time") as usize >= RATE_BEATS.len() {
        s.model.knob("free").map(|k| (k, (1e3 * beats * beat(&s)).clamp(s.model.knobs[k].min, s.model.knobs[k].max)))
    } else {
        // The nearest on the floor, not in the ear.
        let off = |i: &usize| (v.x(RATE_BEATS[*i] as f32) - to.x).abs();
        (0..RATE_BEATS.len()).min_by(|a, b| off(a).total_cmp(&off(b))).and_then(|i| s.turned("time", i as f32))
    };
    again.into_iter().chain(time).collect()
}
