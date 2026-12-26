//! What every round skin has in common, worked out once per process: the Bessel functions its
//! modes are made of, and the list of those modes. A mode (m, n) has m lines across the skin and n
//! circles (counting the rim) that stand still; it moves as J_m(j r) cos(m a) with r from 0 in the
//! middle to 1 at the rim, and its wave has j radians on that way.

use std::sync::OnceLock;

/// Highest number of lines across.
pub const MAX_M: usize = 34;
/// Highest j.
pub const MAX_J: f64 = 60.0;
/// Steps of the Bessel table per unit of its argument.
const STEPS: usize = 8;
const POINTS: usize = 64 * STEPS + 2;

/// One way a skin can move.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub m: usize,
    /// Radians of the wave from the middle to the rim.
    pub j: f32,
    /// Mean square of the shape over the skin.
    pub norm: f32,
    /// J_(m+1)(j): how much of the shape is left over at the rim, which is what radiates.
    pub edge: f32,
}

pub struct SkinTable {
    /// `bessel[m][x · STEPS]`.
    bessel: Vec<[f32; POINTS]>,
    /// The modes from the lowest up.
    pub shapes: Vec<Shape>,
}

impl SkinTable {
    /// The table. The first call builds it (allocates, takes a few milliseconds): make it when a
    /// voice is made, not on the audio thread.
    pub fn get() -> &'static SkinTable {
        static TABLE: OnceLock<SkinTable> = OnceLock::new();
        TABLE.get_or_init(SkinTable::new)
    }

    fn new() -> Self {
        let mut bessel = vec![[0.0f32; POINTS]; MAX_M + 2];
        for i in 0..POINTS {
            let row = all_orders(i as f64 / STEPS as f64);
            for (m, v) in row.iter().enumerate() {
                bessel[m][i] = *v as f32;
            }
        }
        let mut shapes = vec![];
        for m in 0..=MAX_M {
            // Zeros of J_m lie more than 3 apart, and none before m.
            let mut x = (m as f64).max(1.0);
            let step = 0.05;
            let mut last = all_orders(x)[m];
            while x < MAX_J {
                let next = all_orders(x + step)[m];
                if last * next < 0.0 {
                    let (mut a, mut b) = (x, x + step);
                    for _ in 0..40 {
                        let c = 0.5 * (a + b);
                        if all_orders(c)[m] * last > 0.0 {
                            a = c;
                        } else {
                            b = c;
                        }
                    }
                    let edge = all_orders(a)[m + 1];
                    let share = if m == 0 { 1.0 } else { 0.5 };
                    shapes.push(Shape { m, j: a as f32, norm: (share * edge * edge) as f32, edge: edge as f32 });
                }
                last = next;
                x += step;
            }
        }
        shapes.sort_by(|a, b| a.j.total_cmp(&b.j));
        SkinTable { bessel, shapes }
    }

    /// J_m(x), for x from 0 to 64 (0 beyond) and m up to [`MAX_M`] + 1.
    #[inline]
    pub fn j(&self, m: usize, x: f32) -> f32 {
        let at = x.abs() * STEPS as f32;
        let i = at as usize;
        match self.bessel.get(m) {
            Some(row) if i + 1 < POINTS => row[i] + (row[i + 1] - row[i]) * (at - i as f32),
            _ => 0.0,
        }
    }
}

/// J_0(x) to J_(MAX_M + 1)(x), by running the recurrence downwards from far above, where any start
/// turns into the right ratios, and scaling the result so that J_0 + 2 (J_2 + J_4 + …) is 1.
fn all_orders(x: f64) -> [f64; MAX_M + 2] {
    let mut out = [0.0; MAX_M + 2];
    if x < 1e-9 {
        out[0] = 1.0;
        return out;
    }
    let top = 2 * ((x as usize + MAX_M + 40) / 2);
    let (mut above, mut here) = (0.0f64, 1e-30f64);
    let mut sum = 0.0;
    for k in (1..=top).rev() {
        let below = 2.0 * k as f64 / x * here - above;
        above = here;
        here = below;
        let order = k - 1;
        if order < out.len() {
            out[order] = here;
        }
        if order > 0 && order % 2 == 0 {
            sum += 2.0 * here;
        }
        if here.abs() > 1e200 {
            above *= 1e-200;
            here *= 1e-200;
            sum *= 1e-200;
            for v in &mut out {
                *v *= 1e-200;
            }
        }
    }
    sum += here;
    out.map(|v| v / sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::bessel_j;

    #[test]
    fn the_table_agrees_with_the_power_series() {
        let t = SkinTable::get();
        for m in [0usize, 1, 5, 12] {
            for x in [0.0f32, 0.3, 2.4, 7.7, 15.0] {
                let want = bessel_j(m as u32, f64::from(x)) as f32;
                assert!((t.j(m, x) - want).abs() < 3e-3, "J_{m}({x}) = {} not {want}", t.j(m, x));
            }
        }
        assert_eq!(t.j(0, 1000.0), 0.0);
    }

    #[test]
    fn the_modes_are_those_of_a_round_skin_from_the_lowest_up() {
        let t = SkinTable::get();
        let first: Vec<(usize, f32)> = t.shapes[..6].iter().map(|s| (s.m, s.j)).collect();
        for ((m, j), (wm, wj)) in first.iter().zip([(0, 2.4048), (1, 3.8317), (2, 5.1356), (0, 5.5201), (3, 6.3802), (1, 7.0156)]) {
            assert!(*m == wm && (j - wj).abs() < 1e-3, "{first:?}");
        }
        assert!(t.shapes.len() > 400, "{} modes", t.shapes.len());
    }
}
