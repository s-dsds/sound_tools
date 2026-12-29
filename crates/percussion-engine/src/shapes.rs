//! The shapes in which a round skin swings: where their lines are, how high they sound, and how much a hand at some
//! distance from the middle moves each.

use std::sync::OnceLock;

/// Modes of a skin: six groups of eight.
pub const MODES: usize = 48;
/// The lowest shapes are all there, and those with lines across in both ways they can lie.
const WHOLE: usize = 10;
/// Highest radians across the skin that count.
const HIGHEST: f64 = 47.0;
/// Places between the middle and the edge at which the shapes are known.
const PLACES: usize = 64;

pub struct Shape {
    /// Lines across.
    pub m: u32,
    /// Radians from the middle to the edge.
    pub j: f32,
    /// The second way it can lie.
    pub aside: bool,
    /// For how many like it this one stands.
    pub many: f32,
    /// How far it moves from the middle to the edge, all shapes with the same energy.
    at: [f32; PLACES + 1],
}

impl Shape {
    /// How far it moves at `place` (0 the middle, 1 the edge), `angle` radians round.
    pub fn moves(&self, place: f32, angle: f32) -> f32 {
        let x = place.clamp(0.0, 1.0) * PLACES as f32;
        let i = (x as usize).min(PLACES - 1);
        let out = self.at[i] + (self.at[i + 1] - self.at[i]) * (x - i as f32);
        let turn = self.m as f32 * angle;
        out * if self.aside { turn.sin() } else { turn.cos() }
    }
}

const ORDERS: usize = 64;

/// The Bessel functions of the first kind of orders 0 to 63 at `x`, by going down from far above.
fn bessel(x: f64) -> [f64; ORDERS] {
    let mut out = [0.0; ORDERS];
    if x < 1e-9 {
        out[0] = 1.0;
        return out;
    }
    let (mut above, mut here, mut sum) = (0.0f64, 1e-250f64, 0.0f64);
    for k in (0..140usize).rev() {
        let below = 2.0 * (k + 1) as f64 / x * here - above;
        (above, here) = (here, below);
        if k < ORDERS {
            out[k] = here;
        }
        if k % 2 == 0 {
            sum += if k == 0 { here } else { 2.0 * here };
        }
        if here.abs() > 1e200 {
            (above, here, sum) = (above * 1e-200, here * 1e-200, sum * 1e-200);
            out.iter_mut().for_each(|v| *v *= 1e-200);
        }
    }
    out.map(|v| v / sum)
}

fn make() -> Vec<Shape> {
    // Where each order goes through zero.
    let mut zeros: Vec<(f64, usize)> = vec![];
    let step = 0.05;
    let mut last = bessel(1.0);
    for i in 1..((HIGHEST - 1.0) / step) as usize {
        let (a, b) = (1.0 + (i - 1) as f64 * step, 1.0 + i as f64 * step);
        let now = bessel(b);
        for m in 0..ORDERS - 1 {
            if last[m] * now[m] < 0.0 {
                let (mut a, mut b, sign) = (a, b, last[m]);
                for _ in 0..30 {
                    let mid = 0.5 * (a + b);
                    if bessel(mid)[m] * sign > 0.0 { a = mid } else { b = mid }
                }
                zeros.push((0.5 * (a + b), m));
            }
        }
        last = now;
    }
    zeros.sort_by(|a, b| a.0.total_cmp(&b.0));
    let shape = |(j, m): (f64, usize), aside: bool, many: f32| {
        let size = bessel(j)[m + 1].powi(2) * if m == 0 { 1.0 } else { 0.5 };
        let at = std::array::from_fn(|i| (bessel(j * i as f64 / PLACES as f64)[m] / size.sqrt()) as f32);
        Shape { m: m as u32, j: j as f32, aside, many, at }
    };
    let mut out = vec![];
    for &z in &zeros[..WHOLE] {
        out.push(shape(z, false, 1.0));
        if z.1 > 0 {
            out.push(shape(z, true, 1.0));
        }
    }
    // Then further and further apart, each for its neighbours, so that the last one is reached.
    let (first, left) = (out.len(), (MODES - out.len()) as f32);
    let rest = &zeros[WHOLE..];
    let grow = (2.0 * (rest.len() as f32 / left - 1.0) / left).max(0.0);
    for k in 0..MODES - first {
        let k = k as f32;
        let many = 1.0 + grow * (k + 0.5);
        let at = (k + 0.5 * grow * k * k + 0.5 * many) as usize;
        out.push(shape(rest[at.min(rest.len() - 1)], k as u32 % 2 == 1, many));
    }
    out
}

/// All of them, from low to high. Made on the first call, which must not be on the audio thread.
pub fn shapes() -> &'static [Shape] {
    static ALL: OnceLock<Vec<Shape>> = OnceLock::new();
    ALL.get_or_init(make)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shapes_are_those_of_a_round_skin() {
        let all = shapes();
        assert_eq!(all.len(), MODES);
        let ratio = |i: usize| all[i].j / all[0].j;
        for (i, want) in [(0, 1.0), (1, 1.593), (2, 1.593), (3, 2.136), (5, 2.295)] {
            assert!((ratio(i) - want).abs() < 0.002, "{i}: {}", ratio(i));
        }
        assert!(all.windows(2).all(|p| p[0].j <= p[1].j) && ratio(MODES - 1) > 17.0, "{}", ratio(MODES - 1));
        for s in all {
            assert!(s.moves(1.0, 0.0).abs() < 1e-3, "the edge is held");
            assert!(s.m == 0 || s.moves(0.0, 0.0).abs() < 1e-3, "only round shapes move in the middle");
        }
        let b = bessel(10.0);
        assert!((b[0] + 0.245_935_76).abs() < 1e-7 && (b[5] + 0.234_061_53).abs() < 1e-7, "{b:?}");
    }
}
