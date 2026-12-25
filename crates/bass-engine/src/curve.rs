//! Curves: what an LFO, a wobble or a bent connection looks like. Used by the engine and by
//! anything that draws them, so a picture is always what is heard.

use crate::patch::{Curve, Point, WobbleShape, WobbleStep, POINTS};

/// How sharply a line bends at 100 %.
const BEND: f32 = 6.0;

/// `x` (0..=1) along a line bent by `bend` (-1..=1): 0 is straight, above it the line covers most
/// of its way early, below it late. Ends stay at 0 and 1.
pub fn bend(x: f32, bend: f32) -> f32 {
    let k = bend * BEND;
    if k.abs() < 1e-3 {
        return x;
    }
    (-k * x).exp_m1() / (-k).exp_m1()
}

/// The area under [`bend`] from 0 to `x`.
fn bend_area(x: f32, bend: f32) -> f32 {
    let k = bend * BEND;
    if k.abs() < 0.05 {
        // The closed form loses its digits near a straight line: first terms of the series.
        return 0.5 * x * x + k * (0.25 * x * x - x * x * x / 6.0);
    }
    let (k, x) = (f64::from(k), f64::from(x));
    ((x + (-k * x).exp_m1() / k) / -(-k).exp_m1()) as f32
}

/// A sine from shut to open and back.
fn opening(x: f32) -> f32 {
    0.5 - 0.5 * (x * std::f32::consts::TAU).cos()
}

impl Curve {
    fn of(points: &[(f32, f32, f32)]) -> Self {
        Self(points.iter().map(|&(x, y, bend)| Point { x, y, bend }).collect())
    }
    /// Starts shut, opens in the middle: the classic wobble. Few enough points to go on drawing
    /// from; within 0.6 % of a true sine.
    pub fn sine() -> Self {
        const BENDS: [f32; 4] = [-0.336, -0.055, 0.055, 0.336];
        Self((0..=8).map(|i| Point { x: i as f32 / 8.0, y: opening(i as f32 / 8.0), bend: BENDS[i % 4] }).collect())
    }
    pub fn triangle() -> Self {
        Self::of(&[(0.0, 0.0, 0.0), (0.5, 1.0, 0.0), (1.0, 0.0, 0.0)])
    }
    /// Opens at once, closes over the cycle.
    pub fn saw_down() -> Self {
        Self::of(&[(0.0, 1.0, 0.0), (1.0, 0.0, 0.0)])
    }
    pub fn saw_up() -> Self {
        Self::of(&[(0.0, 0.0, 0.0), (1.0, 1.0, 0.0)])
    }
    pub fn square() -> Self {
        Self::of(&[(0.0, 1.0, 0.0), (0.5, 1.0, 0.0), (0.5, 0.0, 0.0), (1.0, 0.0, 0.0)])
    }
    /// Opens fast, stays, closes.
    pub fn mouth() -> Self {
        Self::of(&[(0.0, 0.0, 0.4), (0.22, 1.0, 0.0), (0.5, 0.85, -0.3), (0.85, 0.0, 0.0), (1.0, 0.0, 0.0)])
    }

    /// Height at `x` (0..=1). At a jump, the side after it.
    pub fn eval(&self, x: f32) -> f32 {
        let p = &self.0;
        let after = p.iter().position(|q| q.x > x).unwrap_or(p.len());
        if after == 0 {
            return p.first().map_or(0.0, |q| q.y);
        }
        let a = p[after - 1];
        match p.get(after) {
            Some(b) => a.y + (b.y - a.y) * bend((x - a.x) / (b.x - a.x), a.bend),
            None => a.y,
        }
    }

    /// Puts everything in order: finite, in range, sorted, first at 0, last at 1, at most
    /// [`POINTS`]. An empty curve becomes a triangle.
    pub fn sanitize(&mut self) {
        let unit = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let p = &mut self.0;
        p.truncate(POINTS);
        for q in p.iter_mut() {
            *q = Point { x: unit(q.x), y: unit(q.y), bend: if q.bend.is_finite() { q.bend.clamp(-1.0, 1.0) } else { 0.0 } };
        }
        p.sort_by(|a, b| a.x.total_cmp(&b.x));
        if p.len() < 2 {
            *self = Self::triangle();
            return;
        }
        p[0].x = 0.0;
        let last = p.len() - 1;
        p[last].x = 1.0;
    }
}

impl WobbleShape {
    pub const ALL: [WobbleShape; 8] = {
        use WobbleShape::*;
        [Sine, Triangle, Down, Up, Square, Mouth, Open, Closed]
    };
    pub fn name(self) -> &'static str {
        ["Sine", "Triangle", "Down", "Up", "Square", "Mouth", "Open", "Closed"][self as usize]
    }
    pub fn curve(self) -> Curve {
        match self {
            // Nobody edits this one, so it can have all the points it wants.
            WobbleShape::Sine => Curve((0..=24).map(|i| Point { x: i as f32 / 24.0, y: opening(i as f32 / 24.0), bend: 0.0 }).collect()),
            WobbleShape::Triangle => Curve::triangle(),
            WobbleShape::Down => Curve::saw_down(),
            WobbleShape::Up => Curve::saw_up(),
            WobbleShape::Square => Curve::square(),
            WobbleShape::Mouth => Curve::mouth(),
            WobbleShape::Open => Curve::of(&[(0.0, 1.0, 0.0), (1.0, 1.0, 0.0)]),
            WobbleShape::Closed => Curve::of(&[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        }
    }
}

impl WobbleStep {
    /// How open the wobble is at `phase` (0..=1) of one wobble, before Smooth and Depth.
    pub fn eval(&self, phase: f32) -> f32 {
        self.low + (self.high - self.low) * self.shape.curve().eval(phase)
    }
}

/// A [`Curve`] ready for the audio thread: no allocation, and Smooth without any state.
#[derive(Clone, Debug)]
pub struct Compiled {
    points: [Point; POINTS],
    /// Area under the curve up to each point.
    area: [f32; POINTS],
    len: usize,
}

impl Compiled {
    pub fn new(curve: &Curve) -> Self {
        let mut curve = curve.clone();
        curve.sanitize();
        let mut points = [Point { x: 1.0, y: 0.0, bend: 0.0 }; POINTS];
        let len = curve.0.len();
        points[..len].copy_from_slice(&curve.0);
        let mut area = [0.0; POINTS];
        for i in 1..len {
            let (a, b) = (points[i - 1], points[i]);
            area[i] = area[i - 1] + (b.x - a.x) * (a.y + (b.y - a.y) * bend_area(1.0, a.bend));
        }
        Self { points, area, len }
    }

    /// The last point at or before `x`, and how far `x` is on the way to the next one.
    fn find(&self, x: f32) -> (usize, f32) {
        let after = self.points[..self.len].iter().position(|q| q.x > x).unwrap_or(self.len);
        if after == 0 || after == self.len {
            return (after.saturating_sub(1), 0.0);
        }
        let (a, b) = (self.points[after - 1], self.points[after]);
        (after - 1, (x - a.x) / (b.x - a.x))
    }

    fn at(&self, x: f32) -> f32 {
        let (i, u) = self.find(x);
        let a = self.points[i];
        if u == 0.0 {
            return a.y;
        }
        a.y + (self.points[i + 1].y - a.y) * bend(u, a.bend)
    }

    fn area_to(&self, x: f32) -> f32 {
        let (i, u) = self.find(x);
        let a = self.points[i];
        if u == 0.0 {
            return self.area[i];
        }
        let b = self.points[i + 1];
        self.area[i] + (b.x - a.x) * (a.y * u + (b.y - a.y) * bend_area(u, a.bend))
    }

    /// Area from 0 to any `x`, the curve going round (`cycles`) or resting at its ends.
    fn area_any(&self, x: f32, cycles: bool) -> f32 {
        let whole = self.area[self.len - 1];
        if cycles {
            let turns = x.floor();
            turns * whole + self.area_to(x - turns)
        } else if x < 0.0 {
            x * self.points[0].y
        } else if x > 1.0 {
            whole + (x - 1.0) * self.points[self.len - 1].y
        } else {
            self.area_to(x)
        }
    }

    /// Height at `x` (0..=1), rounded by `smooth` (0..=1): the average of the curve around `x`.
    /// Averaging both ways keeps the wobble in time, which a filter would not.
    pub fn eval(&self, x: f32, smooth: f32, cycles: bool) -> f32 {
        // Up to half a cycle wide: a square is then a triangle, a triangle nearly a sine.
        let half = 0.25 * smooth;
        if half < 1e-3 {
            return self.at(x);
        }
        ((self.area_any(x + half, cycles) - self.area_any(x - half, cycles)) / (2.0 * half)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Curve> {
        let mut all: Vec<Curve> = WobbleShape::ALL.iter().map(|s| s.curve()).collect();
        all.push(Curve::sine());
        all.push(Curve::of(&[(0.0, 0.3, 0.9), (0.1, 1.0, -1.0), (0.1, 0.2, 0.02), (0.7, 0.9, 1.0), (1.0, 0.0, 0.0)]));
        all
    }

    #[test]
    fn a_bent_line_keeps_its_ends_and_never_turns_back() {
        for b in [-1.0, -0.4, -1e-4, 0.0, 1e-4, 0.4, 1.0] {
            assert!(bend(0.0, b).abs() < 1e-6 && (bend(1.0, b) - 1.0).abs() < 1e-6, "{b}");
            let y: Vec<f32> = (0..=100).map(|i| bend(i as f32 / 100.0, b)).collect();
            assert!(y.windows(2).all(|w| w[1] > w[0]), "{b}");
        }
        assert!(bend(0.5, 0.5) > 0.7 && bend(0.5, -0.5) < 0.3);
    }

    #[test]
    fn the_sine_is_a_sine() {
        for i in 0..=200 {
            let x = i as f32 / 200.0;
            assert!((Curve::sine().eval(x) - opening(x)).abs() < 0.006, "{x}");
        }
    }

    #[test]
    fn the_engine_hears_what_the_editor_draws() {
        for c in all() {
            let fast = Compiled::new(&c);
            for i in 0..1000 {
                let x = i as f32 / 1000.0;
                assert!((c.eval(x) - fast.eval(x, 0.0, true)).abs() < 1e-6, "{c:?} at {x}");
            }
        }
    }

    #[test]
    fn smooth_is_the_average_around_the_point() {
        for (k, c) in all().iter().enumerate() {
            let fast = Compiled::new(c);
            for (smooth, cycles) in [(0.05, true), (0.5, true), (1.0, true), (0.5, false)] {
                for i in 0..50 {
                    let x = i as f32 / 50.0;
                    let half = 0.25 * smooth;
                    let n = 4000;
                    let mean = (0..n)
                        .map(|j| {
                            let u = x - half + 2.0 * half * (j as f32 + 0.5) / n as f32;
                            c.eval(if cycles { u.rem_euclid(1.0) } else { u.clamp(0.0, 1.0) })
                        })
                        .sum::<f32>()
                        / n as f32;
                    let got = fast.eval(x, smooth, cycles);
                    assert!((got - mean).abs() < 3e-3, "curve {k}, smooth {smooth}, at {x}: {got} instead of {mean}");
                }
            }
        }
    }
}
