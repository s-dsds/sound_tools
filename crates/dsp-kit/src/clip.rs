//! The clean clipper: bending a wave without the grit of overtones that fold back.
//!
//! Instead of the curve at each sample it gives the average of the curve between two samples, from
//! the curve's integral. Run it at eight times the rate ([`crate::oversample`]) and what folds back
//! lies some 90 dB down, even for high notes driven hard.
//!
//! ```
//! use dsp_kit::clip::{Clip, Curve};
//! use dsp_kit::oversample::{ratio_for, Oversampler};
//! let mut over = Oversampler::new(ratio_for(48_000.0));
//! let mut clip = Clip::default();
//! let y = over.run(0.5, |x| clip.tick(Curve::Hard, 8.0 * x));
//! # assert!(y.is_finite());
//! ```

/// Where the tube rests: off its middle, so it bends one side first.
const BIAS: f64 = 0.35;
/// tanh of that.
const REST: f64 = 0.336_375_544_336_332_2;
/// Steps smaller than this take the curve in their middle: a difference of nearly equal areas
/// would be nothing but rounding.
const SMALL: f64 = 1e-6;

/// The curves whose integrals are known. All go through nothing with a slope near 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    /// tanh.
    #[default]
    Soft,
    /// Straight, then flat.
    Hard,
    /// tanh off its middle: even partials too.
    Tube,
    /// Straight, then back again, as often as it takes.
    Fold,
}

impl Curve {
    pub const ALL: [Curve; 4] = [Curve::Soft, Curve::Hard, Curve::Tube, Curve::Fold];

    /// What becomes of `x`. Never beyond 1.34 either way.
    pub fn bend(self, x: f64) -> f64 {
        match self {
            Curve::Soft => x.tanh(),
            Curve::Hard => x.clamp(-1.0, 1.0),
            Curve::Tube => (x + BIAS).tanh() - REST,
            Curve::Fold => {
                let u = (x + 1.0).rem_euclid(4.0);
                if u < 2.0 { u - 1.0 } else { 3.0 - u }
            }
        }
    }

    /// Its integral.
    pub fn area(self, x: f64) -> f64 {
        match self {
            Curve::Soft => tanh_area(x),
            Curve::Hard if x.abs() <= 1.0 => 0.5 * x * x,
            Curve::Hard => x.abs() - 0.5,
            Curve::Tube => tanh_area(x + BIAS) - REST * x,
            Curve::Fold => {
                let u = (x + 1.0).rem_euclid(4.0);
                if u < 2.0 { 0.5 * (u - 1.0) * (u - 1.0) } else { 1.0 - 0.5 * (u - 3.0) * (u - 3.0) }
            }
        }
    }
}

#[inline]
fn tanh_area(x: f64) -> f64 {
    let x = x.abs();
    // Past this the rest is smaller than the last bit.
    let bend = if x < 19.0 { (-2.0 * x).exp().ln_1p() } else { 0.0 };
    x + bend - std::f64::consts::LN_2
}

/// Any other curve, with an integral worked out beforehand. Making one allocates; reading it does
/// not. Between its points it is a cubic whose slope at the points is the curve itself.
#[derive(Clone, Debug)]
pub struct Table {
    /// The curve and its integral at each point.
    points: Box<[[f64; 2]]>,
    reach: f64,
    step: f64,
}

impl Table {
    pub const POINTS: usize = 4096;

    /// `curve` from `-reach` to `reach`; beyond, it stays at what it was there.
    pub fn new(reach: f64, curve: impl Fn(f64) -> f64) -> Self {
        let step = 2.0 * reach / (Self::POINTS - 1) as f64;
        let mut area = 0.0;
        let points = (0..Self::POINTS)
            .map(|i| {
                let x = -reach + step * i as f64;
                if i > 0 {
                    area += step / 6.0 * (curve(x - step) + 4.0 * curve(x - 0.5 * step) + curve(x));
                }
                [curve(x), area]
            })
            .collect();
        Self { points, reach, step }
    }

    /// Which piece `x` lies in, how far, and how far out of the table.
    #[inline]
    fn find(&self, x: f64) -> (usize, f64, f64) {
        let inside = x.clamp(-self.reach, self.reach);
        let at = (inside + self.reach) / self.step;
        let i = (at as usize).min(Self::POINTS - 2);
        (i, at - i as f64, x - inside)
    }

    pub fn bend(&self, x: f64) -> f64 {
        let (i, u, _) = self.find(x);
        let ([c0, a0], [c1, a1]) = (self.points[i], self.points[i + 1]);
        let (c0, c1, rise) = (c0, c1, (a1 - a0) / self.step);
        // The slope of the cubic.
        6.0 * u * (1.0 - u) * rise + (1.0 - u) * (1.0 - 3.0 * u) * c0 + u * (3.0 * u - 2.0) * c1
    }

    pub fn area(&self, x: f64) -> f64 {
        let (i, u, out) = self.find(x);
        let ([c0, a0], [c1, a1]) = (self.points[i], self.points[i + 1]);
        let (v, h) = (1.0 - u, self.step);
        let inside = a0 + (a1 - a0) * u * u * (3.0 - 2.0 * u) + h * u * v * (v * c0 - u * c1);
        let edge = if out > 0.0 { c1 } else { c0 };
        inside + edge * out
    }
}

/// One channel of the clipper: remembers the last sample. The curve may change between samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clip {
    last: f64,
    /// The area up to there and under which curve, if that is known.
    area: Option<(Curve, f64)>,
}

impl Clip {
    /// The average of `curve` between the last sample and `x`: half a sample late.
    #[inline]
    pub fn tick(&mut self, curve: Curve, x: f64) -> f64 {
        let last = std::mem::replace(&mut self.last, x);
        let area = curve.area(x);
        let before = match self.area.replace((curve, area)) {
            Some((same, before)) if same == curve => before,
            _ => curve.area(last),
        };
        let step = x - last;
        if step.abs() < SMALL { curve.bend(0.5 * (x + last)) } else { (area - before) / step }
    }

    #[inline]
    pub fn tick_table(&mut self, table: &Table, x: f64) -> f64 {
        let last = std::mem::replace(&mut self.last, x);
        self.area = None;
        let step = x - last;
        if step.abs() < SMALL { table.bend(0.5 * (x + last)) } else { (table.area(x) - table.area(last)) / step }
    }

    /// Bent, and straight but just as late: mix these two, or the mix is a comb.
    #[inline]
    pub fn tick_both(&mut self, curve: Curve, x: f64) -> (f64, f64) {
        let straight = 0.5 * (x + self.last);
        (self.tick(curve, x), straight)
    }

    /// The same for a curve of one's own, given with its integral.
    #[inline]
    pub fn average(&mut self, x: f64, bend: impl Fn(f64) -> f64, area: impl Fn(f64) -> f64) -> f64 {
        let last = std::mem::replace(&mut self.last, x);
        self.area = None;
        let step = x - last;
        if step.abs() < SMALL {
            bend(0.5 * (x + last))
        } else {
            (area(x) - area(last)) / step
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oversample::Oversampler;
    use std::f64::consts::TAU;

    #[test]
    fn every_curve_has_its_own_integral_and_goes_through_nothing() {
        for curve in Curve::ALL {
            assert!(curve.bend(0.0).abs() < 1e-12, "{curve:?}");
            for i in -300..300 {
                let x = f64::from(i) * 0.11 + 0.003;
                let slope = (curve.area(x + 1e-5) - curve.area(x - 1e-5)) / 2e-5;
                assert!((slope - curve.bend(x)).abs() < 1e-4, "{curve:?} at {x}: {slope}, not {}", curve.bend(x));
                assert!(curve.bend(x).abs() < 1.34);
            }
        }
    }

    #[test]
    fn a_table_does_what_the_curve_it_was_made_of_does() {
        let table = Table::new(12.0, |x| Curve::Tube.bend(x));
        let (mut a, mut b) = (Clip::default(), Clip::default());
        for i in 0..4000 {
            let x = 20.0 * (TAU * 0.0013 * f64::from(i)).sin();
            let (a, b) = (a.tick(Curve::Tube, x), b.tick_table(&table, x));
            assert!((a - b).abs() < 1e-7, "{a} and {b} at {x}");
        }
    }

    #[test]
    fn a_wave_that_hardly_moves_is_bent_without_noise() {
        for curve in Curve::ALL {
            let mut clip = Clip::default();
            clip.tick(curve, 3.3);
            for i in 0..2000 {
                let x = 3.3 + 1e-8 * f64::from(i % 700) * f64::from(i % 3);
                assert!((clip.tick(curve, x) - curve.bend(3.3)).abs() < 1e-4, "{curve:?}");
            }
        }
    }

    #[test]
    fn a_curve_of_ones_own_between_two_ticks_leaves_no_old_area_behind() {
        let mut clip = Clip::default();
        clip.tick(Curve::Soft, 0.9);
        clip.average(-0.4, |x| x, |x| 0.5 * x * x);
        let mut fresh = Clip::default();
        fresh.tick(Curve::Soft, -0.4);
        assert_eq!(clip.tick(Curve::Soft, 0.7), fresh.tick(Curve::Soft, 0.7));
    }

    #[test]
    fn the_curve_may_change_between_samples() {
        let (mut one, table) = (Clip::default(), Table::new(4.0, |x| Curve::Fold.bend(x)));
        for i in 0..400usize {
            let x = 3.0 * (0.1 * i as f64).sin();
            let last = one.last;
            let y = match i % 5 {
                0 => one.tick_table(&table, x),
                n => one.tick(Curve::ALL[n - 1], x),
            };
            let curve = Curve::ALL[[3, 0, 1, 2, 3][i % 5]];
            // What a clipper gives that has known nothing but the last sample.
            let mut fresh = Clip { last, area: None };
            assert!((y - fresh.tick(curve, x)).abs() < 1e-3, "{y} with {curve:?}");
        }
    }

    #[test]
    fn straight_and_bent_come_out_together() {
        let mut clip = Clip::default();
        for i in 0..1000 {
            let (bent, straight) = clip.tick_both(Curve::Hard, 0.9 * (0.3 * f64::from(i)).sin());
            assert!((bent - straight).abs() < 1e-9, "under its edge a hard clipper changes nothing");
        }
    }

    /// Energy at 20 Hz to 20 kHz that is on no multiple of `cycles` in the second, against what is, dB.
    fn not_of_the_note(x: &[f64], cycles: usize) -> f64 {
        let n = x.len();
        let mut spectrum: Vec<(f64, f64)> = x.iter().map(|v| (*v, 0.0)).collect();
        fft(&mut spectrum);
        let (mut of, mut not) = (0.0, 0.0);
        for (k, (re, im)) in spectrum.iter().enumerate().take(n / 2) {
            let hz = k as f64 * 48_000.0 / n as f64;
            if (20.0..20_000.0).contains(&hz) {
                *(if k % cycles == 0 { &mut of } else { &mut not }) += re * re + im * im;
            }
        }
        10.0 * (not / of).log10()
    }

    fn fft(x: &mut [(f64, f64)]) {
        let n = x.len();
        if n == 1 {
            return;
        }
        let (mut even, mut odd): (Vec<_>, Vec<_>) = (Vec::new(), Vec::new());
        x.chunks_exact(2).for_each(|p| {
            even.push(p[0]);
            odd.push(p[1]);
        });
        fft(&mut even);
        fft(&mut odd);
        for k in 0..n / 2 {
            let (s, c) = (-TAU * k as f64 / n as f64).sin_cos();
            let (re, im) = (odd[k].0 * c - odd[k].1 * s, odd[k].0 * s + odd[k].1 * c);
            x[k] = (even[k].0 + re, even[k].1 + im);
            x[k + n / 2] = (even[k].0 - re, even[k].1 - im);
        }
    }

    #[test]
    fn what_folds_back_is_far_down_even_for_high_notes_driven_hard() {
        const N: usize = 32_768;
        // About 98, 392 and 1046 Hz, a whole and odd number of turns in the window.
        for cycles in [67, 267, 715] {
            for curve in Curve::ALL {
                let mut over = Oversampler::new(8);
                let mut clip = Clip::default();
                let wave = |i: usize| (TAU * (cycles * i % N) as f64 / N as f64).sin();
                let out: Vec<f64> = (0..N + 200).map(|i| over.run(wave(i), |x| clip.tick(curve, 15.8 * x))).collect();
                let db = not_of_the_note(&out[200..], cycles);
                println!("{curve:?}, {cycles} turns: {db:.1} dB");
                assert!(db < -80.0, "{curve:?}, {cycles} turns: {db:.1} dB");
            }
        }
    }
}
