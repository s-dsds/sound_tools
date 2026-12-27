//! The low-passes before and after the converter: Butterworth, 6 to 36 dB per octave.
//!
//! Sections in a row with the pole pairs of a Butterworth filter, as in S. Butterworth, "On the theory
//! of filter amplifiers", 1930: a pair at angle `a` to the axis has a Q of 1 / (2 cos a).

use dsp_kit::filter::{Svf, SvfCoefs};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slope {
    Db6,
    Db12,
    Db24,
    Db36,
}

impl Slope {
    pub const ALL: [Slope; 4] = [Slope::Db6, Slope::Db12, Slope::Db24, Slope::Db36];

    /// Poles, one for each 6 dB per octave.
    pub const fn poles(self) -> u32 {
        match self {
            Slope::Db6 => 1,
            Slope::Db12 => 2,
            Slope::Db24 => 4,
            Slope::Db36 => 6,
        }
    }

    /// Gain at `hz` with the corner (-3 dB) at `cutoff`.
    pub fn gain(self, hz: f64, cutoff: f64) -> f64 {
        1.0 / (1.0 + (hz / cutoff).powi(2 * self.poles() as i32)).sqrt()
    }
}

/// Highest corner that can be had, as a part of the sample rate.
const TOP: f64 = 0.47;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefs {
    /// For the single pole.
    one: f32,
    pairs: [SvfCoefs; 3],
    used: usize,
}

impl Coefs {
    pub fn new(slope: Slope, cutoff: f64, sample_rate: f64) -> Self {
        let cutoff = if cutoff.is_finite() { cutoff.clamp(10.0, TOP * sample_rate) } else { TOP * sample_rate };
        let poles = slope.poles();
        let g = (PI * cutoff / sample_rate).tan();
        let pair = |i: usize| {
            let angle = PI * (2 * i + 1) as f64 / f64::from(2 * poles);
            SvfCoefs::new(cutoff, 0.5 / angle.cos().max(0.05), sample_rate)
        };
        Self { one: (g / (1.0 + g)) as f32, pairs: std::array::from_fn(pair), used: poles as usize / 2 }
    }
}

/// Both channels of one low-pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lowpass {
    one: [f32; 2],
    pairs: [[Svf; 3]; 2],
}

impl Lowpass {
    #[inline]
    pub fn tick(&mut self, c: &Coefs, x: [f32; 2]) -> [f32; 2] {
        let mut out = x;
        for (channel, y) in out.iter_mut().enumerate() {
            if c.used == 0 {
                let state = &mut self.one[channel];
                let v = (*y - *state) * c.one;
                *y = v + *state;
                *state = *y + v;
            }
            for (section, coefs) in self.pairs[channel].iter_mut().zip(&c.pairs[..c.used]) {
                *y = section.tick(coefs, *y).low;
            }
        }
        out
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Lets go of what has decayed to nothing.
    pub fn flush(&mut self) {
        for channel in 0..2 {
            if !(self.one[channel].abs() >= 1e-20) {
                self.one[channel] = 0.0;
            }
            self.pairs[channel].iter_mut().for_each(Svf::flush);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn measured(slope: Slope, cutoff: f64, hz: f64) -> f64 {
        let coefs = Coefs::new(slope, cutoff, SR);
        let mut filter = Lowpass::default();
        let (mut sum, n) = (0.0, 48_000);
        for i in 0..2 * n {
            let x = (2.0 * PI * hz * f64::from(i) / SR).sin() as f32;
            let y = filter.tick(&coefs, [x, 0.0]);
            assert_eq!(y[1], 0.0, "the channels are apart");
            if i >= n {
                sum += f64::from(y[0]) * f64::from(y[0]);
            }
        }
        (2.0 * sum / f64::from(n)).sqrt()
    }

    #[test]
    fn every_slope_is_three_decibels_down_at_its_corner_and_falls_as_it_says() {
        let db = |g: f64| 20.0 * g.log10();
        for slope in Slope::ALL {
            for corner in [600.0, 3300.0, 11_000.0] {
                let at = db(measured(slope, corner, corner));
                assert!((at + 3.01).abs() < 0.1, "{slope:?} at {corner}: {at:.2} dB");
            }
            let (one, two) = (db(measured(slope, 300.0, 1200.0)), db(measured(slope, 300.0, 2400.0)));
            let fall = one - two;
            assert!((fall - 6.02 * f64::from(slope.poles())).abs() < 0.5, "{slope:?} falls {fall:.1} dB in an octave");
            let below = db(measured(slope, 6000.0, 1000.0));
            assert!(below.abs() < 0.15, "{slope:?} leaves what is below: {below:.2} dB");
            // What is drawn is what is heard.
            for hz in [150.0, 500.0, 900.0] {
                let (drawn, heard) = (db(slope.gain(hz, 500.0)), db(measured(slope, 500.0, hz)));
                assert!((drawn - heard).abs() < 0.2, "{slope:?} at {hz}: {drawn:.2} for {heard:.2}");
            }
        }
    }
}
