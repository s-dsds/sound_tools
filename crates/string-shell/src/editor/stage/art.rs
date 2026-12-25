//! Drawings that do not change: made once, painted every frame.

use ui_kit::{Color, Painter, Pos, Rect, Shade};

pub(super) enum Piece {
    Shape(Vec<Pos>, Shade),
    Line(Vec<Pos>, f32, Color),
    Block(Rect, f32, Shade),
    Disc(Pos, f32, Shade),
    Ring(Pos, f32, f32, Color),
    Shadow(Rect, f32, f32, Color),
}

/// Pieces, the lowest first. Points are given from the left end and the middle of the stage.
pub(super) struct Art {
    pub pieces: Vec<Piece>,
    pub origin: Pos,
}

impl Art {
    pub fn new(origin: Pos) -> Self {
        Self { pieces: Vec::new(), origin }
    }

    pub fn at(&self, x: f32, y: f32) -> Pos {
        Pos::new(self.origin.x + x, self.origin.y + y)
    }

    fn all(&self, points: &[(f32, f32)]) -> Vec<Pos> {
        points.iter().map(|&(x, y)| self.at(x, y)).collect()
    }

    /// A shape with corners.
    pub fn shape(&mut self, points: &[(f32, f32)], shade: Shade) {
        self.pieces.push(Piece::Shape(self.all(points), shade));
    }

    /// A shape with a smooth outline through the points.
    pub fn blob(&mut self, points: &[(f32, f32)], shade: Shade) {
        self.pieces.push(Piece::Shape(smooth(&self.all(points), true), shade));
    }

    pub fn line(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        self.pieces.push(Piece::Line(self.all(points), width, color));
    }

    /// A smooth line through the points.
    pub fn curve(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        self.pieces.push(Piece::Line(smooth(&self.all(points), false), width, color));
    }

    /// The outline of what [`Art::blob`] fills.
    pub fn outline(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        let mut line = smooth(&self.all(points), true);
        line.extend(line.first().copied());
        self.pieces.push(Piece::Line(line, width, color));
    }

    /// A rectangle from its left end, its middle height, width and height.
    pub fn block(&mut self, (x, y): (f32, f32), (w, h): (f32, f32), radius: f32, shade: Shade) {
        let at = self.at(x, y - 0.5 * h);
        self.pieces.push(Piece::Block(Rect::new(at.x, at.y, w, h), radius, shade));
    }

    pub fn disc(&mut self, (x, y): (f32, f32), r: f32, shade: Shade) {
        self.pieces.push(Piece::Disc(self.at(x, y), r, shade));
    }

    pub fn ring(&mut self, (x, y): (f32, f32), r: f32, width: f32, color: Color) {
        self.pieces.push(Piece::Ring(self.at(x, y), r, width, color));
    }

    /// A soft shadow of a rectangle given like a [`Art::block`].
    pub fn shadow(&mut self, (x, y): (f32, f32), (w, h): (f32, f32), blur: f32, color: Color) {
        let at = self.at(x, y - 0.5 * h);
        self.pieces.push(Piece::Shadow(Rect::new(at.x, at.y, w, h), 4.0, blur, color));
    }

    /// Light falling from the top of the height range to its bottom.
    pub fn down(&self, y0: f32, y1: f32, top: Color, bottom: Color) -> Shade {
        Shade::Along(self.at(0.0, y0), self.at(0.0, y1), top, bottom)
    }

    /// Light in the middle, darker outside.
    pub fn glow(&self, x: f32, y: f32, reach: (f32, f32), inner: Color, outer: Color) -> Shade {
        Shade::Around(self.at(x, y), reach, inner, outer)
    }

    pub fn paint(&self, p: &mut Painter) {
        for piece in &self.pieces {
            match piece {
                Piece::Shape(points, shade) => p.polygon_shaded(points, *shade),
                Piece::Line(points, width, color) => p.polyline(points, *width, *color),
                Piece::Block(r, radius, shade) => p.rrect_shaded(*r, *radius, *shade),
                Piece::Disc(c, r, shade) => p.circle_shaded(*c, *r, *shade),
                Piece::Ring(c, r, width, color) => p.circle_stroke(*c, *r, *width, *color),
                Piece::Shadow(r, radius, blur, color) => p.shadow(*r, *radius, *blur, *color),
            }
        }
    }
}

/// One flat colour.
pub(super) fn flat(rgb: u32) -> Shade {
    Shade::Flat(Color::hex(rgb))
}

/// A smooth line through `points` (centripetal enough for hand drawn outlines), closed or not.
pub(super) fn smooth(points: &[Pos], closed: bool) -> Vec<Pos> {
    const PARTS: usize = 8;
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let get = |i: isize| {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let spans = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(spans * PARTS + 1);
    for i in 0..spans as isize {
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        for k in 0..PARTS {
            let t = k as f32 / PARTS as f32;
            let (t2, t3) = (t * t, t * t * t);
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3)
            };
            out.push(Pos::new(mix(a.x, b.x, c.x, d.x), mix(a.y, b.y, c.y, d.y)));
        }
    }
    if !closed {
        out.push(points[n - 1]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smooth_line_goes_through_its_points() {
        let points = [(0.0, 0.0), (10.0, 5.0), (20.0, -5.0), (30.0, 0.0)].map(|(x, y)| Pos::new(x, y));
        for closed in [false, true] {
            let line = smooth(&points, closed);
            assert!(points.iter().all(|p| line.iter().any(|q| p.distance(*q) < 1e-3)), "{closed}");
        }
        assert_eq!(smooth(&points[..2], false), points[..2]);
    }
}
