//! Echoes: what was played, and how it comes back, each time after the same while.

use super::*;
use dsp_kit::rates::RATE_BEATS;

/// Seconds of one echo, by its knobs and the tempo.
pub fn seconds(s: &Scene) -> f32 {
    let beats = RATE_BEATS.get(s.get("time") as usize);
    beats.map_or(1e-3 * s.get("free"), |b| *b as f32 * 60.0 / s.bpm.clamp(5.0, 999.0))
}

/// Which heads play: multiples of the time.
pub fn heads(s: &Scene) -> &'static [usize] {
    if s.model.key != "three_heads" {
        return &[1];
    }
    match s.get("heads") as usize {
        0 => &[1],
        1 => &[2],
        2 => &[3],
        3 => &[1, 2],
        4 => &[2, 3],
        5 => &[1, 3],
        _ => &[1, 2, 3],
    }
}

/// Seconds that take up half of the way: short echoes stay apart, and long ones in the picture.
const HALF: f32 = 0.9;
/// Share of the width that is left of what was played.
const LEAD: f32 = 0.05;

/// From one echo to the next, as a share of the width.
fn stride(seconds: f32) -> f32 {
    0.94 * seconds / (seconds + HALF)
}

fn seconds_of(stride: f32) -> f32 {
    let share = (stride / 0.94).clamp(0.005, 0.95);
    HALF * share / (1.0 - share)
}

/// Loudness of the echo that comes after `n` times the time, 0..=1.
pub fn level(s: &Scene, n: usize) -> f32 {
    let feedback = s.get("feedback").clamp(0.0, 1.0);
    let heads = heads(s);
    // What a head plays goes round again through all of them.
    let mut at = [0.0f32; 40];
    for i in 1..=n.min(39) {
        let fed: f32 = heads.iter().filter(|h| **h <= i).map(|h| if *h == i { 1.0 } else { feedback * at[i - h] }).sum();
        at[i] = (fed / (heads.len() as f32).sqrt()).min(1.1);
    }
    at[n.min(39)]
}

/// The bars in `rect`: number, middle, height.
fn bars(s: &Scene, rect: Rect) -> Vec<(usize, f32, f32)> {
    let step = stride(seconds(s)) * rect.w;
    let x0 = rect.x + LEAD * rect.w;
    let high = 0.8 * rect.h;
    (1..40)
        .map(|n| (n, x0 + step * n as f32))
        .take_while(|(_, x)| *x < rect.right() - 2.0)
        .map(|(n, x)| (n, x, high * level(s, n)))
        .filter(|(.., h)| *h > 0.015 * high)
        .collect()
}

fn draw(p: &mut Painter, rect: Rect, s: &Scene, wide: f32) {
    let floor = rect.bottom();
    let bar = |p: &mut Painter, x: f32, h: f32, color: Color| {
        p.rrect(Rect::new(x - 0.5 * wide, floor - h, wide, h), (0.5 * wide).min(3.0).min(0.5 * h), color);
    };
    let x0 = rect.x + LEAD * rect.w;
    let light = s.light();
    let now = if s.on && s.m.sounds { s.m.turn } else { -1.0 };
    bar(p, x0, rect.h, s.ink(s.t.text));
    let loud = s.get("feedback") >= 0.9;
    let feedback_color = if loud { s.ink(s.t.danger) } else { s.second() };
    for (n, x, h) in bars(s, rect) {
        let far = (n as f32 / 9.0).min(1.0);
        // The tape goes round once per echo: a bar is lit as it passes.
        let passes = if now >= 0.0 { (1.0 - 5.0 * (now - 0.5).abs().min(0.2)) * light } else { 0.0 };
        let color = feedback_color.mix(s.t.well, 0.5 * far * (1.0 - 0.4 * s.get("tone")));
        bar(p, x, h.max(2.0), color.mix(Color::WHITE, 0.3 * passes.max(0.0) * (1.0 - far)));
    }
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    let step = stride(seconds(s)) * rect.w;
    draw(p, rect, s, (0.09 * rect.w).min(0.62 * step).max(1.6));
}

fn room(rect: Rect) -> Rect {
    Rect::new(rect.x + 12.0, rect.y + 14.0, rect.w - 24.0, rect.h - 32.0)
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    well(p, rect, s, "");
    let room = room(rect);
    let seconds = seconds(s);
    // The beats of the song, as far as they are not too close.
    let beat = stride(seconds) * room.w * (60.0 / s.bpm.clamp(5.0, 999.0)) / seconds.max(1e-3);
    let x0 = room.x + LEAD * room.w;
    if beat > 14.0 {
        for n in (0..64).take_while(|n| x0 + beat * *n as f32 <= room.right()) {
            let x = x0 + beat * n as f32;
            p.vline(x, room.y - 6.0, room.bottom(), s.t.border.alpha(if n % 4 == 0 { 0.9 } else { 0.45 }));
            if beat > 40.0 {
                caption(p, Pos::new(x, room.bottom() + 9.0), &format!("{}", n + 1), Align::Center, s.t.text_faint);
            }
        }
    }
    let step = stride(seconds) * room.w;
    draw(p, room, s, (0.55 * step).clamp(2.0, 18.0));
    if s.on && s.m.sounds && s.m.output > 0.0 {
        // Where the tape is between two echoes.
        let x = x0 + step * s.m.turn;
        p.rrect_gradient(Rect::new(x - 1.0, room.y, 2.0, room.h), 1.0, s.t.accent.alpha(0.0), s.t.accent.alpha(0.8 * s.light()));
    }
}

/// The echo that is pulled up for more of them, by its number: the third if there is room for it.
fn later(s: &Scene, room: Rect) -> usize {
    let first = heads(s)[0];
    let all = if heads(s).len() > 1 { [4, 3, 2] } else { [3 * first, 2 * first, 2 * first] };
    let fits = |n: &usize| LEAD + stride(seconds(s)) * *n as f32 <= 1.0 && room.w > 0.0;
    all.into_iter().find(fits).unwrap_or(all[0])
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = room(rect);
    let at = |n: usize, least: f32| {
        let x = room.x + (LEAD + stride(seconds(s)) * n as f32) * room.w;
        Pos::new(x.min(room.right() - 4.0), room.bottom() - 0.8 * room.h * level(s, n).clamp(least, 1.0))
    };
    let later = at(later(s, room), 0.0);
    vec![Dot { at: at(1, 0.12), hint: "drag sideways: time" }, Dot { at: later, hint: "drag up: more repeats" }]
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    let room = room(rect);
    if which == 0 {
        let wanted = seconds_of((to.x - room.x) / room.w.max(1.0) - LEAD);
        let Some(k) = s.model.knob("time") else { return Vec::new() };
        if s.get("time") as usize >= RATE_BEATS.len() {
            let ms = s.model.knob("free").map(|free| (free, (1e3 * wanted).clamp(s.model.knobs[free].min, s.model.knobs[free].max)));
            return ms.into_iter().collect();
        }
        let off = |i: &usize| ((RATE_BEATS[*i] as f32 * 60.0 / s.bpm.clamp(5.0, 999.0)).ln() - wanted.ln()).abs();
        // Notes longer than a bar are for the list: the picture has no room for them.
        let nearest = (0..RATE_BEATS.len()).filter(|i| RATE_BEATS[*i] <= 4.0).min_by(|a, b| off(a).total_cmp(&off(b)));
        return nearest.map(|i| (k, i as f32)).into_iter().collect();
    }
    let Some(k) = s.model.knob("feedback") else { return Vec::new() };
    let n = later(s, room);
    let mut trial = Scene { ..*s };
    let v = found(((room.bottom() - to.y) / (0.8 * room.h)).clamp(0.0, 1.0), |v| {
        trial.knobs[k] = v;
        level(&trial, n).min(1.0)
    });
    vec![(k, v)]
}
