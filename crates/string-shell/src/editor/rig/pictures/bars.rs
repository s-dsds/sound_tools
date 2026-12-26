//! The isolator: how much of the bass, the middle and the top is left.

use super::*;
use crate::editor::widgets;

const KEYS: [&str; 3] = ["low", "mid", "high"];
const KILLS: [&str; 3] = ["kill_low", "kill_mid", "kill_high"];
const NAMES: [&str; 3] = ["Bass", "Middle", "Top"];

fn colors(s: &Scene) -> [Color; 3] {
    [s.ink(s.t.danger), s.accent(), s.second()]
}

fn is_killed(s: &Scene, i: usize) -> bool {
    s.get(KILLS[i]) >= 0.5
}

fn bar(p: &mut Painter, rect: Rect, s: &Scene, i: usize) {
    let radius = (0.18 * rect.w).min(6.0);
    p.rrect(rect, radius, s.t.control);
    let h = s.get(KEYS[i]).clamp(0.0, 1.0) * rect.h;
    let full = Rect::new(rect.x, rect.bottom() - h, rect.w, h);
    if h > 1.0 && !is_killed(s, i) {
        let color = colors(s)[i];
        // The sound shines through.
        p.rrect_gradient(full, radius.min(0.5 * h), color.mix(Color::WHITE, 0.3 * s.light()), color);
    } else if h > 1.0 {
        p.rrect_stroke(full, radius.min(0.5 * h), 1.2, colors(s)[i].alpha(0.55));
    }
    // As loud as it came in.
    p.hline(rect.x, rect.right(), rect.center().y, s.t.panel);
}

pub fn small(p: &mut Painter, rect: Rect, s: &Scene) {
    let w = (0.16 * rect.w).clamp(5.0, 16.0);
    for i in 0..3 {
        let x = rect.center().x + (i as f32 - 1.0) * 1.75 * w;
        bar(p, Rect::new(x - 0.5 * w, rect.y, w, rect.h), s, i);
    }
}

fn cells(rect: Rect) -> [Rect; 3] {
    let (left, _) = halves(rect, 0.52);
    std::array::from_fn(|i| left.inset_xy(14.0, 0.0).column(i, 3, 12.0))
}

/// The bar in its cell, and the button that kills it.
fn parts(cell: Rect) -> (Rect, Rect) {
    let mut bar = cell.inset_xy(0.0, 12.0);
    let kill = bar.take_bottom(20.0);
    bar.take_bottom(8.0);
    (bar.centered((0.62 * cell.w).min(46.0), bar.h), kill)
}

fn knob_room(rect: Rect) -> Rect {
    let (_, right) = halves(rect, 0.52);
    Rect::new(right.x + 14.0, right.y + 20.0, right.w - 28.0, right.h - 34.0)
}

pub fn large(p: &mut Painter, rect: Rect, s: &Scene) {
    let (left, right) = halves(rect, 0.52);
    well(p, left, s, "");
    well(p, right, s, "Big Knob");
    for (i, cell) in cells(rect).into_iter().enumerate() {
        let (at, kill) = parts(cell);
        bar(p, at, s, i);
        let on = is_killed(s, i);
        p.rrect(kill, 5.0, if on { s.t.danger } else { s.t.control });
        let style = Text::new(10.5, if on { s.t.bg } else { s.t.text }).align(Align::Center);
        p.text_in(kill, if on { "Killed" } else { NAMES[i] }, if on { style.bold() } else { style });
    }
    let room = knob_room(rect);
    let scale = Scale::new(room);
    let hz = curve::contact(s);
    let tone = |f: f32| if hz > 0.0 { high_pass(f, hz) + hump(f, 1.2 * hz, 2.5, 0.5) } else { 0.0 };
    let points = scale.curve(room, room.y + 0.3 * room.h, 0.03 * room.h, 70, tone);
    scale.lines(p, Rect::new(room.x, right.y + 4.0, room.w, right.h - 8.0), s.t, &points);
    widgets::curve(p, &points, right.bottom() - 2.0, s.accent());
}

pub fn dots(rect: Rect, s: &Scene) -> Vec<Dot> {
    let mut dots: Vec<Dot> = cells(rect)
        .into_iter()
        .enumerate()
        .map(|(i, cell)| {
            let (bar, _) = parts(cell);
            let hint = ["drag: bass  \u{b7}  click the word: kill it", "drag: middle  \u{b7}  click the word: kill it", "drag: top  \u{b7}  click the word: kill it"][i];
            Dot { at: Pos::new(bar.center().x, bar.bottom() - s.get(KEYS[i]).clamp(0.0, 1.0) * bar.h), hint }
        })
        .collect();
    let room = knob_room(rect);
    let at = Pos::new(Scale::new(room).x(curve::contact(s).max(30.0)), room.y + 0.3 * room.h);
    dots.push(Dot { at, hint: "drag sideways: the stepped high-pass" });
    dots
}

pub fn pull(rect: Rect, s: &Scene, which: usize, to: Pos) -> Turned {
    if which == 3 {
        return s.turned("highpass", curve::nearest(s, Scale::new(knob_room(rect)).hz(to.x))).into_iter().collect();
    }
    let (bar, _) = parts(cells(rect)[which.min(2)]);
    s.turned(KEYS[which.min(2)], ((bar.bottom() - to.y) / bar.h).clamp(0.0, 1.0)).into_iter().collect()
}

/// The switch that was clicked.
pub fn tap(rect: Rect, s: &Scene, at: Pos) -> Option<usize> {
    let i = cells(rect).into_iter().position(|cell| parts(cell).1.contains(at))?;
    s.model.knob(KILLS[i])
}
