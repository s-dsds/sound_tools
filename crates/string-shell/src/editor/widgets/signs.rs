//! Small signs, drawn around their centre.

use ui_kit::{Color, Painter, Pos, Rect};

/// A small downward arrow.
pub fn chevron(p: &mut Painter, c: Pos, color: Color) {
    p.polyline(&[Pos::new(c.x - 3.0, c.y - 1.5), Pos::new(c.x, c.y + 1.5), Pos::new(c.x + 3.0, c.y - 1.5)], 1.4, color);
}

/// A sideways arrow: -1 left, 1 right.
pub fn arrow(p: &mut Painter, c: Pos, way: f32, color: Color) {
    p.polyline(
        &[Pos::new(c.x - 2.0 * way, c.y - 4.0), Pos::new(c.x + 2.0 * way, c.y), Pos::new(c.x - 2.0 * way, c.y + 4.0)], 1.6, color,
    );
}

pub fn cross(p: &mut Painter, c: Pos, r: f32, color: Color) {
    p.line(Pos::new(c.x - r, c.y - r), Pos::new(c.x + r, c.y + r), 1.4, color);
    p.line(Pos::new(c.x - r, c.y + r), Pos::new(c.x + r, c.y - r), 1.4, color);
}

/// An arrow for a stroke of the hand, down or up.
pub fn stroke_arrow(p: &mut Painter, c: Pos, h: f32, down: bool, color: Color) {
    let way = if down { 1.0 } else { -1.0 };
    let tip = Pos::new(c.x, c.y + 0.5 * h * way);
    p.line(Pos::new(c.x, c.y - 0.5 * h * way), tip, 1.3, color);
    p.polyline(&[Pos::new(c.x - 2.4, tip.y - 2.8 * way), tip, Pos::new(c.x + 2.4, tip.y - 2.8 * way)], 1.3, color);
}

/// A curved arrow for undo (`back`) or redo.
pub fn undo_sign(p: &mut Painter, c: Pos, back: bool, color: Color) {
    use std::f32::consts::PI;
    let (r, s) = (5.0, if back { 1.0 } else { -1.0 });
    let centre = Pos::new(c.x + 0.5 * s, c.y + 1.5);
    let (a0, a1) = if back { (PI, 2.3 * PI) } else { (0.7 * PI, 2.0 * PI) };
    p.arc(centre, r, a0, a1, 1.5, color);
    let tip = Pos::new(centre.x - r * s, centre.y + 0.5);
    p.polyline(&[Pos::new(tip.x - 2.8 * s, tip.y - 3.2), tip, Pos::new(tip.x + 3.2 * s, tip.y - 2.3)], 1.5, color);
}

/// The triangle of "play", or the square of "stop".
pub fn play_sign(p: &mut Painter, c: Pos, stop: bool, color: Color) {
    if stop {
        p.rrect(Rect::new(c.x - 5.5, c.y - 5.5, 11.0, 11.0), 1.5, color);
    } else {
        p.polygon(&[Pos::new(c.x - 5.0, c.y - 8.0), Pos::new(c.x + 9.0, c.y), Pos::new(c.x - 5.0, c.y + 8.0)], color);
    }
}
