//! The last two touches on everything together: a low cut that keeps a lead away from the kick, and
//! a lift of the very top. Both are out of the way until they are turned up.

use crate::params::{self, Values};
use dsp_kit::filter::{Svf, SvfCoefs};
use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// Middle of the slope of the shelf, Hz.
const SHELF: f64 = 9000.0;
/// What the air adds at most, dB.
const LIFT: f64 = 9.0;

/// How much higher the difference of the sides is cut, a second time.
const NARROW: f64 = 1.5;

/// 12 dB per octave, and off at the bottom of its range. What the two sides do not share is cut
/// once more a little higher up, so that a wide sound stands in the middle where it is lowest.
#[derive(Clone, Copy, Debug, Default)]
pub struct LowCut {
    known: Option<(f32, SvfCoefs, SvfCoefs)>,
    sides: [Svf; 2],
    apart: Svf,
    /// How much of it is heard: even at the bottom of its range it turns the phase, so it is
    /// faded in and out.
    wet: f32,
}

/// Seconds that takes.
const FADE: f64 = 0.01;

impl LowCut {
    fn is_on(v: &Values) -> bool {
        v[params::LOW_CUT] > params::TABLE[params::LOW_CUT].spec.min
    }

    /// Starts from silence with the setting as it is.
    pub fn settle(&mut self, v: &Values) {
        *self = Self { wet: f32::from(u8::from(Self::is_on(v))), ..Self::default() };
    }

    pub fn run(&mut self, v: &Values, rate: f64, sides: [&mut [f32]; 2]) {
        let (hz, on) = (v[params::LOW_CUT], Self::is_on(v));
        if !on && self.wet == 0.0 {
            *self = Self::default();
            return;
        }
        let step = (if on { 1.0 } else { -1.0 } / (FADE * rate)) as f32;
        let (c, higher) = match self.known {
            Some((known, c, higher)) if known == hz => (c, higher),
            _ => [1.0, NARROW].map(|up| SvfCoefs::new(up * f64::from(hz), FRAC_1_SQRT_2, rate)).into(),
        };
        self.known = Some((hz, c, higher));
        let [left, right] = sides;
        for (l, r) in left.iter_mut().zip(right) {
            let (a, b) = (self.sides[0].tick(&c, *l).high, self.sides[1].tick(&c, *r).high);
            // Nothing apart, nothing to do: a mono sound stays one to the last bit.
            let gone = 0.5 * (a - b) - self.apart.tick(&higher, 0.5 * (a - b)).high;
            self.wet = (self.wet + step).clamp(0.0, 1.0);
            *l += self.wet * (a - gone - *l);
            *r += self.wet * (b + gone - *r);
        }
    }
}

/// A high shelf.
#[derive(Clone, Copy, Debug, Default)]
pub struct Air {
    /// The amount, the filter for it and the square root of the gain.
    known: Option<(f32, SvfCoefs, f32)>,
    sides: [Svf; 2],
}

impl Air {
    pub fn run(&mut self, v: &Values, rate: f64, sides: [&mut [f32]; 2]) {
        let air = v[params::AIR];
        if air <= 0.0 {
            *self = Self::default();
            return;
        }
        let (c, a) = match self.known {
            Some((known, c, a)) if known == air => (c, a),
            _ => {
                let a = 10f64.powf(f64::from(air) * LIFT / 40.0);
                // The poles lie where the slope is in the middle of its way at `SHELF`.
                let hz = ((PI * SHELF.min(0.4 * rate) / rate).tan() * a.sqrt()).atan() * rate / PI;
                (SvfCoefs::new(hz, FRAC_1_SQRT_2, rate), a as f32)
            }
        };
        self.known = Some((air, c, a));
        for (filter, side) in self.sides.iter_mut().zip(sides) {
            for x in side {
                let parts = filter.tick(&c, *x);
                *x = parts.low + a * (parts.band_unity() + a * parts.high);
            }
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Gain at `hz` in dB with `value` for the parameter at `index`.
    fn gain(index: usize, value: f32, rate: f64, hz: f64) -> f64 {
        let mut v = params::defaults();
        v[index] = value;
        let n = rate as usize;
        let mut x: Vec<f32> = (0..n).map(|i| (TAU * hz * i as f64 / rate).sin() as f32).collect();
        let mut y = x.clone();
        let mut cut = LowCut::default();
        cut.settle(&v);
        cut.run(&v, rate, [&mut x, &mut y]);
        Air::default().run(&v, rate, [&mut x, &mut y]);
        assert_eq!(x, y);
        10.0 * (2.0 * x[n / 2..].iter().map(|v| f64::from(v * v)).sum::<f64>() / (n / 2) as f64).log10()
    }

    #[test]
    fn the_low_cut_takes_twelve_decibels_an_octave_and_the_air_lifts_only_the_top() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let cut = |hz| gain(params::LOW_CUT, 400.0, rate, hz);
            assert!((cut(400.0) + 3.0).abs() < 0.1 && (cut(50.0) - cut(100.0) + 12.0).abs() < 0.3 && cut(3000.0).abs() < 0.1, "{rate}");
            let air = |hz| gain(params::AIR, 1.0, rate, hz);
            assert!((air(9000.0) - 4.5).abs() < 0.2 && air(1000.0).abs() < 0.1 && (air(18_000.0) - 8.7).abs() < 0.5, "{rate}: {}", air(18_000.0));
            assert!(air(20_000.0) < 9.1, "no peak at the top");
        }
    }

    #[test]
    fn the_low_cut_brings_the_bottom_to_the_middle_and_leaves_the_rest_wide() {
        let mut v = params::defaults();
        v[params::LOW_CUT] = 200.0;
        let apart = |hz: f64| {
            let mut l: Vec<f32> = (0..48_000).map(|i| (TAU * hz * f64::from(i) / 48_000.0).sin() as f32).collect();
            let mut r: Vec<f32> = l.iter().map(|x| -x).collect();
            let mut cut = LowCut::default();
            cut.settle(&v);
            cut.run(&v, 48_000.0, [&mut l, &mut r]);
            20.0 * l[24_000..].iter().fold(0.0f32, |m, x| m.max(x.abs())).log10()
        };
        assert!(apart(100.0) < -30.0 && apart(1000.0) > -0.2, "{} {}", apart(100.0), apart(1000.0));
    }

    #[test]
    fn turned_down_they_change_nothing_at_all() {
        let mut v = params::defaults();
        let (mut cut, mut air) = (LowCut::default(), Air::default());
        let wave: Vec<f32> = (0..500).map(|i| (0.37 * i as f32).sin()).collect();
        for on in [false, true, false] {
            (v[params::LOW_CUT], v[params::AIR]) = if on { (300.0, 0.5) } else { (20.0, 0.0) };
            let (mut l, mut r) = (wave.clone(), wave.clone());
            cut.settle(&v);
            cut.run(&v, 48_000.0, [&mut l, &mut r]);
            air.run(&v, 48_000.0, [&mut l, &mut r]);
            assert_eq!(l == wave, !on);
        }
    }
}
