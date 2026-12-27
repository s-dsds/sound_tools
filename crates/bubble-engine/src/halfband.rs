//! Twice the sample rate and back, for the valves: what they add above the band is filtered out
//! before it can fold down.
//!
//! Two chains of first-order all-passes, half a frame apart: added, they are an elliptic half-band
//! filter. Their coefficients follow from the width of the transition (Valenzuela and
//! Constantinides, "Digital signal processing schemes for efficient interpolation and decimation",
//! IEE Proceedings 130 (6), 1983).

/// All-passes in both chains together.
const ORDER: usize = 8;
/// Half the transition, as a part of the higher sample rate.
const TRANSITION: f64 = 0.03;

fn coefficients() -> [f32; ORDER] {
    let k = ((1.0 - 2.0 * TRANSITION) * std::f64::consts::FRAC_PI_4).tan().powi(2);
    let kk = (1.0 - k * k).sqrt().sqrt();
    let e = 0.5 * (1.0 - kk) / (1.0 + kk);
    let q = e + 2.0 * e.powi(5) + 15.0 * e.powi(9) + 150.0 * e.powi(13);
    let order = (2 * ORDER + 1) as f64;
    std::array::from_fn(|i| {
        let turn = (i + 1) as f64 * std::f64::consts::PI / order;
        let sign = |n: i32| if n % 2 == 0 { 1.0 } else { -1.0 };
        let above: f64 = (0..8).map(|n| sign(n) * q.powi(n * (n + 1)) * (f64::from(2 * n + 1) * turn).sin()).sum();
        let below: f64 = (1..8).map(|n| sign(n) * q.powi(n * n) * (f64::from(2 * n) * turn).cos()).sum();
        let w = (2.0 * q.powf(0.25) * above / (1.0 + 2.0 * below)).powi(2);
        let r = ((1.0 - w * k) * (1.0 - w / k)).max(0.0).sqrt() / (1.0 + w);
        ((1.0 - r) / (1.0 + r)) as f32
    })
}

/// One chain: the last input and output of each all-pass.
#[derive(Clone, Copy, Default)]
struct Chain([[f32; 2]; ORDER / 2]);

impl Chain {
    #[inline(always)]
    fn tick(&mut self, c: &[f32; ORDER], first: usize, x: f32) -> f32 {
        let mut x = x;
        for (n, [was_in, was_out]) in self.0.iter_mut().enumerate() {
            let y = c[2 * n + first] * (x - *was_out) + *was_in;
            (*was_in, *was_out) = (x, y);
            x = y;
        }
        x
    }

    fn flush(&mut self) {
        for v in self.0.iter_mut().flatten().filter(|v| v.abs() < 1e-20) {
            *v = 0.0;
        }
    }
}

pub(crate) struct Halfband {
    c: [f32; ORDER],
    up: [Chain; 2],
    down: [Chain; 2],
}

impl Halfband {
    pub fn new() -> Self {
        Self { c: coefficients(), up: Default::default(), down: Default::default() }
    }

    pub fn reset(&mut self) {
        (self.up, self.down) = Default::default();
    }

    pub fn flush(&mut self) {
        self.up.iter_mut().chain(&mut self.down).for_each(Chain::flush);
    }

    /// One frame, with `f` called twice, at double the rate.
    #[inline(always)]
    pub fn tick(&mut self, x: f32, mut f: impl FnMut(f32) -> f32) -> f32 {
        let first = f(self.up[0].tick(&self.c, 0, x));
        let second = f(self.up[1].tick(&self.c, 1, x));
        0.5 * (self.down[0].tick(&self.c, 0, second) + self.down[1].tick(&self.c, 1, first))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn level(x: &[f32]) -> f64 {
        (2.0 * x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    #[test]
    fn up_and_down_again_keeps_the_band_and_what_is_made_above_it_does_not_come_back() {
        let sine = |hz: f64, i: usize| (TAU * hz * i as f64 / 48_000.0).sin() as f32;
        for hz in [50.0, 1000.0, 10_000.0, 18_000.0] {
            let mut h = Halfband::new();
            let out: Vec<f32> = (0..9600).map(|i| h.tick(sine(hz, i), |x| x)).collect();
            assert!((level(&out[4800..]) - 1.0).abs() < 0.01, "{hz}: {}", level(&out[4800..]));
        }
        // A tone made between the two filters, at 96 kHz: 34 kHz would fold to 14 kHz.
        let mut h = Halfband::new();
        let mut n = 0usize;
        let out: Vec<f32> = (0..9600)
            .map(|_| {
                h.tick(0.0, |_| {
                    n += 1;
                    (TAU * 34_000.0 * n as f64 / 96_000.0).sin() as f32
                })
            })
            .collect();
        assert!(level(&out[4800..]) < 1e-3, "{}", level(&out[4800..]));
    }
}
