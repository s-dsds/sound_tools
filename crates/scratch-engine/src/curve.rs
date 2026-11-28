//! Breakpoint curves used for both lanes of a scratch move.

use serde::{Deserialize, Serialize};

/// How the segment that *starts* at a point travels to the next point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Shape {
    /// Straight line (bent by `tension`).
    Linear,
    /// Ease in and out, like a hand accelerating then stopping.
    #[default]
    Smooth,
    /// Stay at this value until the next point, then step.
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Position in the move, 0..=1.
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub shape: Shape,
    /// -1..=1. Bends the segment towards its start (negative) or its end (positive).
    #[serde(default)]
    pub tension: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32, shape: Shape) -> Self {
        Self { x, y, shape, tension: 0.0 }
    }
}

/// Points sorted by `x`. Before the first point and after the last one the curve is flat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Curve {
    pub points: Vec<Point>,
}

impl Curve {
    pub fn new(points: Vec<Point>) -> Self {
        let mut c = Self { points };
        c.normalize();
        c
    }

    pub fn constant(y: f32) -> Self {
        Self { points: vec![Point::new(0.0, y, Shape::Hold)] }
    }

    /// Restores the invariants after an edit: finite values, `x` in 0..=1, sorted by `x`.
    pub fn normalize(&mut self) {
        for p in &mut self.points {
            if !p.x.is_finite() {
                p.x = 0.0;
            }
            if !p.y.is_finite() {
                p.y = 0.0;
            }
            if !p.tension.is_finite() {
                p.tension = 0.0;
            }
            p.x = p.x.clamp(0.0, 1.0);
            p.tension = p.tension.clamp(-1.0, 1.0);
        }
        self.points.sort_by(|a, b| a.x.total_cmp(&b.x));
    }

    pub fn eval(&self, x: f32) -> f32 {
        let pts = &self.points;
        let Some(first) = pts.first() else { return 0.0 };
        if x <= first.x {
            return first.y;
        }
        // Index of the first point strictly to the right of x.
        let hi = pts.partition_point(|p| p.x <= x);
        if hi >= pts.len() {
            return pts[pts.len() - 1].y;
        }
        let a = &pts[hi - 1];
        let b = &pts[hi];
        let span = b.x - a.x;
        if span <= f32::EPSILON {
            return b.y;
        }
        let t = (x - a.x) / span;
        a.y + (b.y - a.y) * segment(a.shape, a.tension, t)
    }

    /// Samples the curve at `n` evenly spaced positions covering 0..=1.
    pub fn render(&self, n: usize) -> Vec<f32> {
        let last = (n.max(2) - 1) as f32;
        (0..n.max(2)).map(|i| self.eval(i as f32 / last)).collect()
    }
}

fn segment(shape: Shape, tension: f32, t: f32) -> f32 {
    match shape {
        Shape::Hold => 0.0,
        Shape::Linear => bend(t, tension),
        Shape::Smooth => {
            let t = bend(t, tension);
            t * t * (3.0 - 2.0 * t)
        }
    }
}

/// Power-curve bend. `tension` 0 is the identity.
fn bend(t: f32, tension: f32) -> f32 {
    if tension == 0.0 {
        t
    } else {
        t.powf(4.0f32.powf(tension))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_shapes() {
        let c = Curve::new(vec![
            Point::new(0.0, 0.0, Shape::Linear),
            Point::new(0.5, 1.0, Shape::Hold),
            Point::new(0.75, -1.0, Shape::Smooth),
            Point::new(1.0, 0.0, Shape::Linear),
        ]);
        assert_eq!(c.eval(-1.0), 0.0);
        assert!((c.eval(0.25) - 0.5).abs() < 1e-6);
        assert_eq!(c.eval(0.6), 1.0);
        assert_eq!(c.eval(0.75), -1.0);
        assert!((c.eval(0.875) + 0.5).abs() < 1e-6);
        assert_eq!(c.eval(2.0), 0.0);
    }

    #[test]
    fn empty_and_unsorted() {
        assert_eq!(Curve::default().eval(0.3), 0.0);
        let c = Curve::new(vec![Point::new(1.0, 1.0, Shape::Linear), Point::new(0.0, 0.0, Shape::Linear)]);
        assert!((c.eval(0.5) - 0.5).abs() < 1e-6);
    }
}
