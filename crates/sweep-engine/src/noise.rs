//! Noise from a seed, and the way from white to pink.

use crate::filter::edge;
use std::f64::consts::PI;

/// Numbers that look random and are the same each time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Random(u64);

impl Random {
    pub fn new(seed: u64, stream: u64) -> Self {
        // The seeds are small numbers: spread them out.
        let mut z = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(stream.wrapping_mul(0xd1b5_4a32_d192_ed03));
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Self((z ^ (z >> 31)) | 1)
    }

    /// 0..1.
    pub fn part(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// -1..1.
    #[inline]
    pub fn next(&mut self) -> f64 {
        2.0 * self.part() - 1.0
    }
}

/// Four gentle steps down, which together are pink noise's slope of 3 dB per octave.
const STEPS: [f64; 4] = [250.0, 1000.0, 4000.0, 14_000.0];
const STEP_DB: f64 = -6.0;

/// What a [`Smoother`] needs to know.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Slope {
    g: [f64; 4],
    /// What is left of the highs after each step.
    high: f64,
    level: f64,
}

impl Slope {
    pub fn new(amount: f64, rate: f64) -> Self {
        // A step is steepest between its own edge and where it levels off; this is its middle.
        let high = 10f64.powf(amount * STEP_DB / 20.0);
        let g = STEPS.map(|hz| {
            let g = edge(hz * high.sqrt(), rate);
            g / (1.0 + g)
        });
        // As loud at 1 kHz as before, and as many decibels per Hz at any rate.
        Self { g, high, level: high.powf(-1.5) * (rate / 48_000.0).sqrt() }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Smoother([f64; 4]);

impl Smoother {
    #[inline]
    pub fn tick(&mut self, x: f64, slope: &Slope) -> f64 {
        let mut x = x * slope.level;
        for (low, g) in self.0.iter_mut().zip(slope.g) {
            let v = g * (x - *low);
            let y = *low + v;
            *low = y + v;
            x = y + slope.high * (x - y);
        }
        x
    }
}

/// Eight all-passes with delays: they spread a burst out and leave its spectrum as it is.
#[derive(Clone, Debug)]
pub(crate) struct Smear {
    line: Box<[f64]>,
    spans: [(usize, usize); Self::SECTIONS],
    at: [usize; Self::SECTIONS],
}

impl Smear {
    const SECTIONS: usize = 8;
    /// Milliseconds: no two have a beat in common.
    const DELAYS: [f64; Self::SECTIONS] = [1.13, 1.97, 3.11, 4.73, 6.89, 9.71, 13.3, 17.9];
    const GAIN: f64 = 0.6;
    /// Seconds until nothing is left of what went in.
    pub const RING: f64 = 0.3;

    /// `size` near 1: another one for each side.
    pub fn new(rate: f64, size: f64) -> Self {
        let mut from = 0;
        let spans = Self::DELAYS.map(|ms| {
            let len = ((ms * size * rate / 1000.0) as usize).max(1);
            from += len;
            (from - len, len)
        });
        Self { line: vec![0.0; from].into(), spans, at: [0; Self::SECTIONS] }
    }

    pub fn clear(&mut self) {
        self.line.fill(0.0);
        self.at = [0; Self::SECTIONS];
    }

    #[inline]
    pub fn tick(&mut self, x: f64) -> f64 {
        let mut x = x;
        for ((from, len), at) in self.spans.iter().zip(&mut self.at) {
            let cell = &mut self.line[from + *at];
            let y = *cell - Self::GAIN * x;
            *cell = x + Self::GAIN * y;
            x = y;
            *at = if *at + 1 == *len { 0 } else { *at + 1 };
        }
        x
    }
}

/// A sine that is turned on by a small step each frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Turning {
    pub phase: f64,
}

impl Turning {
    #[inline]
    pub fn tick(&mut self, turn: f64) -> f64 {
        let y = (2.0 * PI * self.phase).sin();
        self.phase += turn;
        self.phase -= self.phase.floor();
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn a_seed_gives_the_same_noise_and_two_streams_have_nothing_in_common() {
        let take = |seed, stream| {
            let mut r = Random::new(seed, stream);
            (0..20_000).map(|_| r.next()).collect::<Vec<_>>()
        };
        let (a, b, c) = (take(1, 0), take(1, 1), take(2, 0));
        assert_eq!(a, take(1, 0));
        let alike = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>() / a.iter().map(|a| a * a).sum::<f64>();
        assert!(alike(&a, &b).abs() < 0.03 && alike(&a, &c).abs() < 0.03);
        assert!((a.iter().map(|a| a * a).sum::<f64>() / 20_000.0 - 1.0 / 3.0).abs() < 0.01);
    }

    #[test]
    fn the_smoothest_noise_falls_by_three_decibels_an_octave() {
        for rate in [44_100.0, 96_000.0] {
            let slope = Slope::new(1.0, rate);
            let gain = |hz: f64| {
                let (mut s, mut power) = (Smoother::default(), 0.0);
                for i in 0..rate as usize {
                    let y = s.tick((TAU * hz * i as f64 / rate).sin(), &slope);
                    if i > rate as usize / 2 {
                        power += y * y;
                    }
                }
                10.0 * (power * 4.0 / rate).log10()
            };
            let level = gain(1000.0);
            for octave in -2..=3 {
                let off = gain(1000.0 * 2f64.powi(octave)) - level + 3.0 * f64::from(octave);
                assert!(off.abs() < 1.5, "{rate}, octave {octave}: {off:.2} dB off");
            }
        }
    }

    #[test]
    fn a_smear_keeps_the_energy_and_is_quiet_when_it_says() {
        let mut smear = Smear::new(48_000.0, 1.0);
        let out: Vec<f64> = (0..48_000).map(|i| smear.tick(if i == 0 { 1.0 } else { 0.0 })).collect();
        assert!((out.iter().map(|y| y * y).sum::<f64>() - 1.0).abs() < 1e-6);
        let late = out[(Smear::RING * 48_000.0) as usize..].iter().map(|y| y * y).sum::<f64>();
        assert!(late < 1e-5, "{late}");
    }
}
