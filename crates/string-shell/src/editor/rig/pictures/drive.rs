//! Amps and the fuzz: how what goes in comes out, with a dot where the sound is now, and the tone.

use super::*;
use crate::editor::widgets;

/// How hard it bends, and what goes in on top.
fn gain(s: &Scene) -> f32 {
    let drive = if s.model.key == "fuzz" { 0.45 + 0.55 * s.get("gain") } else { s.get("drive") };
    1.0 + 11.0 * drive * drive
}

/// Corner of the bend: transistors are straight until they are not.
fn hard(s: &Scene) -> f32 {
    match s.model.key {
        "amp_solid" => 5.0,
        "fuzz" => 3.4,
        "amp_british" | "amp_tower" => 2.6,
        _ => 1.7,
    }
}

/// What comes out for `x`, -1..=1.
fn bent(s: &Scene, x: f32) -> f32 {
    let (gain, hard) = (gain(s), hard(s));
    // A flat battery lets nothing soft through.
    let x = x.signum() * (x.abs() - 0.35 * s.get("starve")).max(0.0);
    let y = gain * x;
    y / (1.0 + y.abs().powf(hard)).powf(1.0 / hard)
}

fn color(s: &Scene) -> Color {
    let hot = ((gain(s) - 1.0) / 9.0).clamp(0.0, 1.0);
    s.ink(s.t.accent.mix(s.t.danger, 0.85 * hot))
}

/// The curve from silence up to loud, in `rect`.
fn rising(s: &Scene, rect: Rect, points: usize) -> Vec<Pos> {
    let top = 0.92 * rect.h;
    (0..=points)
        .map(|i| {
            let x = i as f32 / points as f32;
            Pos::new(rect.x + x * rect.w, rect.bottom() - top * bent(s, x))
        })
        .collect()
}

fn live(p: &mut Painter, s: &Scene, rect: Rect, radius: f32) {
    if !s.on || s.m.input <= 0.0 {
        return;
    }
    let x = lit_x(s);
    let at = Pos::new(rect.x + x * rect.w, rect.bottom() - 0.92 * rect.h * bent(s, x));
    widgets::glow(p, at, 3.0 * radius, color(s));
    p.circle(at, radius, s.t.text);
}

/// Where on the curve the sound is.
fn lit_x(s: &Scene) -> f32 {
    crate::editor::rig::alive::lit(s.m.input).powi(2)
}

const TONES: [&str; 3] = ["bass", "mid", "treble"];

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    let mut room = rect;
    let tones = room.take_right(0.26 * rect.w);
    room.take_right(0.09 * rect.w);
    widgets::curve(p, &rising(s, room, 18), rect.bottom(), color(s));
    live(p, s, room, 3.0);
    // The tone controls as three little slides.
    let keys: &[&str] = if s.model.key == "fuzz" { &["tone", "starve"] } else { &TONES };
    for (i, key) in keys.iter().enumerate() {
        let x = tones.column(i, keys.len(), 0.0).center().x;
        p.vline(x, tones.y + 3.0, tones.bottom(), s.t.control);
        let y = tones.bottom() - 2.0 - s.share(key) * (tones.h - 7.0);
        p.circle(Pos::new(x + 0.5, y), 2.4, s.second());
    }
}

/// The tone as a curve: decibels at a frequency.
fn tone(s: &Scene, f: f32) -> f32 {
    if s.model.key == "fuzz" {
        let tilt = 2.0 * s.get("tone") - 1.0;
        return low_shelf(f, 300.0, -13.0 * tilt) + high_shelf(f, 1500.0, 13.0 * tilt);
    }
    let [bass, mid, treble] = TONES.map(|key| 24.0 * s.get(key) - 12.0);
    low_shelf(f, 160.0, bass) + hump(f, 700.0, mid, 1.1) + high_shelf(f, 2600.0, treble)
}

const PER_DB: f32 = 0.030;

fn tone_room(rect: Rect) -> Rect {
    let (_, right) = halves(rect, 0.44);
    Rect::new(right.x + 14.0, right.y + 18.0, right.w - 28.0, right.h - 32.0)
}

fn drive_room(rect: Rect) -> Rect {
    let (left, _) = halves(rect, 0.44);
    Rect::new(left.x + 14.0, left.y + 14.0, left.w - 28.0, left.h - 26.0)
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    let (left, right) = halves(rect, 0.44);
    well(p, left, s, "");
    well(p, right, s, "");
    let room = drive_room(rect);
    widgets::grid(p, room, 4, 4, s.t.border.alpha(0.45));
    p.line(Pos::new(room.x, room.bottom()), Pos::new(room.right(), room.y + 0.08 * room.h), 1.0, s.t.text_faint.alpha(0.5));
    widgets::curve(p, &rising(s, room, 60), room.bottom(), color(s));
    live(p, s, room, 4.5);
    caption(p, Pos::new(room.right(), left.bottom() - 7.0), "in \u{2192}", Align::Right, s.t.text_dim);
    caption(p, Pos::new(left.x + 10.0, left.y + 11.0), "\u{2191} out", Align::Left, s.t.text_dim);

    let room = tone_room(rect);
    let scale = Scale::new(room);
    let points = scale.curve(room, room.center().y, PER_DB * room.h, 70, |f| tone(s, f));
    scale.lines(p, Rect::new(room.x, right.y + 4.0, room.w, right.h - 8.0), s.t, &points);
    p.hline(room.x, room.right(), room.center().y, s.t.border);
    widgets::curve(p, &points, right.bottom() - 2.0, s.second());
}

/// Where the tone dots stand along the scale.
const PLACES: [f32; 3] = [70.0, 700.0, 6500.0];

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = drive_room(rect);
    let mut dots = vec![Dot { at: Pos::new(room.x + KNEE * room.w, room.bottom() - 0.92 * room.h * bent(s, KNEE)), hint: "drag up: more drive" }];
    let room = tone_room(rect);
    let y = |f: f32| (room.center().y - PER_DB * room.h * tone(s, f)).clamp(room.y, room.bottom());
    let x = |f: f32| Scale::new(room).x(f);
    if s.model.key == "fuzz" {
        dots.push(Dot { at: Pos::new(x(PLACES[2]), y(PLACES[2])), hint: "drag up: brighter" });
        return dots;
    }
    let hints = ["drag up: more bass", "drag up: more middle", "drag up: more treble"];
    for (i, hint) in hints.into_iter().enumerate() {
        // At the height of its own knob: the curve has something of its neighbours too.
        let at = room.center().y - PER_DB * room.h * (24.0 * s.get(TONES[i]) - 12.0);
        dots.push(Dot { at: Pos::new(x(PLACES[i]), at.clamp(room.y, room.bottom())), hint });
    }
    dots
}

/// Where the curve is taken hold of.
const KNEE: f32 = 0.3;

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    if which == 0 {
        let room = drive_room(rect);
        let wanted = (room.bottom() - to.y) / (0.92 * room.h);
        let key = if s.model.key == "fuzz" { "gain" } else { "drive" };
        let Some(k) = s.model.knob(key) else { return Vec::new() };
        let mut trial = Scene { ..*s };
        let v = found(wanted, |v| {
            trial.knobs[k] = v;
            bent(&trial, KNEE)
        });
        return vec![(k, v)];
    }
    let room = tone_room(rect);
    let db = (room.center().y - to.y) / (PER_DB * room.h);
    if s.model.key == "fuzz" {
        return s.turned("tone", (0.5 + 0.5 * db / 13.0).clamp(0.0, 1.0)).into_iter().collect();
    }
    let share = ((db + 12.0) / 24.0).clamp(0.0, 1.0);
    TONES.get(which - 1).and_then(|key| s.turned(key, share)).into_iter().collect()
}
