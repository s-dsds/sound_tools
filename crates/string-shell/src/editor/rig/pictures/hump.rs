//! The wah: a hump that the foot moves up and down the scale.

use super::*;
use crate::editor::widgets;

fn place(s: &Scene) -> f32 {
    if s.on && s.m.sounds { s.m.turn } else { s.get("pedal") }.clamp(0.0, 1.0)
}

fn hz(s: &Scene, place: f32) -> f32 {
    let (heel, toe) = (s.get("heel"), s.get("toe"));
    heel * (toe / heel.max(1.0)).max(0.01).powf(place)
}

/// Only the octaves the pedal works in.
#[derive(Clone, Copy)]
struct Span {
    x: f32,
    w: f32,
}

const FROM: f32 = 90.0;
const TO: f32 = 9000.0;

impl Span {
    fn new(rect: Rect) -> Self {
        Self { x: rect.x, w: rect.w.max(1.0) }
    }
    fn x(self, hz: f32) -> f32 {
        self.x + self.w * ((hz.max(1.0) / FROM).ln() / (TO / FROM).ln()).clamp(0.0, 1.0)
    }
    fn hz(self, x: f32) -> f32 {
        FROM * (TO / FROM).powf(((x - self.x) / self.w).clamp(0.0, 1.0))
    }
}

/// Height of the hump over the floor, 0..=1.
fn height(s: &Scene) -> f32 {
    0.42 + 0.5 * s.get("reso")
}

fn points(s: &Scene, rect: Rect, count: usize) -> Vec<Pos> {
    let span = Span::new(rect);
    let (centre, wide) = (hz(s, place(s)), 1.5 - 1.0 * s.get("reso"));
    let floor = 0.10 + 0.4 * (1.0 - s.get("mix"));
    (0..=count)
        .map(|i| {
            let x = rect.x + rect.w * i as f32 / count as f32;
            let off = (span.hz(x) / centre.max(1.0)).log2() / wide;
            // Sharp at the top and wide at the bottom, as a resonance is.
            let y = floor + (height(s) - floor).max(0.0) / (1.0 + 2.2 * off * off);
            Pos::new(x, rect.bottom() - y * rect.h)
        })
        .collect()
}

fn draw(p: &mut Painter, rect: Rect, s: &Scene, count: usize) {
    let span = Span::new(rect);
    // What lies between heel and toe.
    let (a, b) = (span.x(s.get("heel")), span.x(s.get("toe")));
    p.rect(Rect::new(a.min(b), rect.y, (b - a).abs(), rect.h), s.second().alpha(0.07));
    let points = points(s, rect, count);
    let glow = s.accent().mix(Color::WHITE, 0.25 * s.light());
    widgets::curve(p, &points, rect.bottom(), glow);
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    draw(p, rect, s, 30);
    // The pedal itself, from the side.
    let at = Pos::new(rect.right() - 9.0, rect.y + 5.0);
    let tip = 4.0 * (place(s) - 0.5);
    p.line(Pos::new(at.x - 7.0, at.y - tip), Pos::new(at.x + 7.0, at.y + tip), 2.2, s.second());
}

fn room(rect: Rect) -> Rect {
    Rect::new(rect.x + 12.0, rect.y + 12.0, rect.w - 24.0, rect.h - 34.0)
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    well(p, rect, s, "");
    let room = room(rect);
    for (hz, word) in [(200.0, "200"), (500.0, "500"), (1000.0, "1 k"), (2000.0, "2 k"), (5000.0, "5 k")] {
        let x = Span::new(room).x(hz);
        p.vline(x, rect.y + 4.0, room.bottom(), s.t.border.alpha(0.5));
        p.text(Pos::new(x + 4.0, rect.y + 11.0), word, Text::new(10.0, s.t.text_faint));
    }
    draw(p, room, s, 90);
    let color = s.second();
    let (a, b) = (Span::new(room).x(s.get("heel")), Span::new(room).x(s.get("toe")));
    p.line(Pos::new(a, room.bottom() + 9.0), Pos::new(b, room.bottom() + 9.0), 2.0, color.alpha(0.6));
    caption(p, Pos::new(a - 12.0, room.bottom() + 9.0), "Heel", Align::Right, s.t.text_dim);
    caption(p, Pos::new(b + 12.0, room.bottom() + 9.0), "Toe", Align::Left, s.t.text_dim);
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let room = room(rect);
    let span = Span::new(room);
    // The knob, not the foot: what is dragged does not run away.
    let top = Pos::new(span.x(hz(s, s.get("pedal"))), room.bottom() - height(s) * room.h);
    let end = |key: &str| Pos::new(span.x(s.get(key)), room.bottom() + 9.0);
    vec![
        Dot { at: top, hint: "sideways: the pedal  \u{b7}  up: sharper" },
        Dot { at: end("heel"), hint: "how low the heel goes" },
        Dot { at: end("toe"), hint: "how high the toe goes" },
    ]
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    let room = room(rect);
    let f = Span::new(room).hz(to.x);
    let held = |key: &str| s.model.knob(key).map(|k| (k, f.clamp(s.model.knobs[k].min, s.model.knobs[k].max)));
    match which {
        0 => {
            let (heel, toe) = (s.get("heel").max(1.0), s.get("toe").max(1.0));
            let way = (toe / heel).ln();
            let pedal = if way.abs() > 0.01 { ((f / heel).ln() / way).clamp(0.0, 1.0) } else { s.get("pedal") };
            let reso = (((room.bottom() - to.y) / room.h - 0.42) / 0.5).clamp(0.0, 1.0);
            s.turned("pedal", pedal).into_iter().chain(s.turned("reso", reso)).collect()
        }
        1 => held("heel").into_iter().collect(),
        _ => held("toe").into_iter().collect(),
    }
}
